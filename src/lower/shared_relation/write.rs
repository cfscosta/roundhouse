//! Specialize the original Relation write methods for schema-checked scalar updates.
use super::{Expr, LValue, Literal, MethodDef, N, Ty};
use crate::{Symbol, det::HashSet, lower::params_permit::assigns_local};

pub(super) const METHODS: &str = "
    write_in_batches key_list_condition
    delete_all update_all scoped_write_where append_window key_row_sql key_names_sql windowed_key_sql
";

pub(super) fn prepare_update(m: &mut MethodDef) -> Result<(), String> {
    // A symbol lookup can fold to false only if converting its argument
    // cannot fail. Prove the local is a string before narrowing the hash.
    string_facts(&mut m.body, &mut HashSet::default());
    scalar_update(m)?;
    super::specialize_read(m, super::input)?;
    write_locals(&mut m.body);
    Ok(())
}

// Restrict this instance to a required string-keyed hash of scalar values.
// In particular an Arel node must never reach the literal-value branch.
fn scalar_update(m: &mut MethodDef) -> Result<(), String> {
    let Some(Ty::Fn(sig)) = &m.signature else {
        return Err("missing update signature".into());
    };
    let [param] = m.params.as_slice() else {
        return Err("expected one updates parameter".into());
    };
    let Some(Ty::Hash { key, value }) = sig.params.first().map(|p| &*p.ty) else {
        return Err("expected an update hash".into());
    };
    if **key != Ty::Str
        || !matches!(&**value, Ty::Union {variants} if variants.iter().all(|t| matches!(t,Ty::Int|Ty::Str|Ty::Bool|Ty::Nil)))
        || param.default.is_some()
        || param.rest
        || param.keyword
        || param.forwarding
        || assigns_local(&m.body, &param.name)
    {
        return Err("unsupported update argument".into());
    }
    fn narrow(unsafe_symbol: &mut bool, e: &mut Expr, local: &Symbol, map: bool) {
        if matches!(&*e.node, N::Lambda { .. }) {
            return;
        }
        if let N::Send {
            recv: Some(r),
            method,
            args,
            block,
            ..
        } = &mut *e.node
            && matches!(&*r.node,N::Var{name,..} if name==local)
        {
            if let Some(b) = block {
                if map
                    && method.as_str() == "each"
                    && args.is_empty()
                    && let N::Lambda { params, body, .. } = &mut *b.node
                    && let [_, item] = params.as_slice()
                    && !assigns_local(body, item)
                {
                    narrow(unsafe_symbol, body, item, false);
                }
                return;
            }
            if let [argument] = args.as_slice() {
                let fact = match (map, method.as_str(), &*argument.node) {
                    // The write map is string keyed. The original source
                    // also tests the string key separately.
                    (
                        true,
                        "key?",
                        N::Send {
                            recv: Some(r),
                            method,
                            args,
                            block: None,
                            ..
                        },
                    ) if method.as_str() == "to_sym"
                        && args.is_empty()
                        && matches!(*r.node, N::Var { .. }) =>
                    {
                        if r.ty != Some(Ty::Str) {
                            *unsafe_symbol = true;
                            return;
                        }
                        Some(false)
                    }
                    (true, "is_a?", N::Const { path }) if matches!(path.as_slice(),[n] if n.as_str()=="Array") => {
                        Some(false)
                    }
                    (true, "is_a?", N::Const { path }) if matches!(path.as_slice(),[n] if n.as_str()=="Hash") => {
                        Some(true)
                    }
                    (
                        true,
                        "respond_to?",
                        N::Lit {
                            value: Literal::Sym { value },
                        },
                    ) if value.as_str() == "empty?" => Some(true),
                    (false, "is_a?", N::Const { path })
                        if matches!(path.as_slice(),[a,b] if a.as_str()=="Arel" && b.as_str()=="Attribute")
                            || matches!(path.as_slice(),[a,b,c] if a.as_str()=="Arel" && b.as_str()=="Nodes" && matches!(c.as_str(),"SqlLiteral"|"Node")) =>
                    {
                        Some(false)
                    }
                    _ => None,
                };
                if let Some(value) = fact {
                    *e.node = N::Lit {
                        value: Literal::Bool { value },
                    };
                    e.ty = Some(Ty::Bool);
                    return;
                }
            }
        }
        e.node
            .for_each_child_mut(&mut |c| narrow(unsafe_symbol, c, local, map));
    }
    let mut unsafe_symbol = false;
    narrow(&mut unsafe_symbol, &mut m.body, &param.name, true);
    if unsafe_symbol {
        return Err("unproven symbol lookup in write map".into());
    }
    Ok(())
}

// Folded branches still assign Ruby locals in the surrounding scope.
fn write_locals(body: &mut Expr) {
    if let N::Seq { exprs } = &mut *body.node {
        for mut stmt in std::mem::take(exprs) {
            if let N::Assign {
                target: LValue::Var { .. },
                value,
            } = &mut *stmt.node
                && let N::Seq { exprs: prefix } = &mut *value.node
                && let Some(tail) = prefix.pop()
            {
                exprs.append(prefix);
                *value = tail;
            }
            exprs.push(stmt);
        }
    }
    string_facts(body, &mut HashSet::default());
}

// Only propagate straight-line results from the known host. A branch or
// block may not run. Its assignments invalidate, never establish, outer facts.
pub(super) fn string_facts(e: &mut Expr, names: &mut HashSet<Symbol>) {
    match &mut *e.node {
        N::Seq { exprs } => {
            for stmt in exprs {
                string_facts(stmt, names);
            }
        }
        N::Var { name, .. } if names.contains(name) => e.ty = Some(Ty::Str),
        N::Assign {
            target: LValue::Var { name, .. },
            value,
        } => {
            string_facts(value, names);
            if value.ty == Some(Ty::Str) {
                names.insert(name.clone());
                e.ty = Some(Ty::Str);
            } else {
                names.remove(name);
            }
        }
        _ => {
            names.retain(|name| !assigns_local(e, name));
            let mut local = names.clone();
            if matches!(*e.node, N::Lambda { .. } | N::Let { .. }) {
                local.clear();
            }
            e.node
                .for_each_child_mut(&mut |c| string_facts(c, &mut local.clone()));
            if let N::Send {
                recv: Some(r),
                method,
                block: None,
                ..
            } = &*e.node
            {
                let model = matches!(&*r.node,N::Ivar{name} if name.as_str()=="model");
                let adapter = matches!(&*r.node,N::Send{recv:Some(base),method,args,block:None,..}
                    if method.as_str()=="adapter" && args.is_empty() && matches!(&*base.node,N::Const{path}
                        if matches!(path.as_slice(),[n] if n.as_str()=="ActiveRecord")));
                if (model
                    && matches!(
                        method.as_str(),
                        "_written_sql" | "_lock_column" | "_lock_bump_sql" | "table_name"
                    ))
                    || (adapter && matches!(method.as_str(), "quote_column_name" | "escape_value"))
                {
                    e.ty = Some(Ty::Str);
                }
            }
        }
    }
}
