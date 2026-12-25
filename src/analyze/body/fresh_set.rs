//! Refine Sets only at a direct return or conversion to an array. An
//! element type alone cannot prove freshness after a Set has been stored.
use super::{BodyTyper, ClassId, ClassInfo, Ctx, Expr, ExprNode, HashMap, Symbol, Ty};
use crate::dialect::{MethodDef, MethodReceiver};
use crate::ty::ParamKind;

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

fn mapped_set_operation(value: &Expr) -> Option<&Symbol> {
    let (array, operation) = independent_map(value)?;
    matches!(&*array.node, ExprNode::Send { recv: Some(set), method, args, block: None, .. }
        if method.as_str() == "to_a" && args.is_empty() && constructs_set(set))
        .then_some(operation)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MembershipParameter {
    Position(usize),
    Keyword(Symbol),
}

// A whole-body membership check on two distinct required parameters
// neither stores the list nor hands it to any other caller.
fn membership_parameter(def: &MethodDef) -> Option<MembershipParameter> {
    let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*def.body.node else {
        return None;
    };
    let [list] = args.as_slice() else { return None };
    let (ExprNode::Var { name: value, .. }, ExprNode::Var { name: items, .. }) = (&*recv.node, &*list.node) else {
        return None;
    };
    if method.as_str() != "presence_in" || value == items || def.params.len() != 2
        || def.signature.is_some() || def.unsupported_formals.is_some()
        || !def.params.iter().any(|p| &p.name == value && p.ty_kind() == ParamKind::Required)
    {
        return None;
    }
    let index = def.params.iter().position(|p| &p.name == items)?;
    match def.params[index].ty_kind() {
        ParamKind::Required => Some(MembershipParameter::Position(index)),
        ParamKind::Keyword { required: true } => Some(MembershipParameter::Keyword(items.clone())),
        _ => None,
    }
}

impl ClassInfo {
    pub(crate) fn record_set_method(&mut self, method: &MethodDef) {
        let key = (method.receiver, method.name.clone());
        // The registry visits models and library reopenings in groups,
        // not load order. Never choose between competing definitions.
        let seen = match method.receiver {
            MethodReceiver::Class => self.source_class_methods.contains(&method.name),
            MethodReceiver::Instance => self.source_instance_methods.contains(&method.name),
        };
        if !seen && let Some(slot) = membership_parameter(method) {
            self.membership_parameters.insert(key.clone(), slot);
        } else {
            self.membership_parameters.remove(&key);
        }
        if !seen && (constructs_set(&method.body) || mapped_set_operation(&method.body).is_some()) {
            self.fresh_set_factories.insert(key, None);
        } else {
            self.fresh_set_factories.remove(&key);
        }
    }
}

impl super::super::Analyzer {
    // Only the direct map at this call site supplies evidence. Other
    // arguments still widen and join through normal parameter inference.
    pub(in crate::analyze) fn reads_mapped_argument(
        &self, call: &Expr, owner: Option<&ClassId>, class_side: bool,
        slot: MembershipParameter, argument: &Expr,
    ) -> bool {
        let Some(id) = owner else { return false };
        let ExprNode::Send { recv, method, args, block: None, .. } = &*call.node else { return false };
        if args.len() != 2 || recv.as_ref().is_some_and(|r| !matches!(&*r.node, ExprNode::SelfRef)) {
            return false;
        }
        let side = if class_side { MethodReceiver::Class } else { MethodReceiver::Instance };
        let Some(info) = self.classes.get(id) else { return false };
        if info.is_module || info.membership_parameters.get(&(side, method.clone())) != Some(&slot)
            || self.declared_signatures.contains(&(id.clone(), method.clone()))
        {
            return false;
        }
        let Some(operation) = mapped_set_operation(argument) else { return false };
        let typer = BodyTyper::new(&self.classes);
        typer.reads_membership()
            && !typer.chain_defines(&ClassId("Array".into()), operation)
            && !typer.overridden_below(id, side, method)
    }

    // Keep fresh results separate from the ordinary (escapable) return.
    pub(in crate::analyze) fn harvest_set_factory(&mut self, id: &ClassId, method: &MethodDef) {
        let Some(info) = self.classes.get(id) else { return };
        if info.fresh_set_factories.is_empty() {
            return;
        }
        let key = (method.receiver, method.name.clone());
        if !info.fresh_set_factories.contains_key(&key) {
            return;
        }
        if let Some((_, operation)) = independent_map(&method.body)
            && (method.signature.is_some()
                || self.declared_signatures.contains(&(id.clone(), method.name.clone()))
                || BodyTyper::new(&self.classes).chain_defines(&ClassId("Array".into()), operation))
        {
            return;
        }
        self.classes.entry(id.clone()).or_default().fresh_set_factories.insert(key, method.body.ty.clone());
    }
}

// Only these whole bodies receive a refinement in analyze_method_body.
// A method forwarding a declared Set keeps the declared arguments.
pub(in crate::analyze) fn refines_set(body: &Expr) -> bool {
    literal_source(body).is_some()
        || matches!(&*body.node, ExprNode::Send { recv: Some(recv), method, .. }
            if matches!(method.as_str(), "+" | "|" | "union")
                && matches!(&recv.ty, Some(Ty::Class { id, .. }) if id.0.as_str() == "Set"))
}

// The element proof describes the newly allocated array at the conversion.
// Once a binding or caller can alias it, use Set#to_a's registered result.
// A declared typed result and conversions on other receivers stay intact.
pub(in crate::analyze) fn stored_set_array(
    classes: &HashMap<ClassId, ClassInfo>,
    value: &Expr,
    ty: &Ty,
    include_returns: bool,
) -> Option<Ty> {
    let typed_array = |t: &Ty| matches!(t, Ty::Array { elem } if **elem != Ty::Untyped);
    match ty {
        Ty::Union { variants } if variants.iter().any(typed_array) => {
            // A canonical union has one array variant. Keep nil and the
            // other alternatives even when that array can escape.
            let open = set_array_source(classes, value, include_returns)?;
            Some(super::union_many(variants.iter().map(|t| {
                if typed_array(t) { open.clone() } else { t.clone() }
            }).collect()))
        }
        _ if typed_array(ty) => set_array_source(classes, value, include_returns),
        _ => None,
    }
}

fn set_array_source(
    classes: &HashMap<ClassId, ClassInfo>,
    value: &Expr,
    include_returns: bool,
) -> Option<Ty> {
    super::super::value_leaves(value, include_returns)
        .into_iter()
        .find_map(|leaf| set_array_leaf(classes, leaf))
}

fn has_array(ty: &Ty) -> bool {
    match ty {
        Ty::Array { .. } => true,
        Ty::Union { variants } => variants.iter().any(has_array),
        _ => false,
    }
}

// A literal or a universal result such as `n.to_s` keeps its type even
// if the yielded element is untyped. A read of `n` (or an alias) does not.
fn independent_scalar(body: &Expr) -> bool {
    match &*body.node {
        ExprNode::Lit { .. } => true,
        ExprNode::Send { recv: Some(recv), method, args, block: None, .. }
            if matches!(&*recv.node, ExprNode::Var { .. }) && args.is_empty() =>
        {
            matches!(super::send::universal_method(method), Some(Ty::Str | Ty::Int | Ty::Bool))
        }
        _ => false,
    }
}

// A read such as `first` can leak a nested array and let a caller
// change its element type. Only flat_map consumes one layer itself.
fn independent_map(value: &Expr) -> Option<(&Expr, &Symbol)> {
    let ExprNode::Send { recv: Some(recv), method, args, block: Some(block), .. } = &*value.node else {
        return None;
    };
    let ExprNode::Lambda { body, .. } = &*block.node else { return None };
    let splice = matches!(method.as_str(), "flat_map" | "collect_concat");
    if !args.is_empty() || !(splice || matches!(method.as_str(), "map" | "collect" | "filter_map")) {
        return None;
    }
    let scalar = independent_scalar(body) || (splice && matches!(&*body.node,
        ExprNode::Array { elements, .. } if elements.iter().all(independent_scalar)));
    scalar.then_some((recv, method))
}

fn set_array_leaf(classes: &HashMap<ClassId, ClassInfo>, value: &Expr) -> Option<Ty> {
    // A splat copies elements into the outer array. Widen that array
    // only when it escapes, so [*set.to_a].first stays precise.
    if let ExprNode::Array { elements, .. } = &*value.node {
        return elements.iter().find_map(|element| match &*element.node {
            ExprNode::Splat { value } => set_array_source(classes, value, false),
            _ => None,
        });
    }
    if let ExprNode::CaseMatch { arms, else_body, .. } = &*value.node {
        return arms.iter().map(|arm| &arm.body).chain(else_body)
            .find_map(|branch| set_array_source(classes, branch, false));
    }
    // An array is truthy. It can reach the result from either side
    // of `||`, but only from the right of `&&`.
    if let ExprNode::BoolOp { left, op, right, .. } = &*value.node {
        if matches!(op, crate::expr::BoolOpKind::Or) {
            let source = set_array_source(classes, left, false);
            if source.is_some() || left.ty.as_ref().is_some_and(super::never_falsy) {
                return source;
            }
        }
        return set_array_source(classes, right, false);
    }
    // Follow array results through array operations. Dispatch can drop
    // a nil receiver arm or add one to the result (e.g. a slice).
    if let ExprNode::Send {
        recv: Some(recv),
        method,
        args,
        block,
        ..
    } = &*value.node
    {
        match recv.ty.as_ref()? {
            ty if has_array(ty) && value.ty.as_ref().is_some_and(has_array) => {
                return set_array_source(classes, recv, false);
            }
            Ty::Class { id, .. }
                if id.0.as_str() == "Set"
                    && method.as_str() == "to_a"
                    && args.is_empty()
                    && block.is_none() =>
            {
                let registered = classes.get(id)?.instance_methods.get(method)?;
                return matches!(registered, Ty::Array { elem } if **elem == Ty::Untyped)
                    .then(|| registered.clone());
            }
            _ => {}
        }
    }
    None
}

impl BodyTyper<'_> {
    // Prove the new array stays local. A bare read can alias it, pass
    // it to another method, or return it, so admit only known consumers.
    pub(super) fn read_only_map(&self, value: &Expr, name: &Symbol, scope: &Expr) -> bool {
        independent_map(value).is_some_and(|(_, method)| {
            !self.chain_defines(&ClassId("Array".into()), method)
                && self.only_array_reads(scope, name)
        })
    }

    pub(super) fn scalar_array_read(&self, method: &Symbol) -> bool {
        matches!(method.as_str(), "first" | "last" | "length" | "size" | "empty?")
            && !self.chain_defines(&ClassId("Array".into()), method)
    }

    pub(super) fn reads_membership(&self) -> bool {
        !self.chain_defines(&ClassId("Array".into()), &"include?".into())
    }

    fn only_array_reads(&self, expr: &Expr, name: &Symbol) -> bool {
        let local = |e: &Expr| matches!(&*e.node, ExprNode::Var { name: n, .. } if n == name);
        if let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*expr.node {
            if method.as_str() == "presence_in" && matches!(args.as_slice(), [list] if local(list)) {
                // Rails delegates membership to the list's include?.
                return self.reads_membership() && self.only_array_reads(recv, name);
            }
            if local(recv) && args.is_empty() {
                return self.scalar_array_read(method);
            }
        }
        let mut safe = !local(expr);
        expr.node.for_each_child(&mut |child| safe = safe && self.only_array_reads(child, name));
        safe
    }

    // A call can add values from its arguments, or yield the whole array
    // to code that can alias it. Widen before typing such a block, including
    // when the membership check itself is inside the block.
    pub(super) fn reads_array(&self, receiver: &Ty, method: &Symbol, args: &[Expr], block: Option<&Expr>) -> bool {
        let array = ClassId("Array".into());
        if self.chain_defines(&array, method) {
            return false;
        }
        if (args.is_empty() && block.is_none())
            || super::ENUMERABLE_METHODS.contains(&method.as_str())
            || matches!(method.as_str(), "each" | "last" | "[]" | "at" | "slice" | "fetch")
            || (args.len() == 1 && block.is_none() && matches!(method.as_str(), "-" | "&" | "flatten" | "sample"))
        {
            return true;
        }
        // Array#+ copies both sides but dispatch keeps the left element type.
        // Arguments are not typed yet. Only trust matching literal elements.
        if method.as_str() == "+" && block.is_none()
            && let (Ty::Array { elem }, [other]) = (receiver, args)
            && let ExprNode::Array { elements, .. } = &*other.node
        {
            return elements.iter().all(|e| matches!(&*e.node,
                ExprNode::Lit { value } if super::lit_ty(value) == **elem));
        }
        // A tap consisting solely of a direct read cannot leak its parameter.
        if method.as_str() == "tap" && args.is_empty()
            && let Some(ExprNode::Lambda { params, extra_params, body, .. }) = block.map(|b| &*b.node)
            && extra_params.is_empty()
            && let [param] = params.as_slice()
            && let ExprNode::Send { recv: Some(r), method, args, block: None, .. } = &*body.node
            && matches!(&*r.node, ExprNode::Var { name, .. } if name == param)
            && args.is_empty()
        {
            return self.scalar_array_read(method);
        }
        false
    }

    pub(super) fn stored_value_type(&self, value: &mut Expr, ctx: &Ctx) -> Ty {
        let mut ty = self.analyze_expr(value, ctx);
        if let Some(array) = stored_set_array(self.classes, value, &ty, false) {
            ty = array;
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
                // Reopening Set can replace initialize or new through a mixin
                // without adding a single method to Set's own tables.
                !class.source_instance_methods.is_empty() || !class.source_class_methods.is_empty()
                    || !class.instance_prepends.is_empty() || !class.includes.is_empty()
                    || class.unresolved_include || !class.class_method_extensions.is_empty()
                    || !class.hook_extensions.is_empty() || class.unknown_class_side_hook
                    || !class.class_side_hook_methods.is_empty()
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

    // Before the concern fold, the descendant's own tables need not
    // contain the methods its mixins and their hooks install.
    fn overridden_below(&self, id: &ClassId, side: MethodReceiver, method: &Symbol) -> bool {
        let supplies = |module: &ClassId| {
            // Includes can themselves include modules with prepends. Follow
            // the entire graph even before their methods have been folded.
            let mut pending = vec![module.clone()];
            let mut seen = crate::det::HashSet::default();
            while let Some(id) = pending.pop() {
                if !seen.insert(id.clone()) {
                    continue;
                }
                let Some(m) = self.classes.get(&id) else { return true };
                if m.unresolved_include || m.instance_prepends.iter().any(Option::is_none)
                    || m.source_instance_methods.contains(method)
                    || m.instance_methods.contains_key(method) || m.class_methods.contains_key(method)
                {
                    return true;
                }
                pending.extend(m.includes.iter().chain(m.instance_prepends.iter().flatten()).cloned());
            }
            false
        };
        let prepended = |info: &ClassInfo| {
            info.instance_prepends.iter().any(|module| module.as_ref().is_none_or(supplies))
        };
        if side == MethodReceiver::Instance && self.classes.get(id).is_some_and(prepended) {
            return true;
        }
        self.strict_descendants(id).iter().any(|child| {
            self.classes.get(child).is_none_or(|info| match side {
                MethodReceiver::Class => {
                    info.source_class_methods.contains(method)
                        || info.class_methods.contains_key(method)
                        || info.unknown_class_side_hook
                        || info.class_side_hook_methods.contains(method)
                        || info.class_method_extensions.iter().chain(&info.hook_extensions).any(supplies)
                }
                MethodReceiver::Instance => {
                    info.source_instance_methods.contains(method)
                        || info.instance_methods.contains_key(method)
                        || info.unresolved_include
                        || prepended(info)
                        || info.includes.iter().any(supplies)
                }
            })
        })
    }

    // A sibling call is fresh only if no competing implementation can
    // replace the body that supplied the evidence.
    fn sibling_factory(&self, expr: &Expr, ctx: &Ctx) -> Option<Ty> {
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
        let factory = self
            .classes
            .get(id)?
            .fresh_set_factories
            .get(&(side, method.clone()))?;
        if self.overridden_below(id, side, method) {
            return None;
        }
        match &expr.ty {
            Some(Ty::Class { args, .. }) if !args.is_empty() => expr.ty.clone(),
            _ => factory.clone(),
        }
    }

    // Only the immediate read sees this type. A local or another caller
    // still gets the open array from method_return_ty.
    pub(super) fn mapped_array_read(&self, expr: &Expr, ctx: &Ctx) -> Option<Ty> {
        if !matches!(&expr.ty, Some(Ty::Array { elem }) if **elem == Ty::Untyped) {
            return None;
        }
        self.sibling_factory(expr, ctx).filter(|ty| matches!(ty, Ty::Array { .. }))
    }

    pub(super) fn fresh_set_element(&self, expr: &Expr, ctx: &Ctx) -> Option<Ty> {
        if !matches!(&expr.ty, Some(Ty::Class { id, .. }) if id.0.as_str() == "Set") {
            return None;
        }
        let fresh = self.fresh_set_type(expr, ctx).or_else(|| self.sibling_factory(expr, ctx));
        let Ty::Class { id, args } = fresh.as_ref()? else {
            return None;
        };
        let [item] = args.as_slice() else { return None };
        (id.0.as_str() == "Set").then(|| item.clone())
    }
}
