//! An additional instantiation of the same Ruby methods for flat, schema-checked
//! hash reads. The string overload and standalone library keep their own types.
use super::{CONTRACT, parse_library_with_rbs, specialize};
use crate::{
    Symbol, Ty,
    dialect::LibraryClass,
    expr::{Expr, ExprNode as N, Literal},
};

const METHODS: &[(&str, &str)] = &[
    ("where", "filter_hash"),
    ("not", "exclude_hash"),
    ("where_args!", "where_hash_args!"),
    ("add_condition", "add_hash_condition"),
    ("bound_text", "scalar_text"),
    ("hash_conditions", "hash_conditions"),
    ("hash_has_empty_in?", "hash_has_empty_in?"),
    ("column_predicate", "column_predicate"),
    ("value_predicate", "value_predicate"),
    ("list_predicate", "list_predicate"),
    ("array_with_ranges_predicate", "array_with_ranges_predicate"),
    ("escape_list", "escape_list"),
];

const SUBQUERIES: &[(&str, &str)] = &[
    ("where", "filter_subquery"),
    ("not", "exclude_subquery"),
    ("where_args!", "where_subquery_args!"),
    ("add_condition", "add_subquery_condition"),
    ("hash_conditions", "subquery_conditions"),
    ("hash_has_empty_in?", "subquery_has_empty_in?"),
    ("column_predicate", "subquery_column_predicate"),
    ("value_predicate", "subquery_value_predicate"),
];

pub(super) fn extend(relation: &mut LibraryClass, source: &str) -> Result<(), String> {
    instance(relation, source, false)?;
    instance(relation, source, true)
}

fn instance(relation: &mut LibraryClass, source: &str, subquery: bool) -> Result<(), String> {
    let (methods, contract) = if subquery {
        (SUBQUERIES, include_str!("../../../runtime/contracts/active_record_subquery.rbs"))
    } else {
        (METHODS, include_str!("../../../runtime/contracts/active_record_hash_read.rbs"))
    };
    let sig = format!("{}\n{CONTRACT}\n{contract}", include_str!("../../../runtime/ruby/active_record/relation.rbs"));
    let classes =
        parse_library_with_rbs(source.as_bytes(), &sig, "runtime/ruby/active_record/relation.rb")?;
    let instance = classes.iter().find(|c| c.name == relation.name).ok_or("missing Relation")?;
    if subquery {
        super::projected_methods(relation, instance)?;
    }
    for &(source_name, name) in methods {
        let mut definitions = instance.methods().filter(|m| m.name.as_str() == source_name);
        let Some(method) = definitions.next() else {
            return Err(format!("missing Relation#{source_name}"));
        };
        if definitions.next().is_some() || method.body.span.is_synthetic() {
            return Err(format!("expected one definition of Relation#{source_name}"));
        }
        let mut m = method.clone();
        m.name = name.into();
        let Some(Ty::Fn(sig)) = &m.signature else {
            return Err(format!("untyped predicate {name}"));
        };
        let operand = |ty: &Ty| if subquery {
            matches!(ty, Ty::Class { id, .. } if matches!(id.0.as_str(), "Subquery" | "ActiveRecord::Subquery"))
        } else { scalar(ty) };
        let list = matches!(name, "list_predicate" | "array_with_ranges_predicate" | "escape_list");
        let Some((param, ty)) = m.params.iter().zip(sig.params.iter()).find(|(_, p)| {
            if list {
                return matches!(&*p.ty,Ty::Array{elem} if **elem==Ty::Untyped);
            }
            matches!(&*p.ty, Ty::Hash { key, value } if **key == Ty::Str && operand(value))
                || operand(&p.ty)
        }) else {
            return Err(format!("missing predicate input for {name}"));
        };
        let hash = matches!(*ty.ty, Ty::Hash { .. });
        let param = param.name.clone();
        if super::super::params_permit::assigns_local(&m.body, &param) && source_name != "value_predicate"
        {
            return Err(format!("reassigned predicate input in {name}"));
        }
        let env = Domain {
            subquery,
            hash: hash.then_some(&param),
            scalar: (!hash && !list).then_some(&param),
            seed: name == "where_hash_args!"
                && relation.methods().any(|m| m.name.as_str() == "first_or_create"),
        };
        simplify(&mut m.body, &env);
        specialize(&mut m)?;
        discard_each_result(&mut m.body);
        if name == "array_with_ranges_predicate" {
            remove_empty_iterations(&mut m.body);
        }
        if super::super::params_permit::assigns_local(&m.body, &param) {
            return Err(format!("reassigned predicate input in {name}"));
        }
        relation.add_method(m);
    }
    Ok(())
}

fn scalar(ty: &Ty) -> bool {
    matches!(ty, Ty::Union { variants } if variants.iter().all(|v| matches!(v, Ty::Nil | Ty::Int | Ty::Bool | Ty::Str) || matches!(v, Ty::Array{elem} if **elem == Ty::Untyped)))
}

// Only the flat reads admitted by the caller have these properties. No
// alias, codec, enum, decimal scale or nested list. A qualified key also
// requires schema validation of the joined column before calling the host.
struct Domain<'a> {
    seed: bool,
    subquery: bool,
    hash: Option<&'a Symbol>,
    scalar: Option<&'a Symbol>,
}

fn cast_array(value: &mut Expr) {
    let target_ty = Ty::Array { elem: Ty::Untyped.into() };
    let mut raw = value.clone();
    raw.ty = Some(Ty::Untyped);
    *value = super::super::typing::with_ty(
        Expr::new(raw.span, N::Cast { value: raw, target_ty: target_ty.clone() }),
        target_ty,
    );
}

fn simplify(e: &mut Expr, domain: &Domain<'_>) {
    if let N::Send { recv: Some(r), method, block: Some(b), args, .. } = &mut *e.node
        && matches!(&*r.node, N::Var {name,..} if Some(name)==domain.hash)
        && method.as_str() == "each"
        && args.is_empty()
        && let N::Lambda { params, body, .. } = &mut *b.node
        && let [_, value] = params.as_slice()
        && !super::super::params_permit::assigns_local(body, value)
    {
        simplify(body, &Domain { seed: false, subquery: domain.subquery, hash: None, scalar: Some(value) });
        return;
    }
    if let N::Send { method, block: Some(b), .. } = &mut *e.node
        && matches!(method.as_str(), "map" | "any?" | "each")
        && let N::Lambda { params, body, .. } = &mut *b.node
        && let [v] = params.as_slice()
        && !super::super::params_permit::assigns_local(body, v)
    {
        simplify(body, &Domain { seed: false, subquery: domain.subquery, hash: None, scalar: Some(v) });
    }
    if matches!(&*e.node, N::Lambda { .. }) {
        return;
    }
    e.node.for_each_child_mut(&mut |c| simplify(c, domain));
    // A block value remains a union in storage. Narrow the immediate
    // empty? guard only on the array path (Set is outside this domain).
    if let N::If { cond, then_branch, .. } = &mut *e.node
        && let N::BoolOp { op: crate::expr::BoolOpKind::Or, left, right, .. } = &*cond.node
        && matches!(&*right.node, N::Lit { value: Literal::Bool { value: false } })
        && let N::Send { recv: Some(r), method, args, block: None, .. } = &*left.node
        && method.as_str() == "is_a?"
        && matches!(args.as_slice(), [c] if matches!(&*c.node, N::Const { path } if matches!(path.as_slice(), [name] if name.as_str()=="Array")))
        && matches!(&*r.node, N::Var {name,..} if Some(name)==domain.scalar)
    {
        let branch = match &mut *then_branch.node {
            N::Seq { exprs } if exprs.len() == 1 => &mut exprs[0],
            _ => then_branch,
        };
        if let N::If { cond, .. } = &mut *branch.node
            && let N::Send { recv: Some(value), method, args, block: None, .. } = &mut *cond.node
            && method.as_str() == "empty?" && args.is_empty()
            && matches!(&*value.node, N::Var {name,..} if Some(name)==domain.scalar)
        {
            cast_array(value);
        }
    }
    let N::Send { recv, method, args, block: None, .. } = &mut *e.node else {
        return;
    };
    let receiver = recv.as_ref().and_then(|r| match &*r.node {
        N::Var { name, .. } => Some(name),
        _ => None,
    });
    if method.as_str() == "list_predicate"
        && recv.as_ref().is_none_or(|r| matches!(&*r.node, N::SelfRef))
        && args.len() == 3
        && matches!(&*args[2].node,N::Var{name,..} if Some(name)==domain.scalar)
    {
        cast_array(&mut args[2]);
        return;
    }
    // Both where and not send the map to a fresh relation from spawn.
    // Follow the typed argument, including when the receiver is a local.
    if matches!(method.as_str(), "where_args!" | "add_condition")
        && args
            .first()
            .is_some_and(|arg| matches!(&*arg.node, N::Var {name,..} if Some(name)==domain.hash))
    {
        let overrides = if domain.subquery { SUBQUERIES } else { METHODS };
        if let Some((_, name)) = overrides.iter().find(|(old, _)| *old == method.as_str()) {
            *method = (*name).into();
        }
        return;
    }
    // A method with the same name on another receiver is unrelated.
    if !matches!(method.as_str(), "is_a?" | "nil?" | "include?" | "[]")
        && recv.as_ref().is_some_and(|r| !matches!(&*r.node, N::SelfRef))
    {
        return;
    }
    let answer = match (method.as_str(), args.as_slice()) {
        ("is_a?", [class]) if receiver.is_some() && receiver == domain.hash => {
            let N::Const { path } = &*class.node else { return };
            if !matches!(path.as_slice(), [name] if name.as_str() == "Hash") {
                return;
            }
            true
        }
        ("nil?", []) if receiver.is_some() && receiver == domain.hash => false,
        ("is_a?", [class]) if receiver.is_some() && receiver == domain.scalar => {
            let N::Const { path } = &*class.node else { return };
            let [name] = path.as_slice() else { return };
            match name.as_str() {
                "Array" if !domain.subquery => return,
                "Relation" => domain.subquery,
                "Hash" | "Set" | "Range" | "Array" | "Base" | "PolymorphicCondition" => false,
                _ => return,
            }
        }
        ("condition_column" | "hash_column_name" | "own_column_name" | "sql_ident", [value])
        | ("column_bound_value", [_, value])
            if matches!(*value.node, N::Var { .. }) =>
        {
            *e = value.clone();
            return;
        }
        // The Ruby predicate_column_sql helper has already quoted the
        // table and column separately. No admitted key needs a different
        // model's codecs, so skip the subsequent condition-model lookup.
        ("include?", [v])
            if receiver.is_some()
                && matches!(&*v.node, N::Lit {value: Literal::Str {value}} if value == ".") =>
        {
            false
        }
        (
            "holds_hash?" | "integer_enum?" | "enum_column?" | "coded_column?"
            | "uuid_query_column?",
            [v],
        ) if matches!(*v.node, N::Var { .. }) => false,
        ("own_column?", [v]) if matches!(*v.node, N::Var { .. }) => true,
        // Only creation observes equality seeds. Its caller guarantees
        // scalar values and physical column names on the current model.
        ("merge_seedable_scope", [v]) if matches!(&*v.node, N::Var {name,..} if Some(name)==domain.hash) =>
        {
            if domain.seed {
                *method = "merge_scalar_scope".into();
                return;
            }
            *e.node = N::Lit { value: Literal::Nil };
            e.ty = Some(Ty::Nil);
            return;
        }
        ("[]", [_])
            if recv.as_ref().is_some_and(|r| {
                matches!(&*r.node,
            N::Send {method, recv:Some(obj), ..} if method.as_str() == "schema_decimal_scales"
                && matches!(&*obj.node, N::Ivar {name} if name.as_str()=="model"))
            }) =>
        {
            *e.node = N::Lit { value: Literal::Nil };
            e.ty = Some(Ty::Nil);
            return;
        }
        ("integer_query_limit", [v]) if matches!(*v.node, N::Var { .. }) => {
            *e.node = N::Lit { value: Literal::Int { value: 0 } };
            e.ty = Some(Ty::Int);
            return;
        }
        // This read-only host uses escaped literals rather than bind markers.
        ("bind_literal", [_]) => {
            *method = "scalar_text".into();
            return;
        }
        _ => {
            let overrides = if domain.subquery { SUBQUERIES } else { METHODS };
            if let Some((_, name)) = overrides.iter().find(|(old, _)| *old == method.as_str()) {
                *method = (*name).into();
            }
            return;
        }
    };
    *e.node = N::Lit { value: Literal::Bool { value: answer } };
    e.ty = Some(Ty::Bool);
}

// The return value of each iteration is ignored, including a trailing
// nil synthesized by folding an absent branch.
fn discard_each_result(e: &mut Expr) {
    if let N::Send { method, block: Some(b), .. } = &mut *e.node
        && method.as_str() == "each"
        && let N::Lambda { body, .. } = &mut *b.node
    {
        // A folded conditional can leave its selected sequence nested
        // inside the block's sequence. Only descend in discarded position.
        let mut tail = body;
        while let N::Seq { exprs } = &mut *tail.node {
            if exprs.last().is_some_and(|x| matches!(*x.node, N::Lit { value: Literal::Nil })) {
                exprs.pop();
            }
            let Some(last) = exprs.last_mut() else { break };
            tail = last;
        }
    }
    e.node.for_each_child_mut(&mut discard_each_result);
}

// Folding a domain that excludes ranges may leave an empty local list
// and its sole consumer, a discarded each. Keep it if the list escapes.
fn remove_empty_iterations(e: &mut Expr) {
    use crate::expr::LValue;
    let N::Seq { exprs } = &mut *e.node else { return };
    let mut discard = Vec::new();
    for (i, s) in exprs.iter().enumerate() {
        let N::Assign { target: LValue::Var { name, .. }, value } = &*s.node else { continue };
        if !matches!(&*value.node,N::Array{elements,..} if elements.is_empty()) {
            continue;
        }
        let mut uses = 0;
        for stmt in exprs.iter() {
            super::visit(stmt, &mut |v| {
                if matches!(&*v.node,N::Var{name:n,..} if n==name) {
                    uses += 1;
                }
            });
        }
        if uses == 1
            && let Some(j) = exprs.iter().enumerate().skip(i + 1).find_map(|(j, stmt)| {
                matches!(&*stmt.node,N::Send {recv:Some(r),method,block:Some(_),args,..}
                if method.as_str()=="each" && args.is_empty() && j+1<exprs.len()
                && matches!(&*r.node,N::Var{name:n,..} if n==name))
                .then_some(j)
            })
            && !exprs[i + 1..j]
                .iter()
                .any(|stmt| super::super::params_permit::assigns_local(stmt, name))
        {
            discard.extend([i, j]);
        }
    }
    discard.sort_unstable();
    for i in discard.into_iter().rev() {
        exprs.remove(i);
    }
}
