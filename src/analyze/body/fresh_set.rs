//! Refine Sets only at a direct return or conversion to an array. An
//! element type alone cannot prove freshness after a Set has been stored.
use super::{BodyTyper, ClassInfo, Ctx, Expr, ExprNode, Ty};
use crate::dialect::{MethodDef, MethodReceiver};

fn literal_source(expr: &Expr) -> Option<&Expr> {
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
            if path.last().is_some_and(|s| s.as_str() == "Set")
                && (path.len() == 1 || (path.len() == 2 && path[0].as_str().is_empty()))) =>
        {
            input
        }
        ("to_set", []) => recv,
        _ => return None,
    };
    matches!(&*source.node, ExprNode::Array { .. }).then_some(source)
}

// A union is fresh only if both operands are fresh. Element compatibility
// is checked by fresh_set_type once the expressions are typed.
fn constructs_set(expr: &Expr) -> bool {
    if let ExprNode::Send {
        recv: Some(left),
        method,
        args,
        block: None,
        ..
    } = &*expr.node
        && matches!(method.as_str(), "+" | "|" | "union")
        && let [right] = args.as_slice()
    {
        return constructs_set(left) && constructs_set(right);
    }
    literal_source(expr).is_some()
}

impl ClassInfo {
    pub(crate) fn record_set_factory(&mut self, method: &MethodDef) {
        let key = (method.receiver, method.name.clone());
        // The registry visits models and library reopenings in groups,
        // not load order. Never choose between competing definitions.
        let seen = match method.receiver {
            MethodReceiver::Class => self.source_class_methods.contains(&method.name),
            MethodReceiver::Instance => self.source_instance_methods.contains(&method.name),
        };
        if !seen && constructs_set(&method.body) {
            self.fresh_set_factories.insert(key);
        } else {
            self.fresh_set_factories.remove(&key);
        }
    }
}

impl BodyTyper<'_> {
    // A caller can mutate a stored Set through any alias. Erase the
    // inferred type on the value too, since ivar harvesting reads it.
    pub(super) fn stored_value_type(&self, value: &mut Expr, ctx: &Ctx) -> Ty {
        let mut ty = self.analyze_expr(value, ctx);
        if let Ty::Class { id, args } = &mut ty
            && id.0.as_str() == "Set"
            && !args.is_empty()
        {
            *args = vec![].into();
            value.ty = Some(ty.clone());
        }
        ty
    }

    pub(super) fn fresh_set_type(&self, expr: &Expr, ctx: &Ctx) -> Option<Ty> {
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
        let item = match (method.as_str(), args.as_slice()) {
            ("+" | "|" | "union", [right]) => {
                let left = self.fresh_set_element(recv, ctx)?;
                (self.fresh_set_element(right, ctx)? == left).then_some(left)?
            }
            _ => {
                let source = literal_source(expr)?;
                if method.as_str() == "to_set"
                    && self.chain_defines(&crate::ClassId("Array".into()), method)
                {
                    return None;
                }
                let Ty::Array { elem } = source.ty.as_ref()? else {
                    return None;
                };
                if !matches!(**elem, Ty::Int | Ty::Str | Ty::Sym | Ty::Bool) {
                    return None;
                }
                (**elem).clone()
            }
        };
        Some(Ty::Class {
            id: id.clone(),
            args: vec![item].into(),
        })
    }

    pub(super) fn fresh_set_element(&self, expr: &Expr, ctx: &Ctx) -> Option<Ty> {
        let fresh = self.fresh_set_type(expr, ctx);
        if fresh.is_none() {
            // A sibling call is safe only when its body constructs a new
            // Set each time. In particular, a memoized reader can alias.
            let ExprNode::Send {
                recv,
                method,
                block: None,
                ..
            } = &*expr.node
            else {
                return None;
            };
            if recv
                .as_ref()
                .is_some_and(|r| !matches!(&*r.node, ExprNode::SelfRef))
            {
                return None;
            }
            let Ty::Class { id, .. } = ctx.self_ty.as_ref()? else {
                return None;
            };
            let side = if ctx.class_side {
                MethodReceiver::Class
            } else {
                MethodReceiver::Instance
            };
            if !self
                .classes
                .get(id)?
                .fresh_set_factories
                .contains(&(side, method.clone()))
                || self.strict_descendants(id).iter().any(|child| {
                    self.classes.get(child).is_some_and(|info| match side {
                        MethodReceiver::Class => {
                            info.source_class_methods.contains(method)
                                || info.class_methods.contains_key(method)
                        }
                        MethodReceiver::Instance => {
                            info.source_instance_methods.contains(method)
                                || info.instance_methods.contains_key(method)
                        }
                    })
                })
            {
                return None;
            }
        }
        let Ty::Class { id, args } = fresh.as_ref().or(expr.ty.as_ref())? else {
            return None;
        };
        let [item] = args.as_slice() else { return None };
        (id.0.as_str() == "Set").then(|| item.clone())
    }
}
