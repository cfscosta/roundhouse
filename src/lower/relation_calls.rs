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

fn dynamic_read(d: &Diagnostic) -> bool {
    matches!(&d.kind, DiagnosticKind::LowerResidue { pass, construct, .. }
        if pass.as_str() == "relation_residue" && construct.as_str() == "dynamic_relation")
}

/// Keep normal SQL lowering and diagnostics for every site the runtime
/// cannot handle. Never generalize a successful binding to a whole model.
pub(crate) struct RelationCalls {
    candidates: HashSet<Span>,
    bound: HashSet<Span>,
}

impl RelationCalls {
    pub(crate) fn new(diagnostics: &[Diagnostic]) -> Self {
        // A concern can copy one call into multiple owners. The residue
        // ledger records a span per copy but no owner. Only bind sites
        // where we can identify the exact diagnostic to retire.
        let mut candidates = HashSet::default();
        let mut shared = HashSet::default();
        for d in diagnostics.iter().filter(|d| dynamic_read(d)) {
            if !candidates.insert(d.span) {
                shared.insert(d.span);
            }
        }
        candidates.retain(|span| !shared.contains(span));
        Self { candidates, bound: HashSet::default() }
    }

    pub(crate) fn is_bound(&self, span: Span) -> bool {
        self.bound.contains(&span)
    }

    pub(crate) fn retain_unbound(&self, diagnostics: &mut Vec<Diagnostic>) {
        diagnostics.retain(|d| !dynamic_read(d) || !self.bound.contains(&d.span));
    }

    pub(crate) fn bind(&mut self, app: &App, classes: &mut [LibraryClass]) -> Vec<ClassId> {
        let mut models = Vec::new();
        for class in classes {
            let Some(model) = app.models.iter().find(|m| m.name == class.name) else { continue };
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
                continue;
            }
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
                if matches!(terminal.as_str(), "first" | "to_a")
                    && args.is_empty()
                    && !rows.span.is_synthetic()
                    && self.candidates.contains(&rows.span)
                    && bind_where(rows, &model.name)
                {
                    self.bound.insert(rows.span);
                    used = true;
                }
            }
            if used {
                models.push(model.name.clone());
            }
        }
        models
    }
}

// Check each link before descending. Only rewrite on the way back out,
// after the entire chain has matched, so a failed match leaves it intact.
fn bind_where(e: &mut Expr, owner: &ClassId) -> bool {
    let N::Send { recv: Some(recv), method, args, block: None, .. } = &mut *e.node else {
        return false;
    };
    let Some((condition, binds)) = args.split_first() else { return false };
    let N::Lit { value: Literal::Str { value } } = &*condition.node else { return false };
    if method.as_str() != "where"
        || value.matches('?').count() != binds.len()
        || binds.iter().any(|arg| arg.ty != Some(Ty::Int))
    {
        return false;
    }
    if !matches!(&*recv.node, N::Const { path } if *path == owner.const_path()) && !bind_where(recv, owner) {
        return false;
    }
    // The library takes its Ruby rest parameter as one typed array.
    let elements = args.split_off(1);
    args.push(super::typing::with_ty(
        Expr::new(e.span, N::Array { elements, style: ArrayStyle::Brackets }),
        Ty::Array { elem: Ty::Int.into() },
    ));
    let row = Ty::Class { id: owner.clone(), args: vec![].into() };
    e.ty = Some(Ty::Class { id: ClassId(Symbol::from("ActiveRecord::Relation")), args: vec![row].into() });
    true
}
