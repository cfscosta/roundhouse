use super::{is_json_receiver, is_literal_value, mentions_json, send, seq, stmts_of, var_ref};
use crate::det::HashSet;
use crate::expr::{Expr, ExprNode, LValue, Literal};
use crate::ident::{Symbol, VarId};
use crate::span::Span;

pub(super) fn resolve_next(body: &Expr) -> Option<Expr> {
    has_next(body).then(|| {
        let mut taken = HashSet::default();
        super::collect_names(body, false, &mut taken);
        resolve(body, &mut Flags { taken })
    })
}

struct Flags {
    taken: HashSet<Symbol>,
}

impl Flags {
    fn fresh(&mut self) -> Symbol {
        let name = (0u32..).map(|i| Symbol::from(format!("jb_next{i}"))).find(|n| !self.taken.contains(n)).expect("an unused name");
        self.taken.insert(name.clone());
        name
    }
}

fn has_next(e: &Expr) -> bool {
    if matches!(&*e.node, ExprNode::Next { .. }) {
        return true;
    }
    let mut found = false;
    e.node.for_each_child(&mut |c| found = found || has_next(c));
    found
}

fn resolve(e: &Expr, flags: &mut Flags) -> Expr {
    let mut out = e.clone();
    match &mut *out.node {
        ExprNode::Seq { exprs } => {
            for s in exprs {
                *s = resolve(s, flags);
            }
        }
        ExprNode::If { then_branch, else_branch, .. } => {
            *then_branch = resolve(then_branch, flags);
            *else_branch = resolve(else_branch, flags);
        }
        ExprNode::BeginRescue { body, rescues, .. } => {
            *body = resolve(body, flags);
            for r in rescues {
                r.body = resolve(&r.body, flags);
            }
        }
        ExprNode::Send { recv, block: Some(block), .. } => {
            let on_json = recv.as_ref().is_some_and(is_json_receiver);
            // Not every block: a `next` in `xs.map { … }` gives the block's value.
            if on_json || mentions_json(block) {
                if let ExprNode::Lambda { body, .. } = &mut *block.node {
                    let inner = resolve(body, flags);
                    *body = seq(until_next(stmts_of(&inner), None, flags));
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

fn always_skips(stmts: &[&Expr]) -> bool {
    stmts.iter().any(|s| match &*s.node {
        ExprNode::Next { .. } => true,
        ExprNode::If { then_branch, else_branch, .. } => {
            always_skips(&own_stmts(then_branch)) && always_skips(&own_stmts(else_branch))
        }
        _ => false,
    })
}

fn until_next<'a>(stmts: Vec<&'a Expr>, flag: Option<&Symbol>, flags: &mut Flags) -> Vec<Expr> {
    let mut out: Vec<Expr> = Vec::new();
    for (i, stmt) in stmts.iter().enumerate() {
        match &*stmt.node {
            // Not dropped with the `next`: Ruby evaluates its value.
            ExprNode::Next { value } => {
                out.extend(value.iter().filter(|v| !is_literal_value(v)).cloned());
                out.extend(flag.map(|f| set(f, true)));
                return out;
            }
            ExprNode::If { cond, then_branch, else_branch } if may_skip(&[*stmt]) => {
                let (then_own, else_own) = (own_stmts(then_branch), own_stmts(else_branch));
                let rest = &stmts[i + 1..];
                let branch = |then_branch, else_branch| {
                    Expr::new(stmt.span, ExprNode::If { cond: cond.clone(), then_branch, else_branch })
                };
                // Not in both branches when both go on: each such `if` would double what follows it.
                if rest.is_empty() || always_skips(&then_own) || always_skips(&else_own) {
                    let mut side = |mut own: Vec<&'a Expr>| {
                        own.extend(rest);
                        seq(until_next(own, flag, flags))
                    };
                    out.push(branch(side(then_own), side(else_own)));
                    return out;
                }
                let own = match flag {
                    Some(f) => f.clone(),
                    None => {
                        let f = flags.fresh();
                        out.push(set(&f, false));
                        f
                    }
                };
                let then_branch = seq(until_next(then_own, Some(&own), flags));
                let else_branch = seq(until_next(else_own, Some(&own), flags));
                out.push(branch(then_branch, else_branch));
                out.push(Expr::new(
                    stmt.span,
                    ExprNode::If {
                        cond: send(Some(var_ref(own.clone())), "!", Vec::new(), None, false),
                        then_branch: seq(until_next(rest.to_vec(), Some(&own), flags)),
                        else_branch: seq(Vec::new()),
                    },
                ));
                return out;
            }
            _ => out.push((*stmt).clone()),
        }
    }
    out
}

fn set(flag: &Symbol, value: bool) -> Expr {
    Expr::new(
        Span::synthetic(),
        ExprNode::Assign {
            target: LValue::Var { id: VarId(0), name: flag.clone() },
            value: Expr::new(Span::synthetic(), ExprNode::Lit { value: Literal::Bool { value } }),
        },
    )
}

fn own_stmts(branch: &Expr) -> Vec<&Expr> {
    match &*branch.node {
        ExprNode::Lit { value: Literal::Nil } => Vec::new(),
        _ => stmts_of(branch),
    }
}
