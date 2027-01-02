//! Closed, blockless first_or_create through a persisted direct owner.
//! The model host builds and saves a value record, so thread the result
//! of the save back into the Ruby local before returning it.
use super::*;

pub(super) fn prepare(m: &mut MethodDef) -> Result<(), String> {
    let err = "unexpected first_or_create definition";
    let [param] = m.params.as_slice() else {
        return Err(err.into());
    };
    let attributes = param.name.clone();
    let mut empty = param.default.clone().ok_or(err)?;
    if !matches!(&*empty.node,N::Hash{entries,..} if entries.is_empty()) {
        return Err(err.into());
    }
    empty.ty = Some(Ty::Hash {
        key: Ty::Str.into(),
        value: Ty::Untyped.into(),
    });
    let Some(Ty::Fn(f)) = &mut m.signature else {
        return Err(err.into());
    };
    let record_ty = (*f.ret).clone();
    f.params.clear();
    f.block = None;
    m.params.clear();
    m.block_param = None;
    let N::Seq { exprs } = &mut *m.body.node else {
        return Err(err.into());
    };
    let [_, _, guard, creation, _, save, result] = exprs.as_mut_slice() else {
        return Err(err.into());
    };
    if !matches!(own_call(guard, "refuse_unsaved_owner"), Some([])) {
        return Err(err.into());
    }
    // The host checks persistence before building, after the lookup.
    *guard = crate::lower::typing::nil_lit();
    let N::Assign {
        target: LValue::Var { name, id },
        value,
    } = &mut *creation.node
    else {
        return Err(err.into());
    };
    if !matches!(own_call(value, "new_in_scope"), Some([arg]) if local(arg, &attributes))
        || !matches!(own_call(save, "save_in_list"), Some([arg, bang])
            if local(arg, name) && matches!(&*bang.node, N::Lit{value:Literal::Bool{value:false}}))
        || !local(result, name)
    {
        return Err(err.into());
    }
    let N::Send { args, .. } = &mut *value.node else {
        return Err(err.into());
    };
    args[0] = empty;
    value.ty = Some(record_ty.clone());
    let N::Send {
        method, args, recv, ..
    } = &mut *save.node
    else {
        return Err(err.into());
    };
    *method = "persist".into();
    *recv = Some(Expr::new(
        save.span,
        N::Ivar {
            name: "model".into(),
        },
    ));
    args.truncate(1);
    args[0].ty = Some(record_ty.clone());
    save.ty = Some(record_ty.clone());
    *save = Expr::new(
        save.span,
        N::Assign {
            target: LValue::Var {
                name: name.clone(),
                id: *id,
            },
            value: save.clone(),
        },
    );
    result.ty = Some(record_ty);
    Ok(())
}

pub(super) fn seed(relation: &mut LibraryClass) -> Result<(), String> {
    let new = relation
        .methods_mut()
        .find(|m| m.name.as_str() == "new_in_scope")
        .ok_or("missing new_in_scope")?;
    let Some(Ty::Fn(f)) = &new.signature else {
        return Err("missing new_in_scope signature".into());
    };
    fn build(e: &mut Expr, record: &Ty) {
        if matches!(&*e.node,N::Var{name,..}|N::Assign{target:LValue::Var{name,..},..} if name.as_str()=="made")
        {
            e.ty = Some(record.clone());
        }
        if let N::Send {
            recv: Some(r),
            method,
            ..
        } = &mut *e.node
            && method.as_str() == "new"
            && matches!(&*r.node,N::Ivar{name} if name.as_str()=="model")
        {
            *method = "build".into();
            e.ty = Some(record.clone());
        }
        e.node.for_each_child_mut(&mut |c| build(c, record))
    }
    build(&mut new.body, &f.ret);
    Ok(())
}

// Hosts with value records return the updated owners. Preserve the Ruby
// non-empty guard and install the returned rows before caching.
pub(super) fn preload(m: &mut MethodDef) -> Result<(), String> {
    let err = "unexpected load_records preload hook";
    let Some(Ty::Fn(f)) = &m.signature else {
        return Err(err.into());
    };
    let N::Seq { exprs } = &*m.body.node else {
        return Err(err.into());
    };
    let N::Var { name, .. } = &*exprs.last().ok_or(err)?.node else {
        return Err(err.into());
    };
    let rows = name.clone();
    fn lower(e: &mut Expr, rows: &crate::Symbol, ty: &Ty, count: &mut usize) {
        if local(e, rows) {
            e.ty = Some(ty.clone());
        } else if local_call(e, rows, "length") {
            e.ty = Some(Ty::Int);
        }
        if let N::Send {
            recv: Some(base),
            method,
            args,
            block: None,
            ..
        } = &mut *e.node
            && method.as_str() == "preload_associations"
            && matches!(&*base.node,N::Ivar{name} if name.as_str()=="model")
            && let [records, names, relation] = args.as_mut_slice()
            && matches!(&*relation.node, N::SelfRef)
            && matches!(&*names.node, N::Send{recv:Some(list),method,args,block:None,..}
                if method.as_str()=="dup" && args.is_empty()
                && matches!(&*list.node,N::Ivar{name} if name.as_str()=="includes"))
            && let N::Var { name, id } = &*records.node
            && name == rows
        {
            let target = LValue::Var {
                name: name.clone(),
                id: *id,
            };
            records.ty = Some(ty.clone());
            args.pop();
            e.ty = Some(ty.clone());
            *e = Expr::new(
                e.span,
                N::Assign {
                    target,
                    value: e.clone(),
                },
            );
            *count += 1;
            return;
        }
        e.node
            .for_each_child_mut(&mut |c| lower(c, rows, ty, count));
    }
    let mut count = 0;
    lower(&mut m.body, &rows, &f.ret, &mut count);
    if count != 1 {
        return Err(err.into());
    }
    Ok(())
}
