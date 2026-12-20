//! `params.expect(:id)` handed to a String column's condition stays the
//! String Rails' `expect` answers. The controller lowering reads a
//! one-symbol `expect` as a record id (`@params.fetch("id", "0").to_s
//! .to_i`), which is right for `find(params.expect(:id))` and wrong for
//! lobsters' `ModMail.find_by(short_id: params.expect(:id))`: the short
//! id became 0 and every mod mail page found nothing.
//!
//! Any other key (`params.expect(:title)`) is an id by where it goes, not
//! by its name: `article.update!(title: params.expect(:title))` wrote "0"
//! whatever was sent. It answers the scalar that was sent, and raises where
//! there was none, as Rails' `expect` (permit, then require) does. It stays
//! an id where a record is found by it, and where it goes with a key column
//! (`article_id:`) to a bulk write or a condition on another table, which
//! the runtime does not cast. So does what a local, an instance variable or
//! a method of the controller, its parent's or its child's too, holds that
//! is used in one of those places.

use crate::app::App;
use crate::dialect::ControllerBodyItem;
use crate::expr::{Expr, ExprNode, LValue, Literal};
use crate::ident::{ClassId, Symbol};
use crate::lower::controller_to_library::ancestor_chain;
use crate::lower::params_permit::expected_scalar;
use crate::ty::Ty;

const CONDITION_METHODS: &[&str] = &["find_by", "find_by!", "find_sole_by", "where", "exists?"];

/// Calls whose Hash goes to the database as it is: the writes that skip the
/// model, and with it the cast of its attributes, and the conditions beside
/// [`CONDITION_METHODS`].
const UNCAST: &[&str] = &[
    "update_all", "insert", "insert!", "insert_all", "insert_all!", "upsert", "upsert_all", "not", "rewhere",
];

type Names = crate::det::HashSet<String>;
/// By model, the names of some of its columns.
type StringColumns = crate::det::HashMap<String, Names>;

pub fn apply_expect_string_keys(app: &mut App) {
    apply_string_columns(app);
    let keys = Keys::of(app);
    let lines: Vec<Vec<ClassId>> = app.controllers.iter().map(|c| ancestor_chain(c, &app.controllers).into_iter().chain([c]).map(|c| c.name.clone()).collect()).collect();
    // What an instance variable or a method holds is used in any body, a local in its own only.
    let used: Vec<Names> = app.controllers.iter_mut().map(|controller| {
        let mut shared = Names::default();
        each_body(&mut controller.body, &mut |_, body| shared.extend(held_in(body, &keys).into_iter().filter(|name| !is_local(name))));
        shared
    }).collect();
    for (i, controller) in app.controllers.iter_mut().enumerate() {
        let family = used.iter().zip(&lines).filter(|(_, line)| line.contains(&controller.name) || line.last().is_some_and(|name| lines[i].contains(name)));
        let shared: Names = family.flat_map(|(names, _)| names).cloned().collect();
        each_body(&mut controller.body, &mut |method, body| {
            let mut held = held_in(body, &keys);
            held.extend(shared.iter().cloned());
            let answers = method.is_some_and(|name| shared.contains(&method_name(name)));
            walk(body, if answers { Place::Id } else { Place::Value }, &keys, &held, &mut |e, id| take_value(e, id, &keys));
        });
    }
}

/// All the Ruby a controller runs: its methods, with their names, a block
/// filter, a `rescue_from` block, a filter's `if:` and `unless:`.
fn each_body(body: &mut [ControllerBodyItem], visit: &mut dyn FnMut(Option<&Symbol>, &mut Expr)) {
    for item in body {
        match item {
            ControllerBodyItem::Action { action, .. } => visit(Some(&action.name), &mut action.body),
            ControllerBodyItem::Unknown { expr, .. } => visit(None, expr),
            ControllerBodyItem::Filter { filter, .. } => {
                for guard in [&mut filter.if_cond_expr, &mut filter.unless_cond_expr].into_iter().flatten() {
                    visit(None, guard);
                }
            }
            _ => {}
        }
    }
}

/// The columns of the schema by name: those that may hold an id, and the
/// rest, an enum's among them.
#[derive(Default)]
struct Columns {
    integers: Names,
    others: Names,
}

impl Columns {
    /// `article_id: …` of a write or a condition. A `customer_id` that is a
    /// String column, or no column of the app, is what was sent.
    fn has(&self, name: &str) -> bool {
        names_an_id(name) && (name == "id" || self.integers.contains(name)) && !self.others.contains(name)
    }
}

struct Keys {
    all: Columns,
    tables: crate::det::HashMap<String, Columns>,
    /// The models whose primary key is no integer.
    text_keyed: StringColumns,
}

impl Keys {
    fn of(app: &App) -> Self {
        use crate::schema::ColumnType::{BigInt, Integer, Reference};
        let enums: Names = app.models.iter().flat_map(|m| m.enums.keys()).map(|name| name.as_str().to_string()).collect();
        let mut keys = Self { all: Columns::default(), tables: Default::default(), text_keyed: Default::default() };
        for table in app.schema.tables.values() {
            for column in &table.columns {
                let name = column.name.as_str().to_string();
                let integer = matches!(column.col_type, Integer | BigInt | Reference { .. }) && !enums.contains(&name);
                for columns in [&mut keys.all, keys.tables.entry(table.name.as_str().to_string()).or_default()] {
                    if integer { &mut columns.integers } else { &mut columns.others }.insert(name.clone());
                }
            }
        }
        for model in &app.models {
            let key = model.primary_key.as_ref().map_or("id", |key| key.as_str());
            if keys.tables.get(model.table.0.as_str()).is_some_and(|columns| columns.others.contains(key)) {
                keys.text_keyed.insert(model.name.0.as_str().to_string(), Names::default());
            }
        }
        keys
    }

    /// The columns of `comments: { … }`; an association's name says no table.
    fn under(&self, table: Option<&str>) -> &Columns {
        table.and_then(|name| self.tables.get(name)).unwrap_or(&self.all)
    }
}

/// Where a value goes, as far as it tells whether it is an id.
#[derive(Clone, Copy, PartialEq)]
enum Place<'a> {
    Value,
    Id,
    /// An argument that names columns: `own` for a lookup's, where an
    /// integer or an association (`article:`) is compared with an id, and
    /// the `table` of a condition on another one.
    Columns { own: bool, table: Option<&'a str> },
}

/// The names a body uses as an id, and those that hand theirs on to them
/// (`to = sent`).
fn held_in(body: &mut Expr, keys: &Keys) -> Names {
    let mut held = Names::default();
    loop {
        let before = held.clone();
        walk(body, Place::Value, keys, &before, &mut |e, id| held.extend(name_read(e).filter(|_| id)));
        if held.len() == before.len() {
            return held;
        }
    }
}

/// `visit` is shown each `params.expect(:key)` and each name read, and
/// whether an id is wanted there. What is assigned to one of `held` is.
fn walk(expr: &mut Expr, place: Place<'_>, keys: &Keys, held: &Names, visit: &mut dyn FnMut(&mut Expr, bool)) {
    if expected_key(expr).is_some() || name_read(expr).is_some() {
        return visit(expr, place == Place::Id);
    }
    let branch = if place == Place::Id { Place::Id } else { Place::Value };
    match &mut *expr.node {
        ExprNode::Seq { exprs } => {
            let last = exprs.len().saturating_sub(1);
            for (i, e) in exprs.iter_mut().enumerate() {
                walk(e, if i == last { branch } else { Place::Value }, keys, held, visit);
            }
        }
        ExprNode::If { cond, then_branch, else_branch } => {
            walk(cond, Place::Value, keys, held, visit);
            walk(then_branch, branch, keys, held, visit);
            walk(else_branch, branch, keys, held, visit);
        }
        ExprNode::BoolOp { left, right, .. } => {
            walk(left, branch, keys, held, visit);
            walk(right, branch, keys, held, visit);
        }
        ExprNode::Assign { target: target @ (LValue::Var { .. } | LValue::Ivar { .. }), value }
        | ExprNode::OpAssign { target: target @ (LValue::Var { .. } | LValue::Ivar { .. }), value, .. } => {
            let id = place == Place::Id || held.contains(&name_written(target));
            walk(value, if id { Place::Id } else { Place::Value }, keys, held, visit);
        }
        ExprNode::Array { elements, .. } => {
            let inner = if let Place::Columns { table, .. } = place { Place::Columns { own: false, table } } else { place };
            for element in elements.iter_mut() {
                walk(element, inner, keys, held, visit);
            }
        }
        ExprNode::Case { scrutinee, arms } => {
            walk(scrutinee, Place::Value, keys, held, visit);
            for arm in arms.iter_mut() {
                if let Some(guard) = &mut arm.guard {
                    walk(guard, Place::Value, keys, held, visit);
                }
                walk(&mut arm.body, branch, keys, held, visit);
            }
        }
        ExprNode::Hash { entries, .. } if matches!(place, Place::Columns { .. }) => {
            let Place::Columns { own, table } = place else { return };
            for (key, value) in entries.iter_mut() {
                let name = column_name(key);
                let columns = keys.under(table);
                let id = name.is_some_and(|name| columns.has(name) || own && expected_key(value).is_some() && !columns.others.contains(name));
                walk(value, if id { Place::Id } else { Place::Columns { own: false, table: name } }, keys, held, visit);
            }
        }
        ExprNode::Send { recv, method, args, block, .. } => {
            let m = method.as_str();
            let lookup = CONDITION_METHODS.contains(&m);
            let text_key = recv.as_ref().and_then(|recv| queried(recv, &keys.text_keyed)).is_some();
            let only = args.len() == 1;
            for (i, arg) in args.iter_mut().enumerate() {
                // `Article.exists?(params.expect(:article))`, not the title of `where("title = ?", title)`.
                let key = m == "find" || only && lookup && (expected_key(arg).is_some() || m == "exists?" && name_read(arg).is_some());
                let argument = match key {
                    true if text_key => Place::Value,
                    true => Place::Id,
                    false if i == 0 && (lookup || UNCAST.contains(&m)) => Place::Columns { own: lookup, table: None },
                    false => Place::Value,
                };
                walk(arg, argument, keys, held, visit);
            }
            if let Some(recv) = recv {
                walk(recv, Place::Value, keys, held, visit);
            }
            if let Some(block) = block {
                walk(block, Place::Value, keys, held, visit);
            }
        }
        node => node.for_each_child_mut(&mut |c| walk(c, Place::Value, keys, held, visit)),
    }
}

fn take_value(expr: &mut Expr, id: bool, keys: &Keys) {
    let Some(name) = expected_key(expr) else { return };
    if id || (names_an_id(name.as_str()) && !keys.all.others.contains(name.as_str())) {
        return;
    }
    let ExprNode::Send { recv: Some(params), .. } = &*expr.node else { return };
    *expr = expected_scalar(expr.span, params, name.as_str().to_string());
}

/// `to`, `@to` and `to()` for a local, an instance variable and a method of the controller.
fn name_read(expr: &Expr) -> Option<String> {
    match &*expr.node {
        ExprNode::Var { name, .. } => Some(name.as_str().to_string()),
        ExprNode::Ivar { name } => Some(ivar_name(name)),
        ExprNode::Send { recv: None, method, args, block: None, .. } if args.is_empty() => Some(method_name(method)),
        _ => None,
    }
}

fn name_written(target: &LValue) -> String {
    match target {
        LValue::Var { name, .. } => name.as_str().to_string(),
        LValue::Ivar { name } => ivar_name(name),
        _ => String::new(),
    }
}

fn ivar_name(name: &Symbol) -> String {
    format!("@{}", name.as_str().trim_start_matches('@'))
}

fn method_name(name: &Symbol) -> String {
    format!("{}()", name.as_str())
}

fn is_local(name: &str) -> bool {
    !name.starts_with('@') && !name.ends_with("()")
}

fn column_name(key: &Expr) -> Option<&str> {
    match &*key.node {
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value.as_str()),
        ExprNode::Lit { value: Literal::Str { value } } => Some(value.as_str()),
        _ => None,
    }
}

fn names_an_id(name: &str) -> bool {
    name == "id" || name.ends_with("_id")
}

fn apply_string_columns(app: &mut App) {
    let mut string_columns = StringColumns::default();
    for model in &app.models {
        let Some(table) = app.schema.tables.get(&model.table.0) else { continue };
        let cols = table
            .columns
            .iter()
            .filter(|c| matches!(c.col_type, crate::schema::ColumnType::String { .. } | crate::schema::ColumnType::Text))
            .map(|c| c.name.as_str().to_string())
            .collect();
        string_columns.insert(model.name.0.as_str().to_string(), cols);
    }
    if string_columns.is_empty() {
        return;
    }
    for controller in &mut app.controllers {
        each_body(&mut controller.body, &mut |_, body| rewrite(body, &string_columns));
    }
}

fn rewrite(expr: &mut Expr, string_columns: &StringColumns) {
    expr.node.for_each_child_mut(&mut |c| rewrite(c, string_columns));
    let ExprNode::Send { recv: Some(recv), method, args, .. } = &mut *expr.node else { return };
    if !CONDITION_METHODS.contains(&method.as_str()) {
        return;
    }
    let Some(columns) = queried(recv, string_columns).and_then(|m| string_columns.get(&m)) else { return };
    let [arg] = args.as_mut_slice() else { return };
    let ExprNode::Hash { entries, .. } = &mut *arg.node else { return };
    for (k, v) in entries.iter_mut() {
        let ExprNode::Lit { value: Literal::Sym { value: key } } = &*k.node else { continue };
        if !columns.contains(key.as_str()) {
            continue;
        }
        if let Some(name) = expected_key(v) {
            *v = param_string(&name, v.span);
        }
    }
}

/// The one of `models` a receiver queries.
fn queried(recv: &Expr, models: &StringColumns) -> Option<String> {
    match &*recv.node {
        ExprNode::Const { path } => Some(path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::")).filter(|name| models.contains_key(name)),
        _ => recv.ty.as_ref().and_then(|ty| record_model(ty, models)),
    }
}

/// The model a receiver's type queries: the model itself, or the element
/// of a relation or association collection over it.
fn record_model(ty: &Ty, models: &StringColumns) -> Option<String> {
    match ty.peel_nilable() {
        Ty::Class { id, args } => {
            if models.contains_key(id.0.as_str()) {
                return Some(id.0.as_str().to_string());
            }
            args.iter().find_map(|a| record_model(a, models))
        }
        Ty::Array { elem } => record_model(elem, models),
        Ty::Relation { of } => models.contains_key(of.0.as_str()).then(|| of.0.as_str().to_string()),
        _ => None,
    }
}

/// The key of a bare `params.expect(:key)`.
fn expected_key(v: &Expr) -> Option<Symbol> {
    let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*v.node else { return None };
    if method.as_str() != "expect" {
        return None;
    }
    let ExprNode::Send { recv: None, method: params, args: none, block: None, .. } = &*recv.node else { return None };
    if params.as_str() != "params" || !none.is_empty() {
        return None;
    }
    let [arg] = args.as_slice() else { return None };
    match &*arg.node {
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value.clone()),
        _ => None,
    }
}

/// `params.fetch("key", "").to_s`, which the controller lowering reads off `@params`.
fn param_string(key: &Symbol, span: crate::span::Span) -> Expr {
    let str_lit = |s: &str| {
        let mut e = Expr::new(span, ExprNode::Lit { value: Literal::Str { value: s.to_string() } });
        e.ty = Some(Ty::Str);
        e
    };
    let fetched = Expr::new(
        span,
        ExprNode::Send {
            // Not the `@params` ivar itself: the controller lowering turns a bare `params` into it, and an ivar written here is one no analysis typed.
            recv: Some(Expr::new(
                span,
                ExprNode::Send { recv: None, method: Symbol::from("params"), args: vec![], block: None, parenthesized: false },
            )),
            method: Symbol::from("fetch"),
            args: vec![str_lit(key.as_str()), str_lit("")],
            block: None,
            parenthesized: true,
        },
    );
    let mut out = Expr::new(
        span,
        ExprNode::Send { recv: Some(fetched), method: Symbol::from("to_s"), args: vec![], block: None, parenthesized: false },
    );
    out.ty = Some(Ty::Str);
    out
}
