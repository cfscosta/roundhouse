//! A literal array gives a newly built Set its element type. Do not
//! carry this evidence through a local or field that an alias could mutate.
use super::{BodyTyper, Expr, ExprNode, Ty};

impl BodyTyper<'_> {
    pub(super) fn fresh_set_type(&self, expr: &Expr) -> Option<Ty> {
        let Ty::Class { id, args: params } = expr.ty.as_ref()? else {
            return None;
        };
        if id.0.as_str() != "Set"
            || !params.is_empty()
            || self.classes.get(id).is_some_and(|class| {
                !class.source_instance_methods.is_empty() || !class.source_class_methods.is_empty()
            })
        {
            return None;
        }
        let ExprNode::Send {
            recv: Some(recv),
            method,
            args,
            block: None,
            ..
        } = &*expr.node
        else {
            return None;
        };
        let source = match (method.as_str(), args.as_slice()) {
            ("new", [input])
                if matches!(&*recv.node, ExprNode::Const { path }
                if path.len() == 1 && path[0].as_str() == "Set") =>
            {
                input
            }
            ("to_set", []) if !self.chain_defines(&crate::ClassId("Array".into()), method) => recv,
            _ => return None,
        };
        if !matches!(&*source.node, ExprNode::Array { .. }) {
            return None;
        }
        let Ty::Array { elem } = source.ty.as_ref()? else {
            return None;
        };
        if !matches!(**elem, Ty::Int | Ty::Str | Ty::Sym | Ty::Bool) {
            return None;
        }
        Some(Ty::Class {
            id: id.clone(),
            args: vec![(**elem).clone()].into(),
        })
    }

    pub(super) fn fresh_set_result(
        &self,
        recv: &Expr,
        name: &str,
        args: &[Expr],
        result: &Ty,
    ) -> Option<Ty> {
        let element = |expr: &Expr| {
            if !matches!(&*expr.node, ExprNode::Send { block: None, .. }) {
                return None;
            }
            let fresh = self.fresh_set_type(expr);
            let Ty::Class { id, args } = fresh.as_ref().or(expr.ty.as_ref())? else {
                return None;
            };
            let [item] = args.as_slice() else { return None };
            (id.0.as_str() == "Set").then(|| item.clone())
        };
        match (name, args, result) {
            ("to_a", [], Ty::Array { elem }) if matches!(**elem, Ty::Untyped) => Some(Ty::Array {
                elem: element(recv)?.into(),
            }),
            ("+" | "|" | "union", [right], Ty::Class { id, args })
                if id.0.as_str() == "Set" && args.is_empty() =>
            {
                let item = element(recv)?;
                (element(right)? == item).then(|| Ty::Class {
                    id: id.clone(),
                    args: vec![item].into(),
                })
            }
            _ => None,
        }
    }
}
