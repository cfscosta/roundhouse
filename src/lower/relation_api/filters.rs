//! Candidate discovery for a filter that owns a single relation. Resolve
//! every body together. A provider must still accept all argument values,
//! terminal reads and uses of the receiver before emitting this class.
use super::{RelationApi, relation_ty};
use crate::{
    App, ClassId, ParamKind, Symbol,
    det::HashSet,
    dialect::{LibraryClass, MethodReceiver, MethodVisibility},
    expr::{Expr, ExprNode as N, LValue},
};

pub struct RelationFilter {
    pub class: LibraryClass,
    pub model: ClassId,
    pub field: Symbol,
}

fn write(e: &Expr) -> Option<(&Symbol, &Expr)> {
    let N::Assign {
        target: LValue::Ivar { name },
        value,
    } = &*e.node
    else {
        return None;
    };
    Some((name, value))
}

fn rooted_at(mut e: &Expr, field: &Symbol) -> bool {
    while let N::Send {
        recv: Some(base),
        block: None,
        ..
    } = &*e.node
    {
        e = base;
    }
    matches!(&*e.node, N::Ivar { name } if name == field)
}

impl RelationApi {
    pub fn lower_filter_class(&self, app: &App, source: &LibraryClass) -> Option<RelationFilter> {
        if source.is_module
            || source.origin.is_some()
            || source.parent.is_some()
            || source.ran.statements().len() != source.methods().count()
            || !source.conditional_definitions.is_empty()
            || source.name.0.as_str().contains("::")
            || app.rbs_signatures.contains_key(&source.name)
            || app
                .library_classes
                .iter()
                .filter(|c| c.name == source.name)
                .count()
                != 1
        {
            return None;
        }
        let init = source
            .methods()
            .find(|m| m.name.as_str() == "initialize" && m.params.is_empty())?;
        let (field, root) = write(&init.body)?;
        let N::Send {
            recv: Some(base),
            method,
            args,
            block: None,
            ..
        } = &*root.node
        else {
            return None;
        };
        let N::Const { path } = &*base.node else {
            return None;
        };
        if method.as_str() != "all" || !args.is_empty() || path.len() != 1 {
            return None;
        }
        let model = &app.models.iter().find(|m| m.name.0 == path[0])?.name;
        let relation = relation_ty(model);
        let mut names = HashSet::default();
        let mut class = source.clone();
        for m in class.methods_mut() {
            if !names.insert(m.name.clone())
                || m.receiver != MethodReceiver::Instance
                || (m.visibility != MethodVisibility::Public && m.name != init.name)
                || m.unsupported_formals.is_some()
                || m.block_param.is_some()
                || m.has_anonymous_block
                || m.params.iter().any(|p| p.ty_kind() != ParamKind::Required)
            {
                return None;
            }
            *m = self.lower_method(app, &source.name, m).ok()?;
            if m.name == init.name {
                if write(&m.body)?.1.ty.as_ref() != Some(&relation) {
                    return None;
                }
            } else if let N::Seq { exprs } = &*m.body.node {
                let [update, tail] = exprs.as_slice() else {
                    return None;
                };
                let (slot, rows) = write(update)?;
                if slot != field
                    || !matches!(&*tail.node, N::SelfRef)
                    || !rooted_at(rows, field)
                    || rows.ty.as_ref() != Some(&relation)
                {
                    return None;
                }
            } else if !rooted_at(&m.body, field) {
                return None;
            }
        }
        Some(RelationFilter {
            class,
            model: model.clone(),
            field: field.clone(),
        })
    }
}
