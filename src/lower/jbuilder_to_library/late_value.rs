use super::{
    branch_stmts, classify, conditional_array, flatten_cache_blocks, mentions_json, plain_array_value, stmts_of, JbStmt,
};
use crate::det::{HashMap, HashSet};
use crate::expr::{Expr, ExprNode, LValue, Literal};
use crate::ident::Symbol;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Late {
    AfterRest,
    Refused,
}

// Not the name alone: `c = codes.shift` in a loop changes `codes`, not the `c` handed over.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Place {
    name: Symbol,
    element: bool,
}

struct Ref {
    place: Place,
    held: bool,
}

pub(super) fn plan(body: &Expr) -> HashMap<usize, Late> {
    let mut plan = Plan::default();
    let mut writes = false;
    any(body, &mut |e| writes |= !changed(e).is_empty());
    if writes {
        any(body, &mut |e| match &*e.node {
            ExprNode::Assign { target: LValue::Var { name, .. }, value } => {
                for r in refs(value) {
                    plan.link(name, &r);
                }
                plan.kinds.entry(name.clone()).and_modify(|k| *k = (*k).min(kind(value))).or_insert(kind(value));
            }
            ExprNode::OpAssign { target: LValue::Var { name, .. }, value, .. } => {
                plan.kinds.entry(name.clone()).and_modify(|k| *k = (*k).min(kind(value))).or_insert(Kind::Other);
            }
            ExprNode::MultiAssign { targets, .. } => {
                for t in targets {
                    if let LValue::Var { name, .. } = t {
                        plan.kinds.insert(name.clone(), Kind::Other);
                    }
                }
            }
            _ => {}
        });
        plan.list(&flatten_cache_blocks(stmts_of(body)), true, &Around::default());
    }
    plan.out
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Other,
    Text,
    Integer,
}

fn kind(value: &Expr) -> Kind {
    match &*value.node {
        ExprNode::Lit { value: Literal::Int { .. } } => Kind::Integer,
        ExprNode::Lit { value: Literal::Str { .. } } | ExprNode::StringInterp { .. } => Kind::Text,
        ExprNode::Send { recv: Some(r), method, args, .. } if method.as_str() == "+@" && args.is_empty() => kind(r),
        _ => Kind::Other,
    }
}

#[derive(Clone, Default)]
struct Around<'a> {
    later: Vec<&'a Expr>,
    fresh: HashSet<Symbol>,
    // Not in `Plan::kinds`, which holds one kind a name: a parameter hides an outer local of its name in its block alone.
    params: HashSet<Symbol>,
}

#[derive(Default)]
struct Plan {
    links: Vec<(Place, Place)>,
    // Not the receiver's type: the analyzer leaves a template's local without one here.
    kinds: HashMap<Symbol, Kind>,
    out: HashMap<usize, Late>,
}

impl Plan {
    fn link(&mut self, name: &Symbol, r: &Ref) {
        let own = |element| Place { name: name.clone(), element };
        let of = |element| Place { name: r.place.name.clone(), element };
        let pairs = match (r.held, r.place.element) {
            (false, false) => vec![(own(false), of(false)), (own(true), of(true))],
            (false, true) => vec![(own(false), of(true)), (own(true), of(true))],
            (true, false) => vec![(own(true), of(false)), (own(true), of(true))],
            (true, true) => vec![(own(true), of(true))],
        };
        for (a, b) in pairs {
            self.links.push((a.clone(), b.clone()));
            self.links.push((b, a));
        }
    }

    fn places(&self, value: &Expr, copied: bool, params: &HashSet<Symbol>) -> HashSet<Place> {
        let mut out = HashSet::default();
        for r in refs(value) {
            if !r.place.element && (r.held || !copied) {
                out.insert(r.place.clone());
            }
            out.insert(Place { element: true, ..r.place });
        }
        loop {
            let more: Vec<Place> =
                self.links.iter().filter(|(a, b)| out.contains(a) && !out.contains(b)).map(|(_, b)| b.clone()).collect();
            if more.is_empty() {
                // Not an Integer's `<<`, a shift, nor a part of a String, which is a String of its own.
                out.retain(|p| match self.kinds.get(&p.name).filter(|_| !params.contains(&p.name)) {
                    Some(Kind::Integer) => false,
                    Some(Kind::Text) => !p.element,
                    _ => true,
                });
                return out;
            }
            out.extend(more);
        }
    }

    fn list<'a>(&mut self, stmts: &[&'a Expr], defers: bool, around: &Around<'a>) {
        let mut merged = false;
        for (i, stmt) in stmts.iter().copied().enumerate() {
            let rest = &stmts[i + 1..];
            let kind = classify(stmt);
            let merge = matches!(kind, JbStmt::Merge { .. });
            let handed = match &kind {
                JbStmt::Pair { value, .. } | JbStmt::Merge { value } => Some(*value),
                _ => plain_array_value(stmt),
            };
            if let Some(value) = handed {
                let places = self.places(value, merge, &around.params);
                let outside = places.iter().filter(|p| !around.fresh.contains(&p.name)).cloned().collect();
                let late = if changes(&around.later, outside) {
                    Some(Late::Refused)
                } else if changes(rest, places) {
                    // Not after a merge: `emit_merge_with_overrides` renders later pairs one at a time, without the rest.
                    Some(if defers && !merged && !merge { Late::AfterRest } else { Late::Refused })
                } else {
                    None
                };
                if let Some(late) = late {
                    self.out.insert(stmt as *const Expr as usize, late);
                }
            }
            merged |= merge;
            let mut inner = around.clone();
            inner.later.extend(rest);
            match kind {
                JbStmt::Cond { then_branch, else_branch, .. } => {
                    self.list(&branch_stmts(then_branch), defers, &inner);
                    self.list(&branch_stmts(else_branch), defers, &inner);
                }
                JbStmt::Guarded { body, rescues } => {
                    for r in rescues {
                        self.list(&branch_stmts(&r.body), defers, &inner);
                    }
                    inner.later.extend(rescues.iter().map(|r| &r.body));
                    self.list(&branch_stmts(body), false, &inner);
                }
                JbStmt::Nested { body, .. } => {
                    let defers = conditional_array(body).is_none();
                    self.list(&flatten_cache_blocks(stmts_of(body)), defers, &inner);
                }
                JbStmt::PairBlock { collection, item_var, body, .. } | JbStmt::ArrayBlock { collection, item_var, body } => {
                    for r in refs(collection) {
                        let place = Place { element: r.place.element || !r.held, ..r.place };
                        self.link(&item_var, &Ref { place, held: false });
                    }
                    self.round(body, std::slice::from_ref(&item_var), inner);
                }
                JbStmt::Around { call, body } => {
                    let params: &[Symbol] = match &*call.node {
                        ExprNode::Send { block: Some(block), .. } => match &*block.node {
                            ExprNode::Lambda { params, .. } => params,
                            _ => &[],
                        },
                        _ => &[],
                    };
                    self.round(body, params, inner);
                }
                _ => {}
            }
        }
    }

    fn round<'a>(&mut self, body: &'a Expr, params: &[Symbol], mut around: Around<'a>) {
        around.later.push(body);
        around.fresh.extend(params.iter().cloned());
        around.params.extend(params.iter().cloned());
        for stmt in stmts_of(body) {
            if let ExprNode::Assign { target: LValue::Var { name, .. }, .. } = &*stmt.node {
                around.fresh.insert(name.clone());
            }
        }
        self.list(&flatten_cache_blocks(stmts_of(body)), true, &around);
    }
}

fn changes(stmts: &[&Expr], mut places: HashSet<Place>) -> bool {
    for stmt in stmts {
        let mut found = false;
        any(stmt, &mut |e| found |= changed(e).iter().any(|p| places.contains(p)));
        if found {
            return true;
        }
        if let ExprNode::Assign { target: LValue::Var { name, .. }, value } = &*stmt.node {
            if !refs(value).iter().any(|r| places.contains(&r.place)) {
                places.retain(|p| p.name != *name);
            }
        }
    }
    false
}

fn changed(e: &Expr) -> Vec<Place> {
    fn of_target(target: &LValue, out: &mut Vec<Place>) {
        if let LValue::Attr { recv, .. } | LValue::Index { recv, .. } = target {
            out.extend(place(recv));
        }
    }
    let mut out = Vec::new();
    match &*e.node {
        ExprNode::Send { recv: Some(recv), method, args, block, .. } => {
            if is_mutator(method.as_str()) && !mentions_json(recv) {
                out.extend(place(recv));
            }
            if let (true, true, Some(block)) = (method.as_str().starts_with("each"), args.is_empty(), block) {
                if let ExprNode::Lambda { params, body, .. } = &*block.node {
                    let mut found = false;
                    any(body, &mut |e| found |= changed(e).iter().any(|p| params.contains(&p.name)));
                    if found {
                        out.extend(place(recv).map(|p| Place { element: true, ..p }));
                    }
                }
            }
        }
        ExprNode::Assign { target, .. } | ExprNode::OpAssign { target, .. } => of_target(target, &mut out),
        ExprNode::MultiAssign { targets, .. } => targets.iter().for_each(|t| of_target(t, &mut out)),
        _ => {}
    }
    out
}

fn is_mutator(method: &str) -> bool {
    const MUTATORS: &[&str] = &[
        "<<", "add", "append", "assign_attributes", "clear", "concat", "delete", "delete_at", "delete_if", "fill", "insert",
        "keep_if", "pop", "prepend", "push", "replace", "shift", "store", "subtract", "unshift", "update",
    ];
    MUTATORS.contains(&method)
        || (method.ends_with('!') && method != "!")
        || (method.ends_with('=') && !matches!(method, "==" | "!=" | "<=" | ">=" | "==="))
}

fn place(e: &Expr) -> Option<Place> {
    const ELEMENT: &[&str] = &["[]", "delete", "delete_at", "dig", "fetch", "first", "last", "pop", "shift"];
    const RECEIVER: &[&str] = &["itself", "presence", "to_a", "to_h", "to_s"];
    match &*e.node {
        ExprNode::Var { name, .. } | ExprNode::Ivar { name } => Some(Place { name: name.clone(), element: false }),
        ExprNode::Send { recv: None, method, args, block: None, .. } if args.is_empty() && method.as_str() != "json" => {
            Some(Place { name: method.clone(), element: false })
        }
        ExprNode::Send { recv: Some(recv), method, block: None, .. } => {
            let element = ELEMENT.contains(&method.as_str());
            if !element && !RECEIVER.contains(&method.as_str()) && !is_mutator(method.as_str()) {
                return None;
            }
            place(recv).map(|p| Place { element: p.element || element, ..p })
        }
        ExprNode::Cast { value, .. } => place(value),
        _ => None,
    }
}

fn refs(value: &Expr) -> Vec<Ref> {
    fn walk(value: &Expr, held: bool, out: &mut Vec<Ref>) {
        if let Some(place) = place(value) {
            out.push(Ref { place, held });
            return;
        }
        match &*value.node {
            ExprNode::Array { elements, .. } => elements.iter().for_each(|e| walk(e, true, out)),
            ExprNode::Hash { entries, .. } => entries.iter().for_each(|(_, v)| walk(v, true, out)),
            ExprNode::If { then_branch, else_branch, .. } => {
                walk(then_branch, held, out);
                walk(else_branch, held, out);
            }
            ExprNode::BoolOp { left, right, .. } => {
                walk(left, held, out);
                walk(right, held, out);
            }
            ExprNode::Seq { exprs } => exprs.last().into_iter().for_each(|e| walk(e, held, out)),
            ExprNode::Assign { target: LValue::Var { name, .. }, value } => {
                out.push(Ref { place: Place { name: name.clone(), element: false }, held });
                walk(value, held, out);
            }
            ExprNode::Cast { value, .. } => walk(value, held, out),
            ExprNode::Splat { value } | ExprNode::KeywordSplat { value } => {
                let start = out.len();
                walk(value, held, out);
                out[start..].iter_mut().for_each(|r| r.place.element = true);
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, false, &mut out);
    out
}

fn any<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    f(e);
    e.node.for_each_child(&mut |c| any(c, f));
}
