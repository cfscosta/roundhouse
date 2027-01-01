//! A job's `limits_concurrency` for a runtime that replays no class body (Spinel): the key as a method of the job, and the limit,
//! its duration and what a conflict does as methods of the class. Only where the jobs are kept in solid_queue's tables.

use crate::App;
use crate::dialect::LibraryClass;
use crate::expr::{Expr, ExprNode, Literal};

pub const KEY: &str = "concurrency_key";
pub const LIMIT: &str = "_concurrency_limit";

pub fn declaration(lc: &LibraryClass) -> Option<&Expr> {
    lc.calls().filter(|call| plain(call)).last()
}

fn plain(call: &Expr) -> bool {
    matches!(&*call.node, ExprNode::Send { recv: None, method, .. } if method.as_str() == "limits_concurrency")
}

/// On this class, behind a condition or not.
fn sent_here(e: &Expr) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Send { recv, method, .. } if method.as_str() == "limits_concurrency" && recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef)));
    e.node.for_each_child(&mut |c| found = found || sent_here(c));
    found
}

pub fn sent(e: &Expr) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Send { method, .. } if method.as_str() == "limits_concurrency");
    e.node.for_each_child(&mut |c| found = found || sent(c));
    found
}

/// The declarations of a class that no method was written from, one behind a condition included.
pub fn unread(lc: &LibraryClass) -> Vec<crate::span::Span> {
    let read = lc.methods().any(|m| m.name.as_str() == LIMIT);
    lc.calls()
        .filter(|call| sent(call) && !(read && sent_here(call)))
        .map(|call| call.span)
        .collect()
}

/// Whether the app writes one anywhere, a concern's hook or a helper of the class included.
pub fn written(app: &App) -> bool {
    app.library_classes.iter().any(|lc| lc.calls().any(sent) || lc.methods().any(|m| sent(&m.body)))
}

pub(super) fn expand(app: &mut App) {
    if app.solid_queue.is_empty() {
        return;
    }
    for lc in app.library_classes.iter_mut().filter(|lc| !lc.is_module) {
        // The last one stands, and one behind a condition may not have run.
        if lc.calls().filter(|call| sent_here(call)).last().is_some_and(|call| !plain(call)) {
            continue;
        }
        let Some(source) = declaration(lc).and_then(source) else { continue };
        let (parsed, diags) = super::prism::scope(|| super::library_class::ingest_library_classes(source.as_bytes(), "<limits>"));
        let name = lc.name.0.clone();
        match parsed {
            Ok(classes) if diags.is_empty() => lc.add_methods(classes.into_iter().flat_map(|c| c.into_methods()).map(|mut m| {
                m.enclosing_class = Some(name.clone());
                m
            })),
            _ => super::survey::record_synthesis_failure("<limits>", &format!("limits_concurrency of `{}`", name.as_str()), &diags),
        }
    }
}

/// `None` for a declaration that is not read whole, which `project::report_solid_queue_store` reports.
fn source(call: &Expr) -> Option<String> {
    let ExprNode::Send { args, block: None, .. } = &*call.node else { return None };
    let [options] = args.as_slice() else { return None };
    let ExprNode::Hash { entries, .. } = &*options.node else { return None };
    let (mut key, mut group) = (None, "self.class.name.to_s\n".to_string());
    let (mut group_args, mut limit, mut duration, mut discards) = (Vec::new(), "1".to_string(), "180.0".to_string(), false);
    let mut group_params = Vec::new();
    for (name, value) in entries {
        let ExprNode::Lit { value: Literal::Sym { value: name } } = &*name.node else { return None };
        // A local of the class body is not in scope in the methods written here.
        if crate::lower::route_guards::reads_outer_local(value, &mut Vec::new()) {
            return None;
        }
        let text = || crate::emit::ruby::expr::emit_expr(value);
        match name.as_str() {
            "key" => key = Some(parameter(value)?),
            "group" => (group_params, group_args, group) = parameter(value)?,
            "to" => limit = text(),
            "duration" => duration = format!("({}).to_f", text()),
            "on_conflict" => match &*value.node {
                ExprNode::Lit { value: Literal::Sym { value } } => discards = value.as_str() == "discard",
                _ => return None,
            },
            _ => return None,
        }
    }
    let (params, given, body) = key?;
    let head = |params: &[String]| if params.is_empty() { String::new() } else { format!("({})", params.join(", ")) };
    Some(format!(
        "class JobLimitsSynth\ndef _concurrency_param{}\n{body}\nend\ndef _concurrency_group{}\n{group}\nend\n\
         def {KEY}\nparam = _concurrency_param{}\nconcurrency_key_of(_concurrency_group{}, param)\nend\n\
         def self.{LIMIT}\n({limit}).to_i\nend\ndef self._concurrency_duration\n{duration}\nend\ndef self._concurrency_discards\n{discards}\nend\nend\n",
        head(&params),
        head(&group_params),
        head(&given),
        head(&group_args),
    ))
}

/// The parameters, what the job passes for them, and the body: the gem runs a Proc on the job with its arguments.
fn parameter(value: &Expr) -> Option<(Vec<String>, Vec<String>, String)> {
    match &*value.node {
        ExprNode::Lit { value: Literal::Str { .. } | Literal::Sym { .. } } => {
            Some((Vec::new(), Vec::new(), format!("({}).to_s", crate::emit::ruby::expr::emit_expr(value))))
        }
        // Not `"#{name}/nightly"`: it is the class that evaluates it, once.
        ExprNode::StringInterp { .. } => None,
        ExprNode::Lambda { params, rest_param, extra_params, block_param: None, body, .. } => {
            let mut names: Vec<String> = params.iter().map(|p| p.as_str().to_string()).collect();
            let mut given: Vec<String> = (0..names.len()).map(|i| format!("arguments[{i}]")).collect();
            let mut position = names.len();
            let unread = |name: &str| name.is_empty() || !mentions(body, name);
            if rest_param.as_ref().is_some_and(|r| !unread(r.as_str())) {
                return None;
            }
            for p in extra_params {
                let at = position;
                position += usize::from(!p.keyword && !p.rest && !p.forwarding);
                let nil = p.default.as_ref().is_none_or(|d| matches!(&*d.node, ExprNode::Lit { value: Literal::Nil }));
                // Not a default that may do something: the job's argument left out would run it.
                if unread(p.name.as_str()) && p.default.as_ref().is_none_or(|d| matches!(&*d.node, ExprNode::Lit { .. })) {
                    continue;
                }
                if p.rest || p.forwarding || !nil {
                    return None;
                }
                names.push(p.name.as_str().to_string());
                given.push(if p.keyword {
                    // One left at its nil default leaves no Hash where every keyword is.
                    if p.default.is_some() { return None }
                    format!("arguments[-1][:{}]", p.name.as_str())
                } else {
                    format!("arguments[{at}]")
                });
            }
            Some((names, given, crate::emit::ruby::expr::emit_expr(body)))
        }
        _ => None,
    }
}

fn mentions(e: &Expr, local: &str) -> bool {
    if matches!(&*e.node, ExprNode::Var { name, .. } if name.as_str() == local)
        || matches!(&*e.node, ExprNode::Send { recv: None, method, args, .. } if args.is_empty() && method.as_str() == local)
    {
        return true;
    }
    let mut found = false;
    e.node.for_each_child(&mut |c| found = found || mentions(c, local));
    found
}
