//! `includes(:tags)` with a condition or an order on the association's
//! own table is Rails' eager load: one LEFT OUTER JOIN, the parents
//! filtered and ordered through it, and each parent's `tags` holding only
//! the joined rows, in that order (lobsters' filters page reads
//! `Category.includes(:tags).where(tags: { active: true }).order(...)`).
//!
//! The chain is rewritten on the ruby family:
//!
//!   Category.includes(tags: ActiveRecord::EagerFilter.new(nil))
//!     .left_outer_joins(:tags).distinct.where(…).order(…)
//!
//! The join and `distinct` filter the parents. The EagerFilter rides the
//! includes spec into the model's preload walker, whose `_eager_dispatch`
//! asks that same query, whole by then, for the association's rows
//! (`Relation#eager_rows`) and installs them on each parent. No condition
//! is copied, so text, a scope's and an `or` count as a Hash's do.

use crate::dialect::{Association, Model};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{ClassId, Symbol};

/// A model's direct has_many associations an eager load can fill: no
/// `through:`, no polymorphic owner, the owner's own `id`, and a scope
/// that only orders (Rails leaves an association scope's order out of a
/// JOIN-based eager load, so it cannot change which rows are kept).
pub(crate) fn eager_loadable(model: &Model) -> Vec<(Symbol, ClassId, Symbol)> {
    model
        .associations()
        .filter_map(|assoc| match assoc {
            Association::HasMany { name, target, foreign_key, through: None, as_interface: None, primary_key: None, scope, .. }
                if scope.as_ref().is_none_or(scope_only_orders) =>
            {
                Some((name.clone(), target.clone(), foreign_key.clone()))
            }
            _ => None,
        })
        .collect()
}

fn scope_only_orders(scope: &Expr) -> bool {
    let body = match &*scope.node {
        ExprNode::Lambda { body, .. } => body,
        _ => scope,
    };
    matches!(&*body.node, ExprNode::Send { recv: None, method, .. } if method.as_str() == "order")
}

pub fn lower_for_target(app: &crate::App, target: crate::build_target::BuildTarget) -> Option<crate::App> {
    use crate::build_target::BuildTarget;
    if !matches!(target, BuildTarget::Spinel | BuildTarget::Ruby | BuildTarget::Jruby) {
        return None;
    }
    // Not a copy of the whole app for nothing: most chains have no eager load.
    let mut any = false;
    crate::lower::for_each_emit_body_ref(app, &mut |e| any = any || needs_rewrite(e, &app.models, None));
    let own_side = |m: &Model| {
        let own = Some(&m.name);
        m.body.iter().any(|item| match item {
            crate::dialect::ModelBodyItem::Method { method, .. } if method.receiver == crate::dialect::MethodReceiver::Class => {
                needs_rewrite(&method.body, &app.models, own)
            }
            crate::dialect::ModelBodyItem::Scope { scope, .. } => needs_rewrite(&scope.body, &app.models, own),
            _ => false,
        })
    };
    if !any && !app.models.iter().any(own_side) {
        return None;
    }
    let mut lowered = app.clone();
    let models = app.models.clone();
    // A model's class-side bodies root their chains at the model itself (`includes(:comments)…` in `def self.x`).
    for model in &mut lowered.models {
        let own = Some(model.name.clone());
        for item in &mut model.body {
            match item {
                crate::dialect::ModelBodyItem::Method { method, .. }
                    if method.receiver == crate::dialect::MethodReceiver::Class =>
                {
                    rewrite(&mut method.body, &models, own.as_ref());
                }
                crate::dialect::ModelBodyItem::Scope { scope, .. } => rewrite(&mut scope.body, &models, own.as_ref()),
                _ => {}
            }
        }
    }
    crate::lower::for_each_emit_body(&mut lowered, &mut |e| rewrite(e, &models, None));
    Some(lowered)
}

fn needs_rewrite(e: &Expr, models: &[Model], own: Option<&ClassId>) -> bool {
    if chain_of(e, models, own).is_some_and(|chain| !eager_of(&chain, models).is_empty()) {
        return true;
    }
    let mut found = false;
    e.node.for_each_child(&mut |c| found = found || needs_rewrite(c, models, own));
    found
}

fn rewrite(e: &mut Expr, models: &[Model], own: Option<&ClassId>) {
    if let Some(chain) = chain_of(e, models, own) {
        apply(e, &chain, models);
        // Not into the chain's own receivers again: they are this chain.
        if let ExprNode::Send { args, block, .. } = &mut *e.node {
            for arg in args {
                rewrite(arg, models, own);
            }
            if let Some(b) = block {
                rewrite(b, models, own);
            }
        }
        return;
    }
    e.node.for_each_child_mut(&mut |c| rewrite(c, models, own));
}

#[derive(Default)]
struct Chain {
    model: Option<ClassId>,
    /// Association names `eager_load` gives, and `includes`: Rails joins them in this order.
    eager: Vec<Symbol>,
    included: Vec<Symbol>,
    /// Tables `references` or a Hash of conditions or orders names (`tags: { active: true }`).
    referenced: Vec<Symbol>,
    /// What the chain joins itself: `joins(:tags)`, `left_outer_joins(:tags)`, `joins("INNER JOIN tags ON …")`.
    joins: Vec<Symbol>,
    left_joins: Vec<Symbol>,
    joins_sql: Vec<String>,
}

/// The relation chain `e` tops, rooted at a model constant, or at the
/// model itself inside its own class-side body (`own`).
fn chain_of(e: &Expr, models: &[Model], own: Option<&ClassId>) -> Option<Chain> {
    let mut chain = Chain::default();
    let mut node = e;
    let mut any = false;
    loop {
        match &*node.node {
            ExprNode::Send { recv, method, args, block: None, .. } => {
                if !step(method.as_str(), args, &mut chain, &mut any) {
                    return None;
                }
                match recv {
                    Some(recv) if !matches!(&*recv.node, ExprNode::SelfRef) => node = recv,
                    _ => {
                        let own = own?;
                        if !any {
                            return None;
                        }
                        chain.model = Some(own.clone());
                        return Some(chain);
                    }
                }
            }
            ExprNode::Const { path } => {
                let name = path.iter().map(|p| p.as_str()).collect::<Vec<_>>().join("::");
                if !any || !models.iter().any(|m| m.name.0.as_str() == name) {
                    return None;
                }
                chain.model = Some(ClassId(Symbol::from(name)));
                return Some(chain);
            }
            _ => return None,
        }
    }
}

/// Record one relation step; false for a call that is not a query step. The walk runs from the last call back.
fn step(method: &str, args: &[Expr], chain: &mut Chain, any: &mut bool) -> bool {
    match method {
        "includes" | "eager_load" => {
            let list = if method == "eager_load" { &mut chain.eager } else { &mut chain.included };
            list.splice(0..0, names(args));
            *any = true;
        }
        "references" => chain.referenced.extend(names(args)),
        "where" | "not" | "order" | "reorder" => {
            for arg in args {
                match &*arg.node {
                    ExprNode::Array { elements, .. } => elements.iter().for_each(|e| chain.referenced.extend(tables_keyed(e))),
                    _ => chain.referenced.extend(tables_keyed(arg)),
                }
            }
        }
        "joins" => {
            chain.joins.extend(names(args));
            chain.joins_sql.extend(args.iter().filter_map(|arg| match &*arg.node {
                ExprNode::Lit { value: Literal::Str { value } } => Some(value.replace(['"', '`'], "").to_lowercase()),
                _ => None,
            }));
        }
        "left_outer_joins" | "left_joins" => chain.left_joins.extend(names(args)),
        "all" | "distinct" | "limit" | "offset" | "select" => {}
        _ => return false,
    }
    true
}

/// The association names of `:tags` and of `comments: :user`, whose own preloads ride along.
fn names(args: &[Expr]) -> Vec<Symbol> {
    let name = |e: &Expr| match &*e.node {
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value.clone()),
        _ => None,
    };
    args.iter()
        .flat_map(|arg| match &*arg.node {
            ExprNode::Hash { entries, .. } => entries.iter().filter_map(|(k, _)| name(k)).collect(),
            _ => name(arg).into_iter().collect::<Vec<_>>(),
        })
        .collect()
}

/// The tables a Hash of conditions or orders keys.
fn tables_keyed(arg: &Expr) -> Vec<Symbol> {
    let ExprNode::Hash { entries, .. } = &*arg.node else { return Vec::new() };
    entries
        .iter()
        .filter_map(|(k, v)| match (&*k.node, &*v.node) {
            (ExprNode::Lit { value: Literal::Sym { value } }, ExprNode::Hash { .. }) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

fn apply(e: &mut Expr, chain: &Chain, models: &[Model]) {
    let eager = eager_of(chain, models);
    if eager.is_empty() {
        return;
    }
    rewrite_includes(e, &eager);
}

/// The associations Rails loads in the chain's own query, each with whether the query's conditions read it: the first JOIN of a
/// table is the one they name, and Rails gives a later one another name, so it holds every row, as a preload does.
fn eager_of(chain: &Chain, models: &[Model]) -> Vec<(Symbol, bool)> {
    let Some(model) = models.iter().find(|m| Some(&m.name) == chain.model.as_ref()) else { return Vec::new() };
    let loadable = eager_loadable(model);
    let mut eager: Vec<(Symbol, bool)> = Vec::new();
    for name in chain.eager.iter().chain(&chain.included) {
        if eager.iter().any(|(n, _)| n == name) {
            continue;
        }
        let Some((_, target, _)) = loadable.iter().find(|(n, _, _)| n == name) else { continue };
        let Some(table) = models.iter().find(|m| &m.name == target).map(|m| &m.table.0) else { continue };
        // Rails keys a `where`/`order` on the table; the association's name reads the same table here.
        if !chain.eager.contains(name) && !chain.referenced.iter().any(|key| key == table || key == name) {
            continue;
        }
        let reads = |other: &Symbol| tables_joined(model, other, models).contains(&table);
        let joined = table == &model.table.0
            || eager.iter().any(|(other, read)| *read && reads(other))
            || chain.joins.iter().any(|other| other != name && reads(other))
            || chain.left_joins.iter().any(reads)
            || chain.joins_sql.iter().any(|sql| sql.contains(&format!(" {} on", table.as_str().to_lowercase())));
        eager.push((name.clone(), !joined));
    }
    eager
}

/// The tables an association's JOIN reads: its target's, and those of the association it goes through.
fn tables_joined<'a>(model: &Model, name: &Symbol, models: &'a [Model]) -> Vec<&'a Symbol> {
    let Some(assoc) = model.associations().find(|assoc| assoc.name() == name) else { return Vec::new() };
    let target = models.iter().find(|m| Some(&m.name) == assoc.target()).map(|m| &m.table.0);
    let through = match assoc {
        Association::HasMany { through: Some(through), .. } if through != name => tables_joined(model, through, models),
        _ => Vec::new(),
    };
    target.into_iter().chain(through).collect()
}

/// Swap each eager-loaded Symbol of the chain's `includes` for its
/// `name: EagerFilter` pair, and join the association there.
fn rewrite_includes(e: &mut Expr, eager: &[(Symbol, bool)]) {
    let ExprNode::Send { recv, method, args, .. } = &mut *e.node else { return };
    if !matches!(method.as_str(), "includes" | "eager_load") {
        if let Some(recv) = recv {
            rewrite_includes(recv, eager);
        }
        return;
    }
    let span = e.span;
    let filtered = |name: &Symbol| eager.contains(&(name.clone(), true));
    // The preloads a Hash names under an eager-loaded association (`comments: :user`) run on the rows it loads.
    let mut nested: Vec<(Symbol, Expr)> = Vec::new();
    for arg in args.iter_mut() {
        if let ExprNode::Hash { entries, .. } = &mut *arg.node {
            entries.retain(|(k, v)| match &*k.node {
                ExprNode::Lit { value: Literal::Sym { value } } if filtered(value) => {
                    nested.push((value.clone(), v.clone()));
                    false
                }
                _ => true,
            });
        }
    }
    let mut present: Vec<Symbol> = nested.iter().map(|(n, _)| n.clone()).collect();
    let mut kept: Vec<Expr> = Vec::new();
    for arg in args.drain(..) {
        let consumed = match &*arg.node {
            ExprNode::Lit { value: Literal::Sym { value } } if filtered(value) => {
                present.push(value.clone());
                true
            }
            ExprNode::Hash { entries, .. } => entries.is_empty(),
            _ => false,
        };
        if !consumed {
            kept.push(arg);
        }
    }
    let mut pairs: Vec<(Expr, Expr)> = Vec::new();
    let mut joined: Vec<Symbol> = Vec::new();
    for (name, _) in eager.iter().filter(|(n, _)| present.contains(n)) {
        let mut inner: Vec<Expr> = nested.iter().filter(|(n, _)| n == name).map(|(_, v)| v.clone()).collect();
        let nested = match inner.len() {
            0 => Expr::new(span, ExprNode::Lit { value: Literal::Nil }),
            1 => inner.remove(0),
            _ => Expr::new(span, ExprNode::Array { elements: inner, style: Default::default() }),
        };
        let filter = Expr::new(span, ExprNode::Const { path: vec![Symbol::from("ActiveRecord"), Symbol::from("EagerFilter")] });
        pairs.push((sym(span, name), send(span, filter, "new", vec![nested])));
        joined.push(name.clone());
    }
    if !pairs.is_empty() {
        kept.push(Expr::new(span, ExprNode::Hash { entries: pairs, kwargs: true }));
    }
    *args = kept;
    *method = Symbol::from("includes");
    let mut out = e.clone();
    for name in joined {
        out = send(span, out, "left_outer_joins", vec![sym(span, &name)]);
    }
    *e = send(span, out, "distinct", vec![]);
}

fn send(span: crate::span::Span, recv: Expr, method: &str, args: Vec<Expr>) -> Expr {
    Expr::new(span, ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block: None, parenthesized: true })
}

fn sym(span: crate::span::Span, name: &Symbol) -> Expr {
    Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: name.clone() } })
}
