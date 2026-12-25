//! `if (x = v)` → `x = v; if x`, for the targets with no assignment expression that a later statement can read.
//!
//! Go's `if x := v; x != nil` and Rust's `if let x = v` scope the local to the `if`, where Ruby's lives on after it,
//! and neither has a form under `unless` (`!(…)`). Only an assignment Ruby always runs first moves: the condition
//! itself, the left of `&&` / `||`, or a call's receiver. One behind a short circuit stays where it is.

use crate::app::App;
use crate::build_target::BuildTarget;
use crate::expr::{Expr, ExprNode, LValue};

pub(super) fn apply(app: &mut App, target: BuildTarget) {
    if !matches!(target, BuildTarget::Go | BuildTarget::Rust) {
        return;
    }
    super::for_each_hook_body(app, &mut |body| statement(body));
    for view in &mut app.views {
        statement(&mut view.body);
    }
}

/// `e` stands where a statement list may: a body, a branch, a member of a `Seq`.
fn statement(e: &mut Expr) {
    match &mut *e.node {
        ExprNode::Seq { exprs } => {
            let mut out = Vec::with_capacity(exprs.len());
            for mut child in exprs.drain(..) {
                let was_seq = matches!(&*child.node, ExprNode::Seq { .. });
                statement(&mut child);
                match &mut *child.node {
                    ExprNode::Seq { exprs } if !was_seq => out.append(exprs),
                    _ => out.push(child),
                }
            }
            *exprs = out;
        }
        ExprNode::If { cond, then_branch, else_branch } => {
            value(cond);
            statement(then_branch);
            statement(else_branch);
            let mut moved = Vec::new();
            take_leading(cond, &mut moved);
            if !moved.is_empty() {
                let (span, ty) = (e.span, e.ty.clone());
                let test = std::mem::replace(e, Expr::new(span, ExprNode::Seq { exprs: Vec::new() }));
                moved.push(test);
                *e = Expr::new(span, ExprNode::Seq { exprs: moved });
                e.ty = ty;
            }
        }
        ExprNode::While { cond, body, .. } => {
            value(cond);
            statement(body);
        }
        ExprNode::BeginRescue { body, rescues, else_branch, ensure, .. } => {
            statement(body);
            rescues.iter_mut().for_each(|r| statement(&mut r.body));
            else_branch.iter_mut().chain(ensure.iter_mut()).for_each(|x| statement(x));
        }
        _ => value(e),
    }
}

/// `e` is read as a value: only a block's body inside it holds statements.
fn value(e: &mut Expr) {
    if let ExprNode::Lambda { body, .. } = &mut *e.node {
        statement(body);
    } else {
        e.node.for_each_child_mut(&mut value);
    }
}

fn take_leading(cond: &mut Expr, moved: &mut Vec<Expr>) {
    match &mut *cond.node {
        ExprNode::Assign { target: LValue::Var { id, name }, value } => {
            let mut read = Expr::new(cond.span, ExprNode::Var { id: *id, name: name.clone() });
            read.ty = value.ty.clone().or_else(|| cond.ty.clone());
            take_value(value, moved);
            moved.push(std::mem::replace(cond, read));
        }
        ExprNode::BoolOp { left, .. } => take_leading(left, moved),
        ExprNode::Send { recv: Some(recv), .. } => take_leading(recv, moved),
        ExprNode::Seq { exprs } if exprs.len() == 1 => take_leading(&mut exprs[0], moved),
        _ => {}
    }
}

/// `a = b = v`: neither target reads an assignment as the value it assigns.
fn take_value(value: &mut Expr, moved: &mut Vec<Expr>) {
    if matches!(&*value.node, ExprNode::Assign { target: LValue::Var { .. }, .. }) {
        take_leading(value, moved);
    }
}
