//! Bind validated calls to the regular TypeScript class emitter.
use super::{
    EmittedFile,
    js_ast::{JsClassMember, JsDecl, TsType},
};
use crate::{
    App, Ty,
    dialect::LibraryClass,
    expr::{Expr, ExprNode as N, LValue},
    lower::{
        relation_api::join_path,
        relation_calls::{self, RelationCalls},
        typing::lit_str,
    },
    span::Span,
};
use std::{cell::Cell, fmt::Write};

thread_local! {
    static IN_LIBRARY: Cell<bool> = const { Cell::new(false) };
    static LINKED: Cell<bool> = const { Cell::new(false) };
}
pub(super) fn linked_project() -> bool {
    LINKED.get()
}

// Emitting two projects on the same thread must not leak the binding.
pub(super) struct Scope(&'static std::thread::LocalKey<Cell<bool>>, bool);
impl Scope {
    pub(super) fn project() -> Self {
        Self(&LINKED, LINKED.replace(true))
    }
    fn library() -> Self {
        Self(&IN_LIBRARY, IN_LIBRARY.replace(true))
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        self.0.set(self.1);
    }
}
pub(super) fn emitting_library() -> bool {
    IN_LIBRARY.get()
}
const RELATION: &str = "ActiveRecord::Relation";
const HOST: &str = "$RhRelationHost";

fn call(module: &str, name: &str, args: Vec<Expr>) -> Expr {
    Expr::new(
        Span::synthetic(),
        N::Send {
            recv: Some(Expr::new(
                Span::synthetic(),
                N::Const {
                    path: vec![module.into()],
                },
            )),
            method: name.into(),
            args,
            block: None,
            parenthesized: true,
        },
    )
}

fn list(elements: Vec<Expr>) -> Expr {
    Expr::new(
        Span::synthetic(),
        N::Array {
            elements,
            style: Default::default(),
        },
    )
}
fn ty(e: &Expr) -> &str {
    match &e.ty {
        Some(Ty::Class { id, .. }) => id.0.as_str(),
        _ => "",
    }
}

fn projection(e: &Expr) -> Vec<Expr> {
    let Some(Ty::Array { elem }) = &e.ty else {
        return vec![];
    };
    let fields = match elem.as_ref() {
        Ty::Tuple { elems } => elems.as_slice(),
        x => std::slice::from_ref(x),
    };
    fields
        .iter()
        .map(|t| {
            lit_str(
                match t.peel_nilable() {
                    Ty::Int => "integer",
                    Ty::Bool => "boolean",
                    Ty::Float => "float",
                    Ty::Str => "text",
                    _ => "unsupported",
                }
                .into(),
            )
        })
        .collect()
}

fn linked(e: &Expr) -> bool {
    let mut yes = ty(e) == RELATION;
    if !yes {
        e.node.for_each_child(&mut |x| yes = yes || linked(x));
    }
    yes
}
/// A bound first reads a nullable instance of the relation's row argument.
pub(super) fn first_result(body: &Expr) -> Option<String> {
    if !linked_project() {
        return None;
    }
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

fn rewrite(e: &mut Expr, calls: &RelationCalls) {
    e.node.for_each_child_mut(&mut |v| rewrite(v, calls));
    let result_class = ty(e).to_owned();
    let N::Send {
        recv: Some(r),
        method,
        args,
        block,
        parenthesized,
    } = &mut *e.node
    else {
        return;
    };
    let method_name = method.clone();
    let name = method_name.as_str();
    let constant = match &*r.node {
        N::Const { path } => path.last().map(|k| k.as_str()),
        _ => None,
    };
    let mut out = if name == "to_a" && matches!(r.ty, Some(Ty::Array { .. })) && args.is_empty() {
        r.clone()
    } else if constant == Some("QueryParameter") {
        call(HOST, name, args.clone())
    } else if name == "to_s" && calls.inputs.contains(&e.span) {
        call(HOST, "text", vec![r.clone()])
    } else if constant == Some("TransactionOutcome") {
        lit_str(name.into())
    } else if name == "transaction" && block.is_some() {
        call(HOST, "transaction", vec![block.clone().unwrap()])
    } else if let Some((_, path)) = calls
        .creates
        .iter()
        .find(|(id, key)| ty(r) == id.0.as_str() && name == format!("{key}_relation"))
    {
        call(HOST, "related", vec![r.clone(), lit_str(path.to_string())])
    } else if calls
        .preloads
        .iter()
        .any(|(id, key)| ty(r) == id.0.as_str() && name == key.as_str())
    {
        call(HOST, "loaded", vec![r.clone(), lit_str(name.into())])
    } else {
        if constant.is_some()
            && (matches!(&e.ty,Some(Ty::Class{id,..}) if id.0.as_str()==RELATION)
                || name == "find_by")
            && matches!(
                name,
                "_shared_relation"
                    | "where"
                    | "where_values"
                    | "where_sql"
                    | "where_not"
                    | "where_subquery"
                    | "where_not_subquery"
                    | "where_from"
                    | "order_key"
                    | "order_column"
                    | "reorder_column"
                    | "group_column"
                    | "where_associated"
                    | "where_missing"
                    | "includes"
                    | "preload"
                    | "joins"
                    | "left_joins"
                    | "left_outer_joins"
                    | "none"
                    | "find_by"
            )
        {
            let mut rows = call("$RhRelation", "new", vec![r.clone()]);
            rows.ty = e.ty.clone();
            *r = rows;
        }
        if name == "_shared_relation" {
            r.clone()
        } else if ty(r) == RELATION && matches!(name, "pluck" | "pluck2" | "pluck3") {
            let types = list(projection(e));
            let N::Send { args, method, .. } = &mut *e.node else {
                unreachable!()
            };
            *args = vec![list(std::mem::take(args)), types];
            *method = "pluck".into();
            return;
        } else {
            if ty(r) == RELATION {
                match name {
                    "where_sql" | "where_values" => *method = "where".into(),
                    "having_sql" | "having_values" => *method = "having".into(),
                    "joins" | "includes" | "preload" | "left_joins" | "left_outer_joins" if !matches!(args.as_slice(), [one] if matches!(*one.node,N::Array{..})) => {
                        *args = vec![list(std::mem::take(args))]
                    }
                    _ => {}
                }
            }
            if matches!(*r.node, N::Const { .. })
                || ty(r) == RELATION
                || result_class == RELATION
                || (!result_class.is_empty() && result_class == ty(r))
            {
                *parenthesized = true;
            }
            return;
        }
    };
    out.ty = e.ty.clone();
    *e = out;
}

fn private_fields(e: &mut Expr) {
    e.node.for_each_child_mut(&mut private_fields);
    match &mut *e.node {
        N::Ivar { name }
        | N::Assign {
            target: LValue::Ivar { name },
            ..
        } => slot(name),
        _ => {}
    }
}

pub(super) fn link(classes: &mut [LibraryClass], calls: &RelationCalls, original: usize) {
    for (i, c) in classes.iter_mut().enumerate() {
        let service = i >= original;
        for m in c.methods_mut() {
            if service
                || linked(&m.body)
                || calls.instances.contains(&m.name_span)
                || calls.fluent.contains(&m.name_span)
            {
                if service {
                    private_fields(&mut m.body);
                }
                rewrite(&mut m.body, calls);
            }
        }
    }
}

// Ivars and methods have distinct namespaces in Ruby. Keep slots private
// to the generated implementation, particularly limit, offset and joins.
fn slot(name: &mut crate::ident::Symbol) {
    *name = format!("_{}", name).into()
}
fn host_calls(e: &mut Expr) {
    e.node.for_each_child_mut(&mut host_calls);
    match &mut *e.node {
        N::Ivar { name }
        | N::Assign {
            target: LValue::Ivar { name },
            ..
        }
        | N::OpAssign {
            target: LValue::Ivar { name },
            ..
        } => slot(name),
        N::Send {
            recv,
            method,
            args,
            parenthesized,
            ..
        } => {
            let name = method.as_str();
            let this = Expr::new(Span::synthetic(), N::SelfRef);
            let r = recv.as_ref().unwrap_or(&this);
            *parenthesized = true;
            let mut params = vec![r.clone()];
            params.extend(args.iter().cloned());
            let replace = match name {
                "empty?" if !matches!(r.ty, Some(Ty::Array { .. } | Ty::Str)) => {
                    call("RelationHost", "empty", params)
                }
                "clone" if r.ty == Some(Ty::Bool) => r.clone(),
                "clone"
                | "inspect"
                | "preload_associations"
                | "_join_tail"
                | "_written_sql"
                | "persist"
                | "decode_plucked" => call("RelationHost", name, params),
                "build" if args.len() == 1 => {
                    call("RelationHost", "build", vec![this, args[0].clone()])
                }
                "_lock_column" => lit_str("".into()),
                "_lock_bump_sql" => call("RelationHost", "unsupportedLock", vec![]),
                "primary_key" => lit_str("id".into()),
                "adapter" => Expr::new(
                    Span::synthetic(),
                    N::Const {
                        path: vec!["RelationHost".into()],
                    },
                ),
                "raise" if args.len() == 2 => {
                    args.remove(0);
                    return;
                }
                _ => return,
            };
            let old = e.ty.clone();
            *e = replace;
            e.ty = old;
        }
        _ => {}
    }
}

fn compile(mut class: LibraryClass, generic: bool) -> Result<String, String> {
    // Helper classes supply methods only. Ignore unrelated constants
    // such as ActiveSupport's time zone table.
    if !generic {
        class.ran.retain_constants(|_| false);
    }
    for m in class.methods_mut() {
        host_calls(&mut m.body)
    }
    let _scope = Scope::library();
    let (decl, diagnostics) = crate::emit::diagnostics::scope(|| super::js_library_class(&class));
    if !diagnostics.is_empty() {
        return Err(format!("{diagnostics:?}"));
    }
    let mut decl = decl?;
    let JsDecl::Class { name, members, .. } = &mut decl else {
        unreachable!()
    };
    if generic {
        name.push_str("<M>");
        for member in members {
            match member {
                JsClassMember::Field { name, ty, .. } if name == "_records" => {
                    *ty = Some(TsType("M[] | null".into()))
                }
                JsClassMember::Field { name, ty, .. } if name == "_limit" || name == "_offset" => {
                    *ty = Some(TsType("number | null".into()))
                }
                JsClassMember::Method { name, .. } if name == "where" => *name = "where_sql".into(),
                _ => {}
            }
        }
    }
    Ok(super::printer::render_decl(&decl))
}

pub(super) fn emit_library(app: &App, calls: &RelationCalls) -> Result<EmittedFile, String> {
    let class = calls.library()?;
    let mut content = include_str!("../../../runtime/typescript/relation_host.ts").to_owned();
    let mut libs = relation_calls::parameter_library()?;
    libs.extend(relation_calls::association_path_library()?);
    for c in libs {
        content += &compile(c, false)?;
        content.push('\n')
    }
    let mut targets = std::collections::BTreeSet::new();
    content += "\nfunction path(table:string, name:string):string[][] {\n";
    for (owner, key) in &calls.joins {
        let edges = join_path(app, owner, key.as_str()).ok_or("lost join path")?;
        let parts = edges
            .iter()
            .map(|edge| {
                [
                    edge.owner.table.0.as_str(),
                    edge.owner_key.as_str(),
                    edge.target.table.0.as_str(),
                    edge.target_key.as_str(),
                ]
            })
            .collect::<Vec<_>>();
        writeln!(
            content,
            "  if (table === {:?} && name === {:?}) return {parts:?};",
            parts[0][0],
            key.as_str()
        )
        .unwrap();
    }
    content += "  throw new Error('unknown join path');\n}\nfunction edges(table:string, name:string):[ModelDescriptor<any>,string][] {\n";
    for (owner, key) in &calls.preloads {
        let edges = join_path(app, owner, key.as_str()).ok_or("lost preload path")?;
        let mut parts = vec![];
        for edge in &edges {
            targets.insert(edge.target.name.0.as_str().to_string());
            parts.push(format!(
                "[{}, {:?}]",
                edge.target.name.0,
                edge.target_key.as_str()
            ))
        }
        writeln!(
            content,
            "  if (table === {:?} && name === {:?}) return [{}];",
            edges[0].owner.table.0.as_str(),
            key.as_str(),
            parts.join(", ")
        )
        .unwrap();
    }
    content +=
        "  throw new Error('unknown preload path');\n}\nfunction related(row:any, name:string) {\n";
    for (owner, key) in &calls.creates {
        let edges = join_path(app, owner, key.as_str()).ok_or("lost creation path")?;
        let edge = edges.first().ok_or("missing association")?;
        let target = edge.target.name.0.as_str();
        targets.insert(target.to_owned());
        let inverse = relation_calls::inverse(edge).ok_or("missing inverse")?;
        writeln!(
            content,
            r#"  if (row.constructor.table_name() === {:?} && name === {:?}) {{
    const rows = new Relation({target}).where({{ {:?}: row.id }});
    rows.build = attrs => {{
      if (!row.is_persisted()) throw new Error("unsaved parent");
      const child = new {target}(attrs);
      child.set_{inverse}(row);
      child._preload_{inverse}(row);
      return child;
    }};
    return rows;
  }}"#,
            edge.owner.table.0.as_str(),
            key.as_str(),
            edge.target_key.as_str()
        )
        .unwrap();
    }
    content += "  throw new Error('unknown creation path');\n}\n";
    for target in targets {
        writeln!(
            content,
            "import {{ {target} }} from \"../app/models/{}.js\";",
            crate::naming::snake_case(&target)
        )
        .unwrap();
    }
    let code = compile(class, true)?;
    content += code
        .trim_end()
        .strip_suffix('}')
        .ok_or("missing class body")?;
    content += include_str!("../../../runtime/typescript/relation_api.ts.inc");
    if calls.writes {
        content += "  in_batches(size: number) { return { delete_all: () => this.write_in_batches(size, {}, true), update_all: attrs => this.write_in_batches(size, attrs, false) }; }\n";
    }
    content += "}\nexport { Relation as $RhRelation };\n";
    Ok(EmittedFile {
        path: "src/relation.ts".into(),
        content,
    })
}
