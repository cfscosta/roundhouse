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
//! (`article_id:`) to a condition on another table, which the runtime does
//! not cast. So does what a local, an instance variable or a method of the
//! controller, its parent's or its child's too, holds that is used in one of
//! those places.

use crate::app::App;
use crate::dialect::ControllerBodyItem;
use crate::expr::{Expr, ExprNode, LValue, Literal, Pattern};
use crate::ident::{ClassId, Symbol};
use crate::lower::controller_to_library::ancestor_chain;
use crate::lower::params_permit::expected_scalar;
use crate::ty::Ty;

const CONDITION_METHODS: &[&str] = &["find_by", "find_by!", "find_sole_by", "where", "exists?"];

/// Writes that skip the model. The runtime casts their values by the column.
const BULK_WRITES: &[&str] = &["update_all", "insert", "insert!", "insert_all", "insert_all!", "upsert", "upsert_all"];

/// Conditions beside [`CONDITION_METHODS`].
const FURTHER_CONDITIONS: &[&str] = &["not", "rewhere"];

type Names = crate::det::HashSet<String>;

pub fn apply_expect_string_keys(app: &mut App) {
    let keys = Keys::of(app);
    let lines: Vec<Vec<ClassId>> = app.controllers.iter().map(|c| ancestor_chain(c, &app.controllers).into_iter().chain([c]).map(|c| c.name.clone()).collect()).collect();
    // By controller, the instance variables and methods used as an id. Those are read in any body, a local in its own only.
    let mut used = vec![Names::default(); lines.len()];
    let below = |line: &[ClassId], other: &[ClassId]| line.last().is_some_and(|name| other.contains(name));
    let shared = |used: &[Names], i: usize| -> Names {
        let family = used.iter().zip(&lines).filter(|(_, line)| below(line, &lines[i]) || below(&lines[i], line));
        family.flat_map(|(names, _)| names).cloned().collect()
    };
    let mut grew = true;
    while std::mem::take(&mut grew) {
        for (i, controller) in app.controllers.iter_mut().enumerate() {
            let family = shared(&used, i);
            each_body(&mut controller.body, &mut |method, body| {
                for name in held_in(body, answered(method, &family), &keys, &family) {
                    grew |= !is_local(&name) && used[i].insert(name);
                }
            });
        }
    }
    for (i, controller) in app.controllers.iter_mut().enumerate() {
        let family = shared(&used, i);
        each_body(&mut controller.body, &mut |method, body| {
            let answer = answered(method, &family);
            let mut held = held_in(body, answer, &keys, &family);
            held.extend(family.iter().cloned());
            walk(body, answer, &keys, &held, &mut |e, place| take_value(e, place, &keys));
        });
    }
}

/// What a body answers is an id if its method is used as one.
fn answered(method: Option<&Symbol>, ids: &Names) -> Place<'static> {
    if method.is_some_and(|name| ids.contains(&method_name(name))) { Place::Id } else { Place::Value }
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
    /// `article_id: …` of a condition. A `customer_id` that is a String
    /// column, or no column of the app, is what was sent.
    fn has(&self, name: &str) -> bool {
        names_an_id(name) && (name == "id" || self.integers.contains(name)) && !self.others.contains(name)
    }
}

struct Keys {
    all: Columns,
    tables: crate::det::HashMap<String, Columns>,
    /// The models whose primary key is no integer.
    text_keyed: Names,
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
                keys.text_keyed.insert(model.name.0.as_str().to_string());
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
    /// What was sent, also under a key that names an id.
    Sent,
    /// A condition: `own` for a lookup's, where an integer or an association
    /// (`article:`) is compared with an id, and the `table` of one on another.
    Columns { own: bool, table: Option<&'a str> },
    /// The columns of a bulk write.
    Row,
}

/// The names a body uses as an id, and those that hand theirs on to them
/// (`to = sent`) or to one of `shared`.
fn held_in(body: &mut Expr, answer: Place<'_>, keys: &Keys, shared: &Names) -> Names {
    let mut held = Names::default();
    loop {
        let before: Names = held.union(shared).cloned().collect();
        let found = held.len();
        walk(body, answer, keys, &before, &mut |e, place| held.extend(name_read(e).filter(|_| place == Place::Id)));
        if held.len() == found {
            return held;
        }
    }
}

/// `visit` is shown each `params.expect(:key)` and each name read, and
/// where it goes. What is assigned to one of `held` is an id.
fn walk(expr: &mut Expr, place: Place<'_>, keys: &Keys, held: &Names, visit: &mut dyn FnMut(&mut Expr, Place<'_>)) {
    if expected_key(expr).is_some() || name_read(expr).is_some() {
        return visit(expr, place);
    }
    let branch = if matches!(place, Place::Id | Place::Sent) { place } else { Place::Value };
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
            walk(value, if held.contains(&name_written(target)) { Place::Id } else { branch }, keys, held, visit);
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
                if let Pattern::Expr { expr } = &mut arm.pattern {
                    walk(expr, Place::Value, keys, held, visit);
                }
                if let Some(guard) = &mut arm.guard {
                    walk(guard, Place::Value, keys, held, visit);
                }
                walk(&mut arm.body, branch, keys, held, visit);
            }
        }
        ExprNode::Hash { entries, .. } => {
            for (key, value) in entries.iter_mut() {
                let inner = match (place, column_name(key)) {
                    (Place::Row, _) => Place::Sent,
                    (Place::Columns { own, table }, Some(name)) => {
                        // `"comments.article_id" => …` is `comments: { article_id: … }`.
                        let (table, name) = name.split_once('.').map_or((table, name), |(table, name)| (Some(table), name));
                        let columns = keys.under(table);
                        if matches!(&*value.node, ExprNode::Hash { .. }) {
                            Place::Columns { own: false, table: Some(name) }
                        } else if columns.others.contains(name) {
                            Place::Sent
                        } else if columns.has(name) || own && expected_key(value).is_some() {
                            Place::Id
                        } else {
                            Place::Value
                        }
                    }
                    _ => Place::Value,
                };
                walk(value, inner, keys, held, visit);
                walk(key, Place::Value, keys, held, visit);
            }
        }
        ExprNode::Send { recv, method, args, block, .. } => {
            let m = method.as_str();
            let lookup = CONDITION_METHODS.contains(&m);
            let text_key = recv.as_ref().is_some_and(|recv| queries(recv, &keys.text_keyed));
            let only = args.len() == 1;
            for (i, arg) in args.iter_mut().enumerate() {
                // `Article.exists?(params.expect(:article))`, not the title of `where("title = ?", title)`.
                let key = m == "find" || only && lookup && (expected_key(arg).is_some() || m == "exists?" && name_read(arg).is_some());
                let argument = match key {
                    true if text_key => Place::Sent,
                    true => Place::Id,
                    false if i == 0 && (lookup || FURTHER_CONDITIONS.contains(&m)) => Place::Columns { own: lookup, table: None },
                    false if i == 0 && BULK_WRITES.contains(&m) => Place::Row,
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

fn take_value(expr: &mut Expr, place: Place<'_>, keys: &Keys) {
    let Some(name) = expected_key(expr) else { return };
    if place != Place::Sent && names_an_id(name.as_str()) && !keys.all.others.contains(name.as_str()) {
        return;
    }
    let ExprNode::Send { recv: Some(params), .. } = &*expr.node else { return };
    let sent = expected_scalar(expr.span, params, name.as_str().to_string());
    *expr = if place == Place::Id { called(called(sent, "to_s", Ty::Str), "to_i", Ty::Int) } else { sent };
}

fn called(recv: Expr, method: &str, ty: Ty) -> Expr {
    let span = recv.span;
    let mut call = Expr::new(span, ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args: vec![], block: None, parenthesized: false });
    call.ty = Some(ty);
    call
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

/// Whether a receiver is one of `models`, or a relation or an association's
/// collection over it.
fn queries(recv: &Expr, models: &Names) -> bool {
    match &*recv.node {
        ExprNode::Const { path } => models.contains(&path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::")),
        _ => recv.ty.as_ref().is_some_and(|ty| is_over(ty, models)),
    }
}

fn is_over(ty: &Ty, models: &Names) -> bool {
    match ty.peel_nilable() {
        Ty::Class { id, args } => models.contains(id.0.as_str()) || args.iter().any(|a| is_over(a, models)),
        Ty::Array { elem } => is_over(elem, models),
        Ty::Relation { of } => models.contains(of.0.as_str()),
        _ => false,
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
