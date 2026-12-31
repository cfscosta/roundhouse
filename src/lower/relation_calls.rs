//! Bind the closed read contract after model lowering. The regular model
//! lowerer treats relation results as arrays. Here the builders stay lazy
//! and only the terminal has the inferred record or array result.
use crate::{
    App, Ty,
    det::HashSet,
    diagnostic::{Diagnostic, DiagnosticKind},
    dialect::LibraryClass,
    expr::{ArrayStyle, Expr, ExprNode as N, Literal},
    ident::{ClassId, Symbol},
    schema::ColumnType,
    span::Span,
};

pub(crate) fn bind(
    app: &App,
    classes: &mut [LibraryClass],
    diagnostics: &[Diagnostic],
) -> Result<Vec<ClassId>, String> {
    let mut bound = HashSet::default();
    let mut models = Vec::new();
    for class in classes {
        let Some(model) = app.models.iter().find(|m| m.name == class.name) else { continue };
        let mut used = false;
        for method in class.methods_mut() {
            if method.name_span.is_synthetic() {
                continue;
            }
            let N::Send { recv: Some(rows), method: terminal, args, block: None, .. } =
                &mut *method.body.node
            else {
                continue;
            };
            if !matches!(terminal.as_str(), "first" | "to_a")
                || !args.is_empty()
                || !matches!(&*rows.node, N::Send { method, .. } if method.as_str() == "where")
            {
                continue;
            }
            bind_where(rows, &model.name, &mut bound)?;
            used = true;
        }
        if !used {
            continue;
        }
        let name = model.name.0.as_str();
        let plain = model
            .parent
            .as_ref()
            .is_some_and(|p| matches!(p.0.as_str(), "ApplicationRecord" | "ActiveRecord::Base"));
        let keyed = app.schema.tables.get(&model.table.0).is_some_and(|t| {
            !t.known_keyless
                && t.primary_key_columns.len() <= 1
                && t.columns.iter().any(|c| {
                    c.primary_key
                        && c.name.as_str() == "id"
                        && matches!(c.col_type, ColumnType::Integer | ColumnType::BigInt)
                })
                && !t.columns.iter().any(|c| c.name.as_str() == "type")
        });
        let parent = app.models.iter().find(|m| Some(&m.name) == model.parent.as_ref());
        let is_abstract = super::model_to_library::markers::is_abstract_class;
        if !plain
            || is_abstract(model)
            || parent.is_some_and(|p| {
                !is_abstract(p)
                    || p.parent.as_ref().is_none_or(|base| base.0.as_str() != "ActiveRecord::Base")
                    || super::default_scope::declarations(p).next().is_some()
                    || p.methods().any(|m| m.name.as_str() == "where")
            })
            || !keyed
            || name.contains("::")
            || !model.sti_subclass_names.is_empty()
            || model.primary_key.as_ref().is_some_and(|k| k.as_str() != "id")
            || super::default_scope::declarations(model).next().is_some()
            || class.methods().any(|m| m.name.as_str() == "where")
        {
            return Err(format!("Relation requires a plain unscoped model with an id key: {name}"));
        }
        models.push(model.name.clone());
    }
    // A linked provider only covers the exact builder sites we rewrote.
    // Unknown receivers and chains elsewhere must still fail strict emission.
    for d in diagnostics {
        if let DiagnosticKind::LowerResidue { pass, construct, .. } = &d.kind
            && pass.as_str() == "relation_residue"
            && construct.as_str() == "dynamic_relation"
            && !bound.contains(&d.span)
        {
            return Err(format!("unsupported Relation call at {:?}: {}", d.span, d.message));
        }
    }
    if models.is_empty() {
        return Err("expected a direct Model.where(...).first or .to_a read in a model method".into());
    }
    Ok(models)
}

fn bind_where(e: &mut Expr, owner: &ClassId, bound: &mut HashSet<Span>) -> Result<(), String> {
    let N::Send { recv: Some(recv), method, args, block: None, .. } = &mut *e.node else {
        return Err("expected a model where call without a block".into());
    };
    if method.as_str() != "where" {
        return Err(format!("unsupported Relation builder {}", method.as_str()));
    }
    match &*recv.node {
        N::Const { path } if *path == owner.const_path() => {}
        N::Send { .. } => bind_where(recv, owner, bound)?,
        _ => return Err(format!("expected a direct where call on {}", owner.0.as_str())),
    }
    let Some((condition, binds)) = args.split_first() else {
        return Err("where requires a literal condition".into());
    };
    let N::Lit { value: Literal::Str { value } } = &*condition.node else {
        return Err("where requires a literal condition".into());
    };
    if value.matches('?').count() != binds.len() || binds.iter().any(|arg| arg.ty != Some(Ty::Int)) {
        return Err("where requires one integer bind per placeholder".into());
    }
    // The library takes its Ruby rest parameter as one typed array.
    let elements = args.split_off(1);
    args.push(super::typing::with_ty(
        Expr::new(e.span, N::Array { elements, style: ArrayStyle::Brackets }),
        Ty::Array { elem: Ty::Int.into() },
    ));
    let row = Ty::Class { id: owner.clone(), args: vec![].into() };
    e.ty = Some(Ty::Class { id: ClassId(Symbol::from("ActiveRecord::Relation")), args: vec![row].into() });
    bound.insert(e.span);
    Ok(())
}
