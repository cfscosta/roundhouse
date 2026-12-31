//! Link the shared, typed Ruby Relation into synchronous Node projects.
use super::{
    EmittedFile,
    js_ast::{JsClassMember, JsDecl, TsType},
};
use crate::{
    App, Ty,
    dialect::LibraryClass,
    expr::{Expr, ExprNode as N},
    lower::{relation_calls::RelationCalls, shared_relation},
};
use std::cell::Cell;

thread_local! { static IN_LIBRARY: Cell<bool> = const { Cell::new(false) }; }
pub(super) fn emitting_library() -> bool {
    IN_LIBRARY.get()
}

pub(super) fn bind(app: &App, classes: &mut [LibraryClass], calls: &mut RelationCalls) -> bool {
    let owners = calls.bind(app, classes);
    for class in classes.iter_mut().filter(|c| owners.contains(&c.name)) {
        for m in class.methods_mut() {
            let N::Send {
                recv: Some(rows),
                parenthesized,
                ..
            } = &mut *m.body.node
            else {
                continue;
            };
            if !calls.is_bound(rows.span) {
                continue;
            }
            *parenthesized = true;
            // Construct the relation at this call site. The model's existing
            // static where remains available for regular optimized paths.
            let mut cursor = rows;
            while let N::Send {
                recv: Some(recv), ..
            } = &mut *cursor.node
            {
                if matches!(*recv.node, N::Const { .. }) {
                    *recv = call(recv, "$RhRelation", "new");
                    break;
                }
                cursor = recv;
            }
        }
    }
    !owners.is_empty()
}

/// A bound first reads a nullable instance of the relation's row argument.
pub(super) fn first_result(body: &Expr) -> Option<String> {
    let N::Send {
        recv: Some(recv),
        method,
        ..
    } = &*body.node
    else {
        return None;
    };
    let Some(Ty::Class { id, args }) = &recv.ty else {
        return None;
    };
    if method.as_str() != "first" || id.0.as_str() != "ActiveRecord::Relation" {
        return None;
    }
    let [row] = args.as_slice() else { return None };
    Some(format!("{} | null", super::ts_ty(row)))
}

fn call(arg: &Expr, owner: &str, method: &str) -> Expr {
    Expr::new(
        arg.span,
        N::Send {
            recv: Some(Expr::new(
                arg.span,
                N::Const {
                    path: vec![owner.into()],
                },
            )),
            method: method.into(),
            args: vec![arg.clone()],
            block: None,
            parenthesized: true,
        },
    )
}

// The descriptor exposes methods (the ordinary TS emitter also supports
// property readers). Copy Ruby objects shallowly and immutable booleans by value.
fn host_calls(e: &mut Expr) {
    e.node.for_each_child_mut(&mut host_calls);
    if let N::Send {
        recv: Some(r),
        method,
        parenthesized,
        ..
    } = &mut *e.node
    {
        match method.as_str() {
            "_table_sql" | "_columns_sql" => *parenthesized = true,
            "clone" if matches!(*r.node, N::SelfRef) => *e = call(r, "RelationHost", "clone"),
            "clone" if r.ty == Some(Ty::Bool) => *e = r.clone(),
            _ => {}
        }
    }
}

pub(super) fn emit_library() -> Result<EmittedFile, String> {
    let mut relation = shared_relation::prepare()?;
    for m in relation.methods_mut() {
        host_calls(&mut m.body);
    }
    let previous = IN_LIBRARY.replace(true);
    let (decl, diagnostics) =
        crate::emit::diagnostics::scope(|| super::js_library_class(&relation));
    IN_LIBRARY.set(previous);
    if !diagnostics.is_empty() {
        return Err(format!("{diagnostics:?}"));
    }
    let mut decl = decl?;
    let JsDecl::Class { name, members, .. } = &mut decl else {
        unreachable!()
    };
    name.push_str("<M>");
    // The usual field inference reads assignment RHS types. The load stores
    // M[] but unload_records also stores nil, as the read contract declares.
    for member in members {
        if let JsClassMember::Field { name, ty, .. } = member {
            if name == "records" {
                *ty = Some(TsType("M[] | null".into()));
            }
        }
    }
    let code = super::printer::render_decl(&decl);
    let host = include_str!("../../../runtime/typescript/relation_host.ts");
    Ok(EmittedFile {
        path: "src/relation.ts".into(),
        content: format!("{host}\n{code}\nexport {{ Relation as $RhRelation }};\n"),
    })
}
