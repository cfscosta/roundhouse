//! Link statically validated methods to the generated Elixir modules.
use super::{EmittedFile, value_class};
use crate::{
    App, Ty,
    dialect::LibraryClass,
    expr::{Expr, ExprNode as N},
    lower::{
        relation_api::join_path,
        relation_calls::{self, RelationCalls},
        typing::{lit_int, lit_str},
    },
    span::Span,
};
use std::fmt::Write;
const RELATION: &str = "ActiveRecord::Relation";
const HOST: &str = "Roundhouse::RelationHost";

fn call(module: &str, name: &str, args: Vec<Expr>) -> Expr {
    // These are already resolved Elixir modules. Do not resolve the final
    // segment again against application models (e.g. a model named Relation).
    let path = vec![module.replace("::", ".").into()];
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

pub(super) fn emit(app: &App, calls: &RelationCalls) -> Result<EmittedFile, String> {
    let class = calls.library()?;
    let mut content = include_str!("../../../runtime/elixir/v2/relation_host.ex").to_string();
    let mut libs = relation_calls::parameter_library()?;
    libs.extend(relation_calls::association_path_library()?);
    for c in libs {
        content += &value_class::compile(&c, &format!("Roundhouse.{}", c.name.0))?;
    }
    content += "defmodule Roundhouse.RelationModels do\n  @moduledoc false\n";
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
            "  def path({}, {:?}), do: {parts:?}",
            owner.0,
            key.as_str()
        )
        .unwrap();
    }
    content += "  def path(_, _), do: raise(\"unknown join path\")\n";
    for (owner, key) in &calls.preloads {
        let edges = join_path(app, owner, key.as_str()).ok_or("lost preload path")?;
        let parts = edges
            .iter()
            .map(|edge| format!("{{{}, :{}}}", edge.target.name.0, edge.target_key))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            content,
            "  def edges({0}, {1:?}), do: {{&{0}._preload_{1}/2, [{parts}]}}",
            owner.0,
            key.as_str()
        )
        .unwrap();
    }
    content += "  def edges(_, _), do: raise(\"unknown preload path\")\n";
    for (owner, key) in &calls.creates {
        let edges = join_path(app, owner, key.as_str()).ok_or("lost create path")?;
        let edge = edges.first().ok_or("empty create path")?;
        let inverse = relation_calls::inverse(edge).ok_or("missing inverse")?;
        let target = &edge.target.name.0;
        writeln!(
            content,
            r#"  def related(%{}{{}} = row, {:?}) do
    rows = ActiveRecord.Relation.where(ActiveRecord.Relation.new({target}), %{{{:?} => row.id}})
    Map.put(rows, :build, fn attrs ->
      true = row.persisted
      {target}._preload_{inverse}({target}.new(attrs), row)
    end)
  end"#,
            owner.0,
            key.as_str(),
            edge.target_key.as_str()
        )
        .unwrap();
    }
    content += "end\n";
    content += &value_class::compile(&class, "ActiveRecord.Relation")?;
    Ok(EmittedFile {
        path: "lib/active_record_relation.ex".into(),
        content,
    })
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

fn rewrite(e: &mut Expr, calls: &RelationCalls) {
    e.node.for_each_child_mut(&mut |v| rewrite(v, calls));
    let N::Send {
        recv: Some(r),
        method,
        args,
        block,
        ..
    } = &*e.node
    else {
        return;
    };
    let name = method.as_str();
    let const_name = match &*r.node {
        N::Const { path } => path.last().map(|k| k.as_str()),
        _ => None,
    };
    let mut out = if name == "to_a" && matches!(r.ty, Some(Ty::Array { .. })) && args.is_empty() {
        r.clone()
    } else if let Some(Ty::Class { id, .. }) = &r.ty
        && calls.filters.contains(id)
        && matches!(&*r.node, N::Send { .. })
        && block.is_none()
    {
        // Calling through receiver.__struct__ would evaluate a fluent
        // receiver twice. The service module is known at this point.
        let mut params = vec![r.clone()];
        params.extend(args.iter().cloned());
        call(id.0.as_str(), &super::library::elixir_fn_name(name), params)
    } else if const_name == Some("QueryParameter") {
        call(
            if name == "present?" {
                "Roundhouse::QueryParameter"
            } else {
                "Roundhouse::QueryInput"
            },
            name,
            args.clone(),
        )
    } else if name == "to_s" && calls.inputs.contains(&e.span) {
        call("Roundhouse::QueryInput", "text", vec![r.clone()])
    } else if const_name == Some("TransactionOutcome") {
        crate::lower::typing::lit_sym(name.into())
    } else if name == "transaction" && block.is_some() {
        let mut tx = call(HOST, "transaction", vec![]);
        if let N::Send { block: target, .. } = &mut *tx.node {
            *target = block.clone();
        }
        tx
    } else if let Some((_, path)) = calls
        .creates
        .iter()
        .find(|(owner, key)| ty(r) == owner.0.as_str() && name == format!("{key}_relation"))
    {
        call(
            "Roundhouse::RelationModels",
            "related",
            vec![r.clone(), lit_str(path.to_string())],
        )
    } else if let Some((owner, _)) = calls
        .preloads
        .iter()
        .find(|(id, key)| ty(r) == id.0.as_str() && name == key.as_str())
    {
        call(owner.0.as_str(), name, vec![r.clone()])
    } else if ty(r) == RELATION
        || (const_name.is_some()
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
            && (ty(e) == RELATION || name == "find_by"))
    {
        let base = if const_name.is_some() {
            call(RELATION, "new", vec![r.clone()])
        } else {
            r.clone()
        };
        let mut params = vec![base.clone()];
        params.extend(args.iter().cloned());
        match name {
            "_shared_relation" => base,
            "first" | "to_a" => call(
                "Kernel",
                "elem",
                vec![call(RELATION, name, params), lit_int(1)],
            ),
            "where_sql" | "where_values" => call(RELATION, "where", params),
            "having_sql" | "having_values" => call(RELATION, "having", params),
            "pluck" | "pluck2" | "pluck3" => call(
                RELATION,
                "pluck",
                vec![base, list(args.clone()), list(projection(e))],
            ),
            "or" => call(RELATION, "either", params),
            _ => call(RELATION, name, params),
        }
    } else {
        return;
    };
    out.ty = e.ty.clone();
    *e = out;
}

fn linked(e: &Expr) -> bool {
    let mut yes = ty(e) == RELATION;
    if !yes {
        e.node.for_each_child(&mut |x| yes = yes || linked(x));
    }
    yes
}
// A Ruby filter method mutates its receiver and returns self. The Elixir
// version returns a fresh struct. Rebind the outermost call to the original
// local, including a chain inside a conditional.
fn rebind_steps(e: &mut Expr, steps: &[(String, String)]) {
    let mut root = &*e;
    while let N::Send {
        recv: Some(r),
        method,
        ..
    } = &*root.node
    {
        if !steps
            .iter()
            .any(|(class, name)| class == ty(r) && name == method.as_str())
        {
            break;
        }
        root = r;
    }
    if !std::ptr::eq(root, &*e)
        && let N::Var { id, name } = &*root.node
    {
        let target = crate::expr::LValue::Var {
            id: *id,
            name: name.clone(),
        };
        *e = Expr::new(
            e.span,
            N::Assign {
                target,
                value: e.clone(),
            },
        );
        return;
    }
    // Only standalone steps update a local for a later statement. A reader
    // such as filters.keep_enabled.ids consumes its receiver directly.
    // Wrapping that receiver in an assignment loses its service type.
    if !matches!(&*e.node, N::Send { .. }) {
        e.node.for_each_child_mut(&mut |v| rebind_steps(v, steps));
    }
}

pub(super) fn bind_classes(
    classes: &mut [LibraryClass],
    calls: &RelationCalls,
    models: &[crate::ident::ClassId],
) {
    let mut steps = Vec::new();
    for class in classes.iter() {
        let owner = class.name.0.as_str();
        for m in class.methods() {
            if calls.fluent.contains(&m.name_span) && ty(&m.body) == owner {
                steps.push((owner.to_owned(), m.name.to_string()));
            }
        }
    }
    for class in classes {
        let filter = calls.filters.contains(&class.name)
            || steps
                .iter()
                .any(|(owner, _)| owner == class.name.0.as_str());
        if !filter && !models.contains(&class.name) {
            continue;
        }
        for m in class.methods_mut() {
            if filter || linked(&m.body) || calls.instances.contains(&m.name_span) {
                if !steps.is_empty() {
                    rebind_steps(&mut m.body, &steps)
                }
                rewrite(&mut m.body, calls)
            }
        }
    }
}
