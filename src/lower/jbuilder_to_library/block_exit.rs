use super::{is_json_receiver, is_literal_value, mentions_json, seq, stmts_of};
use crate::expr::{Expr, ExprNode, Literal};

pub(super) fn resolve_next(body: &Expr) -> Option<Expr> {
    has_next(body).then(|| resolve(body))
}

fn has_next(e: &Expr) -> bool {
    if matches!(&*e.node, ExprNode::Next { .. }) {
        return true;
    }
    let mut found = false;
    e.node.for_each_child(&mut |c| found = found || has_next(c));
    found
}

fn resolve(e: &Expr) -> Expr {
    let mut out = e.clone();
    match &mut *out.node {
        ExprNode::Seq { exprs } => {
            for s in exprs {
                *s = resolve(s);
            }
        }
        ExprNode::If { then_branch, else_branch, .. } => {
            *then_branch = resolve(then_branch);
            *else_branch = resolve(else_branch);
        }
        ExprNode::BeginRescue { body, rescues, .. } => {
            *body = resolve(body);
            for r in rescues {
                r.body = resolve(&r.body);
            }
        }
        ExprNode::Send { recv, block: Some(block), .. } => {
            let on_json = recv.as_ref().is_some_and(is_json_receiver);
            // Not every block: a `next` in `xs.map { … }` gives the block's value.
            if on_json || mentions_json(block) {
                if let ExprNode::Lambda { body, .. } = &mut *block.node {
                    let inner = resolve(body);
                    *body = seq(until_next(stmts_of(&inner)));
                }
            }
        }
        _ => {}
    }
    out
}

fn may_skip(stmts: &[&Expr]) -> bool {
    stmts.iter().any(|s| match &*s.node {
        ExprNode::Next { .. } => true,
        ExprNode::If { then_branch, else_branch, .. } => {
            may_skip(&own_stmts(then_branch)) || may_skip(&own_stmts(else_branch))
        }
        _ => false,
    })
}

fn until_next(stmts: Vec<&Expr>) -> Vec<Expr> {
    let mut out: Vec<Expr> = Vec::new();
    for (i, stmt) in stmts.iter().enumerate() {
        match &*stmt.node {
            // Not dropped with the `next`: Ruby evaluates its value.
            ExprNode::Next { value } => {
                out.extend(value.iter().filter(|v| !is_literal_value(v)).cloned());
                return out;
            }
            ExprNode::If { cond, then_branch, else_branch } if may_skip(&[*stmt]) => {
                let side = |branch: &Expr| -> Expr {
                    let mut run = own_stmts(branch);
                    run.extend(&stmts[i + 1..]);
                    seq(until_next(run))
                };
                out.push(Expr::new(
                    stmt.span,
                    ExprNode::If { cond: cond.clone(), then_branch: side(then_branch), else_branch: side(else_branch) },
                ));
                return out;
            }
            _ => out.push((*stmt).clone()),
        }
    }
    out
}

fn own_stmts(branch: &Expr) -> Vec<&Expr> {
    match &*branch.node {
        ExprNode::Lit { value: Literal::Nil } => Vec::new(),
        _ => stmts_of(branch),
    }
}
