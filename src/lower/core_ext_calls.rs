//! ActiveSupport's methods on `Array`, `String`, `Hash` and `Integer` that no emitted tree defines, as calls of
//! `runtime/ruby/active_support_ext.rb` with the receiver as the first argument.
//!
//! `check` passed these calls and the program raised `NoMethodError`: no tree reopens the class, and Spinel
//! cannot dispatch a method an app defines on one. Only a receiver of the exact type is rewritten.

use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{Symbol, VarId};
use crate::ty::Ty;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Receiver {
    Array,
    /// An Array, or a Relation, which Rails has delegate the call to its records.
    Records,
    String,
    Integer,
}

impl Receiver {
    fn matches(self, ty: Option<&Ty>) -> bool {
        match self {
            Receiver::Array => matches!(ty, Some(Ty::Array { .. })),
            Receiver::Records => matches!(ty, Some(Ty::Array { .. } | Ty::Relation { .. })),
            Receiver::String => matches!(ty, Some(Ty::Str)),
            Receiver::Integer => matches!(ty, Some(Ty::Int)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Never,
    Optional,
    Required,
}

struct Call {
    receiver: Receiver,
    name: &'static str,
    args: std::ops::RangeInclusive<usize>,
    block: Block,
    runtime_name: &'static str,
}

const fn call(receiver: Receiver, name: &'static str, args: std::ops::RangeInclusive<usize>, block: Block, runtime_name: &'static str) -> Call {
    Call { receiver, name, args, block, runtime_name }
}

const CALLS: &[Call] = &[
    call(Receiver::Array, "from", 1..=1, Block::Never, "array_from"),
    call(Receiver::Array, "to", 1..=1, Block::Never, "array_to"),
    call(Receiver::Records, "in_groups", 1..=2, Block::Optional, "in_groups"),
    call(Receiver::Records, "in_groups_of", 1..=2, Block::Optional, "in_groups_of"),
    call(Receiver::Records, "split", 0..=1, Block::Never, "array_split"),
    call(Receiver::Records, "split", 0..=0, Block::Required, "array_split_by"),
    call(Receiver::Array, "extract!", 0..=0, Block::Required, "array_extract!"),
    call(Receiver::String, "from", 1..=1, Block::Never, "string_from"),
    call(Receiver::String, "to", 1..=1, Block::Never, "string_to"),
    call(Receiver::Integer, "multiple_of?", 1..=1, Block::Never, "multiple_of?"),
];

pub(crate) fn rewrite_node(expr: &mut Expr) -> bool {
    ground_call(expr) || ground_string_at(expr) || ground_hash_slice_bang(expr) || ground_by_key(expr)
}

fn active_support(expr: &Expr) -> Expr {
    Expr::new(expr.span, ExprNode::Const { path: vec![Symbol::from("ActiveSupport")] })
}

fn plain(args: &[Expr]) -> bool {
    !args.iter().any(|a| matches!(&*a.node, ExprNode::Splat { .. } | ExprNode::KeywordSplat { .. } | ExprNode::Hash { kwargs: true, .. }))
}

fn ground_call(expr: &mut Expr) -> bool {
    let support = active_support(expr);
    let ExprNode::Send { recv: recv @ Some(_), method, args, block, parenthesized } = &mut *expr.node else { return false };
    let ty = recv.as_ref().and_then(|r| r.ty.as_ref());
    let Some(call) = CALLS.iter().find(|c| {
        c.name == method.as_str()
            && c.receiver.matches(ty)
            && c.args.contains(&args.len())
            && match c.block {
                Block::Never => block.is_none(),
                Block::Optional => true,
                Block::Required => block.is_some(),
            }
    }) else {
        return false;
    };
    // Not any argument: a scope chain is typed as an Array of its model, and its `from(subquery)` is SQL.
    let of_records = matches!(ty, Some(Ty::Array { elem }) if matches!(&**elem, Ty::Class { .. }));
    let position = |arg: &Expr| match arg.ty.as_ref() {
        Some(Ty::Int) => true,
        Some(Ty::Untyped) => !of_records,
        _ => false,
    };
    if !plain(args) || (matches!(call.name, "from" | "to") && !position(&args[0])) {
        return false;
    }
    let receiver = recv.replace(support).expect("matched Some");
    args.insert(0, receiver);
    *method = Symbol::from(call.runtime_name);
    *parenthesized = true;
    true
}

/// `String#at` is `self[position]`, whatever the position is.
fn ground_string_at(expr: &mut Expr) -> bool {
    let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &mut *expr.node else { return false };
    if method.as_str() != "at" || args.len() != 1 || !plain(args) || !matches!(recv.ty.as_ref(), Some(Ty::Str)) {
        return false;
    }
    *method = Symbol::from("[]");
    true
}

/// `Hash#slice!(*keys)`: the keys as one list. `String#slice!` is Ruby's own.
fn ground_hash_slice_bang(expr: &mut Expr) -> bool {
    let (span, support) = (expr.span, active_support(expr));
    let ExprNode::Send { recv: recv @ Some(_), method, args, block: None, parenthesized } = &mut *expr.node else { return false };
    if method.as_str() != "slice!" || !matches!(recv.as_ref().and_then(|r| r.ty.as_ref()), Some(Ty::Hash { .. })) {
        return false;
    }
    let receiver = recv.replace(support).expect("matched Some");
    let keys = Expr::new(span, ExprNode::Array { elements: std::mem::take(args), style: Default::default() });
    *args = vec![receiver, keys];
    *method = Symbol::from("hash_slice!");
    *parenthesized = true;
    true
}

/// `list.minimum(:price)` → `ActiveSupport.minimum(list, :price) { |e| e.price }`. The key goes twice: the block
/// spares Spinel a call by name, and the runtime hands the name to a Relation, which answers in SQL.
fn ground_by_key(expr: &mut Expr) -> bool {
    let (span, support) = (expr.span, active_support(expr));
    let ExprNode::Send { recv: recv @ Some(_), method, args, block, parenthesized } = &mut *expr.node else { return false };
    if block.is_some() || !matches!(recv.as_ref().and_then(|r| r.ty.as_ref()), Some(Ty::Array { .. })) {
        return false;
    }
    let key = match args.first().map(|k| &*k.node) {
        Some(ExprNode::Lit { value: Literal::Sym { value } }) => value.clone(),
        _ => return false,
    };
    let filter = match (method.as_str(), args.len()) {
        ("minimum" | "maximum", 1) => None,
        ("in_order_of", 2) if plain(args) => Some(Expr::new(span, ExprNode::Lit { value: Literal::Bool { value: true } })),
        ("in_order_of", 3) => {
            let Some(filter) = filter_option(&args[2]) else { return false };
            args.pop();
            Some(filter)
        }
        _ => return false,
    };
    args.extend(filter);
    let element = Symbol::from("__core_ext_elem");
    let read = Expr::new(span, ExprNode::Var { id: VarId(0), name: element.clone() });
    let body = Expr::new(span, ExprNode::Send { recv: Some(read), method: key, args: Vec::new(), block: None, parenthesized: false });
    *block = Some(Expr::new(span, ExprNode::Lambda {
        params: vec![element], rest_param: None, extra_params: Vec::new(), block_param: None, block_locals: Vec::new(), body, block_style: Default::default(),
    }));
    let receiver = recv.replace(support).expect("matched Some");
    args.insert(0, receiver);
    *parenthesized = true;
    true
}

/// The value of a lone `filter:` keyword.
fn filter_option(arg: &Expr) -> Option<Expr> {
    let ExprNode::Hash { entries, kwargs: true, .. } = &*arg.node else { return None };
    let [(key, value)] = entries.as_slice() else { return None };
    matches!(&*key.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "filter").then(|| value.clone())
}
