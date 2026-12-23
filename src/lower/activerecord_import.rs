//! activerecord-import's `Model.import` / `import!` (`runtime/gems/activerecord_import/activerecord_import.rb`).
//!
//! The runtime needs three things only the lowering knows: how a save writes each column, which columns are generated,
//! and which checks of `validate` query. This pass marks the models an app imports (their STI relatives too), so the
//! model lowering adds them there alone; a model nothing imports gets nothing.

use crate::app::App;
use crate::det::HashSet;
use crate::diagnostic::Diagnostic;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::ClassId;
use crate::ty::Ty;

pub const GEM: &str = "activerecord-import";
pub const RESULT: &str = "ActiveRecord::Import::Result";
pub const METHODS: &[&str] = &["import", "import!", "bulk_import", "bulk_import!"];

const OPTIONS: &[&str] = &[
    "validate", "validate_uniqueness", "raise_error", "all_or_none", "timestamps", "batch_size", "on_duplicate_key_update",
    "on_duplicate_key_ignore", "ignore",
];

pub fn locked(app: &App) -> bool {
    app.gem_lock.as_ref().is_some_and(|lock| lock.has(GEM))
}

/// A call the analyzer resolved to the gem's method, not to an `import` of the app's own.
pub fn is_import(expr: &Expr) -> bool {
    matches!(&*expr.node, ExprNode::Send { method, .. } if METHODS.contains(&method.as_str()))
        && matches!(&expr.ty, Some(Ty::Class { id, .. }) if id.0.as_str() == RESULT)
}

/// Whether the app calls it at all: the runtime file rides the tree only then.
pub fn called(app: &App) -> bool {
    app.models.iter().any(|m| m.imported_by_gem)
}

pub fn mark_imported_models(app: &mut App) {
    if !locked(app) {
        return;
    }
    super::for_each_emit_body(app, &mut options_as_keywords);
    let mut receivers: HashSet<ClassId> = HashSet::default();
    let mut unknown = false;
    let mut collect = |body: &Expr, owner: Option<&ClassId>| {
        walk(body, &mut |e| {
            if !is_import(e) {
                return;
            }
            let ExprNode::Send { recv, .. } = &*e.node else { return };
            match recv.as_ref().map(|r| (&*r.node, &r.ty)) {
                None | Some((ExprNode::SelfRef, _)) if owner.is_some() => {
                    receivers.extend(owner.cloned());
                }
                Some((ExprNode::Const { .. }, Some(Ty::Class { id, .. }))) => {
                    receivers.insert(id.clone());
                }
                _ => unknown = true,
            }
        })
    };
    super::for_each_owned_hook_body_ref(app, &mut |owner, body| collect(body, owner));
    super::for_each_view_and_test_body_ref(app, &mut |body| collect(body, None));
    if receivers.is_empty() && !unknown {
        return;
    }
    // A receiver that names no model (`klass.import`, a concern's bare `import`) may be any.
    let known: HashSet<ClassId> = app.models.iter().map(|m| m.name.clone()).collect();
    let all = unknown || receivers.iter().any(|r| !known.contains(r));
    loop {
        let before = receivers.len();
        for m in &app.models {
            let Some(parent) = m.parent.as_ref().filter(|p| known.contains(p)) else { continue };
            if receivers.contains(parent) {
                receivers.insert(m.name.clone());
            } else if receivers.contains(&m.name) {
                receivers.insert(parent.clone());
            }
        }
        if receivers.len() == before {
            break;
        }
    }
    for m in &mut app.models {
        m.imported_by_gem = all || receivers.contains(&m.name);
    }
}

/// The forms the runtime does not carry, each reported where it is written.
pub fn refusals(app: &App) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if !locked(app) {
        return out;
    }
    // Only a scope of literals is known here; the gem writes what any scope sets into rows that leave it out.
    let scoped: HashSet<ClassId> = app
        .models
        .iter()
        .filter(|m| super::default_scope::default_scope(m).is_some() && super::default_scope::static_default_scope(m).is_none())
        .map(|m| m.name.clone())
        .collect();
    crate::lower::for_each_emit_body_ref(app, &mut |body| {
        walk(body, &mut |e| {
            if let Some(why) = is_import(e).then(|| refusal(e).or_else(|| scope_refusal(e, &scoped))).flatten() {
                out.push(Diagnostic::unsupported(e.span, None, GEM, why));
            }
        })
    });
    out
}

fn scope_refusal(call: &Expr, scoped: &HashSet<ClassId>) -> Option<String> {
    let ExprNode::Send { recv, method, args, .. } = &*call.node else { return None };
    let Some(Ty::Class { id, .. }) = recv.as_ref().and_then(|r| r.ty.as_ref()) else { return None };
    let rows = args.iter().filter(|a| !matches!(&*a.node, ExprNode::Hash { .. })).last()?;
    let Some(Ty::Array { elem }) = &rows.ty else { return None };
    (scoped.contains(id) && matches!(&**elem, Ty::Hash { .. } | Ty::Record { .. } | Ty::Array { .. }))
        .then(|| format!("`{}` given hashes or rows of a model with a computed `default_scope` is not modeled", method.as_str()))
}

fn refusal(call: &Expr) -> Option<String> {
    let ExprNode::Send { method, args, block, .. } = &*call.node else { return None };
    let positional = |e: &Expr| !matches!(&*e.node, ExprNode::Hash { kwargs: true, .. });
    if block.is_some() || args.iter().any(|a| matches!(&*a.node, ExprNode::Splat { .. })) {
        return Some(format!("`{}` given a splat or a block is not modeled", method.as_str()));
    }
    for arg in args {
        if matches!(&*arg.node, ExprNode::KeywordSplat { .. }) {
            return Some(format!("`{}` given options whose names are not written out is not modeled", method.as_str()));
        }
        let ExprNode::Hash { entries, .. } = &*arg.node else {
            // An options Hash built elsewhere: the gem reads the last argument, whichever Hash it is.
            if positional(arg) && matches!(&arg.ty, Some(Ty::Hash { .. } | Ty::Record { .. })) {
                return Some(format!("`{}` given its options in a variable is not modeled; write them in the call", method.as_str()));
            }
            continue;
        };
        for (key, _) in entries {
            match &*key.node {
                ExprNode::Lit { value: Literal::Sym { value } } if OPTIONS.contains(&value.as_str()) => {}
                ExprNode::Lit { value: Literal::Sym { value } } => {
                    return Some(format!("`{}`'s `{}:` option is not modeled", method.as_str(), value.as_str()));
                }
                _ => return Some(format!("`{}` given options whose names are not written out is not modeled", method.as_str())),
            }
        }
    }
    None
}

fn walk(e: &Expr, f: &mut impl FnMut(&Expr)) {
    f(e);
    e.node.for_each_child(&mut |c| walk(c, f));
}

/// `import(records, { validate: false })`: the gem reads a trailing Hash, braces or not; the runtime takes keywords.
fn options_as_keywords(e: &mut Expr) {
    e.node.for_each_child_mut(&mut options_as_keywords);
    if !is_import(e) {
        return;
    }
    if let ExprNode::Send { args, .. } = &mut *e.node
        && let Some(last) = args.last_mut()
        && let ExprNode::Hash { kwargs, .. } = &mut *last.node
    {
        *kwargs = true;
    }
}
