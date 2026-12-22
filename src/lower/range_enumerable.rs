// Not each target's Range: an Integer or Date range's Enumerable calls go through `to_a`, the Array every target already answers.
use crate::expr::{Expr, ExprNode};
use crate::ident::Symbol;
use crate::ty::Ty;

// Not `each_with_index` / `each_slice`: they answer their receiver, which `to_a` would turn into an Array.
pub(crate) const THROUGH_ARRAY: &[&str] = &[
    "map", "collect", "flat_map", "collect_concat", "filter_map", "select", "filter", "reject",
    "reduce", "inject", "each_with_object", "sort_by", "group_by", "partition", "min_by", "max_by",
    "find", "detect", "find_all", "minmax_by", "any?", "all?", "none?", "index_by", "index_with", "zip",
];

pub(crate) const ANSWERS_RANGE: &[&str] = &["each", "each_with_index", "reverse_each"];

/// What `to_a` of this range holds. Not a Time or Float range: Ruby raises "can't iterate" on those.
pub(crate) fn iterated_elem(ty: Option<&Ty>) -> Option<Ty> {
    let Some(Ty::Class { id, args }) = ty else { return None };
    let [elem] = args.as_slice() else { return None };
    if id.0.as_str() != "Range" {
        return None;
    }
    let elem = elem.clone().strip_nil();
    matches!(elem, Ty::Int | Ty::Date | Ty::Untyped).then_some(elem)
}

pub(crate) fn rewrite_node(expr: &mut Expr) {
    let ExprNode::Send { recv: Some(r), method, .. } = &mut *expr.node else { return };
    if !THROUGH_ARRAY.contains(&method.as_str()) {
        return;
    }
    let Some(elem) = iterated_elem(r.ty.as_ref()) else { return };
    // Not an endless range: `(1..).find { … }` stops at its first hit, where `to_a` raises RangeError.
    if matches!(&*r.node, ExprNode::Range { end: None, .. }) {
        return;
    }
    let span = r.span;
    let range = std::mem::replace(r, Expr::new(span, ExprNode::Lit { value: crate::expr::Literal::Nil }));
    let mut to_a = Expr::new(
        span,
        ExprNode::Send { recv: Some(range), method: Symbol::from("to_a"), args: vec![], block: None, parenthesized: false },
    );
    to_a.ty = Some(Ty::Array { elem: std::sync::Arc::new(elem) });
    *r = to_a;
}
