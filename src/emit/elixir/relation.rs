//! Connect the typed read contract to Elixir's functional class convention.
//! The model module itself serves as the descriptor. Like other mutating
//! methods, reads return {updated_struct, value} to the caller.
use super::{EmittedFile, expr, library};
use crate::{
    Ty,
    dialect::LibraryClass,
    expr::{Expr, ExprNode as N, Literal},
    lower::{functionalize, shared_relation, typing::lit_int},
    span::Span,
};

const RELATION: &str = "ActiveRecord::Relation";
const HOST: &str = "Roundhouse::RelationHost";

fn call(module: &str, name: &str, args: Vec<Expr>) -> Expr {
    let path = module.split("::").map(Into::into).collect();
    Expr::new(
        Span::synthetic(),
        N::Send {
            recv: Some(Expr::new(Span::synthetic(), N::Const { path })),
            method: name.into(),
            args,
            block: None,
            parenthesized: true,
        },
    )
}

// Only the closed read contract reaches this walk. Its copies are of
// immutable values and its adapter receives integer binds and identifiers.
fn imports(e: &mut Expr) {
    e.node.for_each_child_mut(&mut imports);
    let N::Send {
        recv,
        method,
        args,
        block: None,
        ..
    } = &mut *e.node
    else {
        return;
    };
    let name = method.as_str();
    match (name, recv.take()) {
        ("clone" | "dup", Some(r)) if args.is_empty() => *e = r,
        ("_table_sql" | "_columns_sql" | "_hydrate_all", Some(r)) => {
            args.insert(0, r);
            *e = call(HOST, name, std::mem::take(args));
        }
        ("quote_column_name" | "escape_value", Some(_)) => {
            *e = call(HOST, name, std::mem::take(args));
        }
        ("split", Some(r)) if matches!(args.as_slice(), [_, n] if matches!(*n.node, N::Lit { value: Literal::Int { value: -1 } })) =>
        {
            // String.split/2, like Ruby split(..., -1), keeps trailing empty parts.
            *e = call("String", "split", vec![r, args[0].clone()]);
        }
        // Pass the new value once, avoiding a second evaluation of spawn.
        ("where_args!", Some(r)) => {
            args.insert(0, r);
            *e = call(RELATION, name, std::mem::take(args));
        }
        (_, r) => *recv = r,
    }
}

pub(super) fn emit() -> Result<EmittedFile, String> {
    let mut relation = shared_relation::prepare()?;
    for m in relation.methods_mut() {
        imports(&mut m.body);
    }
    expr::register_field_types(RELATION, &[("optimizer_hints".into(), Ty::Str)]);
    let class = functionalize::functionalize_value_class(relation);
    let (source, diagnostics) = crate::emit::diagnostics::scope(|| {
        library::emit_with_imports(&class, "  import Kernel, except: [spawn: 1]\n")
    });
    if !diagnostics.is_empty() {
        return Err(format!("{diagnostics:?}"));
    }
    let host = include_str!("../../../runtime/elixir/v2/relation_host.ex");
    Ok(EmittedFile {
        path: "lib/active_record_relation.ex".into(),
        content: format!("{host}\n{}", source?),
    })
}

// The shared binder has already checked each complete chain and marked
// its builders as Relation[M]. Thread the receiver as argument zero.
fn builder(e: &Expr) -> Expr {
    let N::Send {
        recv: Some(r),
        method,
        args,
        ..
    } = &*e.node
    else {
        return call(RELATION, "new", vec![e.clone()]);
    };
    let mut params = vec![builder(r)];
    params.extend_from_slice(args);
    call(RELATION, method.as_str(), params)
}

pub(super) fn bind_model(class: &mut LibraryClass, calls: &crate::lower::relation_calls::RelationCalls) {
    for m in class.methods_mut() {
        let N::Send {
            recv: Some(rows),
            method,
            args,
            block: None,
            ..
        } = &*m.body.node
        else {
            continue;
        };
        if matches!(method.as_str(), "first" | "to_a") && args.is_empty() && calls.is_bound(rows.span) {
            // A direct terminal consumes this temporary. No caller retains
            // the updated cache, so return just the value.
            let read = call(RELATION, method.as_str(), vec![builder(rows)]);
            m.body = call("Kernel", "elem", vec![read, lit_int(1)]);
        }
    }
}
