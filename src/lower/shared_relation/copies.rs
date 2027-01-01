//! A closed read has no preloads. Check that the copy-on-write path
//! preserves the empty list before removing that one argument and store.
use super::{Expr, LValue, LibraryClass, N, Ty, visit};
use crate::expr::Literal;

fn positional(param: &crate::dialect::Param) -> bool {
    !param.rest && !param.keyword && !param.forwarding && param.default.is_none()
}

fn copies_empty_list(copy: &crate::dialect::MethodDef) -> bool {
    let [input] = copy.params.as_slice() else {
        return false;
    };
    let N::Seq { exprs } = &*copy.body.node else {
        return false;
    };
    let [start, each, result] = exprs.as_slice() else {
        return false;
    };
    let N::Assign { target: LValue::Var { name: out, .. }, value } = &*start.node else {
        return false;
    };
    if !positional(input) || copy.block_param.is_some() {
        return false;
    }
    // The block cannot run on an empty input.
    matches!(&*value.node, N::Array { elements, .. } if elements.is_empty())
        && matches!(&*each.node, N::Send { recv: Some(xs), method, args, block: Some(block), .. }
            if method.as_str() == "each" && args.is_empty() && matches!(&*block.node, N::Lambda { .. })
            && matches!(&*xs.node, N::Var { name, .. } if *name == input.name))
        && matches!(&*result.node, N::Var { name, .. } if name == out)
}

pub(super) fn specialize(relation: &mut LibraryClass) -> Result<(), String> {
    let err = "Relation: cannot prove the @includes list stays empty";
    let copy = relation.methods().find(|m| m.name.as_str() == "copy_symbol_list").ok_or(err)?;
    if !copies_empty_list(copy) {
        return Err(err.into());
    }
    let take = relation.methods_mut().find(|m| m.name.as_str() == "take_query_lists").ok_or(err)?;
    let N::Seq { exprs } = &mut *take.body.node else {
        return Err(err.into());
    };
    let arity = take.params.len();
    if take.block_param.is_some() || !take.params.iter().all(positional) {
        return Err(err.into());
    }
    let (index, pos) = exprs
        .iter()
        .enumerate()
        .find_map(|(i, e)| {
            let N::Assign { target: LValue::Ivar { name }, value } = &*e.node else {
                return None;
            };
            let N::Send { recv, method, args, block: None, .. } = &*value.node else {
                return None;
            };
            let [arg] = args.as_slice() else { return None };
            let N::Var { name: local, .. } = &*arg.node else {
                return None;
            };
            if name.as_str() != "includes"
                || method.as_str() != "copy_symbol_list"
                || recv.as_ref().is_some_and(|r| !matches!(&*r.node, N::SelfRef))
            {
                return None;
            }
            take.params.iter().position(|p| p.name == *local).map(|pos| (i, pos))
        })
        .ok_or(err)?;
    if index + 1 == exprs.len() {
        return Err(err.into());
    }
    exprs.remove(index);
    let param = take.params.remove(pos);
    let Some(Ty::Fn(f)) = &mut take.signature else {
        return Err(err.into());
    };
    if f.params.len() != arity {
        return Err(err.into());
    }
    f.params.remove(pos);
    let mut used = false;
    visit(&take.body, &mut |e| used |= matches!(&*e.node,N::Var {name,..} if *name == param.name));
    if used || super::super::params_permit::assigns_local(&take.body, &param.name) {
        return Err(err.into());
    }

    fn remove_arg(e: &mut Expr, pos: usize, arity: usize, calls: &mut usize) {
        if let N::Send { recv, method, args, block: None, .. } = &mut *e.node
            && method.as_str() == "take_query_lists"
            && args.len() == arity
            && !args.iter().any(|a| {
                matches!(
                    &*a.node,
                    N::Splat { .. } | N::KeywordSplat { .. } | N::ForwardArgs | N::Hash { kwargs: true, .. }
                )
            })
            && recv.as_ref().is_none_or(|r| matches!(&*r.node, N::SelfRef))
            && args
                .get(pos)
                .is_some_and(|arg| matches!(&*arg.node, N::Ivar {name} if name.as_str()=="includes"))
        {
            args.remove(pos);
            *calls += 1;
        }
        e.node.for_each_child_mut(&mut |c| remove_arg(c, pos, arity, calls));
    }
    let (mut calls, mut removed) = (0, 0);
    for method in relation.methods_mut() {
        visit(&method.body, &mut |e| {
            if let N::Send { method, .. } = &*e.node
                && matches!(method.as_str(), "take_query_lists" | "copy_symbol_list")
            {
                calls += 1;
            }
        });
        remove_arg(&mut method.body, pos, arity, &mut removed);
    }
    if removed == 0 || removed != calls {
        return Err(err.into());
    }
    relation.retain_methods(|m| m.name.as_str() != "copy_symbol_list");
    Ok(())
}

// The library typer conservatively adds nil to ivar reads. A field set by
// _start_lists can use its declared type once it is initialized, provided
// every subsequent store preserves the same kind of value.
pub(super) fn refine_fields(relation: &mut LibraryClass) -> Result<(), String> {
    let err = "Relation: invalid list initialization";
    let start = relation.methods().find(|m| m.name.as_str() == "_start_lists").ok_or(err)?;
    let N::Seq { exprs } = &*start.body.node else { return Err(err.into()) };
    // Only the simple list initializers in the closed library establish
    // this fact. Keep the final nil return and the array fields unchanged.
    let mut fields = crate::det::HashMap::default();
    for (i, e) in exprs.iter().enumerate() {
        if i + 1 == exprs.len() && matches!(&*e.node, N::Lit { value: Literal::Nil }) {
            break;
        }
        let N::Assign { target: LValue::Ivar { name }, value } = &*e.node else { return Err(err.into()) };
        match &*value.node {
            N::Lit { value: Literal::Bool { .. } } => {
                fields.insert(name.clone(), false);
            }
            N::Hash { .. } => {
                fields.insert(name.clone(), true);
            }
            N::Array { .. } => {}
            _ => return Err(err.into()),
        }
    }
    for method in relation.methods() {
        if matches!(method.name.as_str(), "initialize" | "_start_lists")
            && crate::lower::model_to_library::contains_return(&method.body)
        {
            return Err(err.into());
        }
        let mut invalid = false;
        visit(&method.body, &mut |e| {
            let mut check = |target: &LValue, value: Option<&Expr>| {
                let LValue::Ivar { name } = target else { return };
                let Some(hash) = fields.get(name) else { return };
                invalid |= !matches!(
                    (hash, value.and_then(|v| v.ty.as_ref())),
                    (true, Some(Ty::Hash { .. })) | (false, Some(Ty::Bool))
                );
            };
            match &*e.node {
                N::Assign { target, value } => check(target, Some(value)),
                N::MultiAssign { targets, .. } => targets.iter().for_each(|t| check(t, None)),
                N::OpAssign { target, .. } => check(target, None),
                _ => {}
            }
        });
        if invalid {
            return Err(format!("{err} in {}", method.name));
        }
    }
    fn refine(e: &mut Expr, fields: &crate::det::HashMap<crate::Symbol, bool>) {
        e.node.for_each_child_mut(&mut |c| refine(c, fields));
        match &*e.node {
            N::Ivar { name } if fields.contains_key(name) => {
                e.ty = e.ty.as_ref().map(|t| t.peel_nilable().clone());
            }
            N::BoolOp { left, right, .. } if left.ty == Some(Ty::Bool) && right.ty == Some(Ty::Bool) => {
                e.ty = Some(Ty::Bool);
            }
            _ => {}
        }
    }
    for m in relation.methods_mut() {
        if m.name.as_str() == "_start_lists" {
            continue;
        }
        if m.name.as_str() == "initialize" {
            let N::Seq { exprs } = &mut *m.body.node else { return Err(err.into()) };
            let at = exprs
                .iter()
                .position(|e| {
                    matches!(&*e.node, N::Send {method,recv:Some(r),..}
                if method.as_str()=="_start_lists" && matches!(&*r.node,N::SelfRef))
                })
                .ok_or(err)?;
            for e in &mut exprs[at + 1..] {
                refine(e, &fields);
            }
        } else {
            refine(&mut m.body, &fields);
        }
    }
    Ok(())
}
