//! Class parameters on RBS instance signatures. The binder travels with
//! the type, including through nested containers and the method registry.

use super::{ClassParams, Ty};
use crate::dialect::{LibraryClass, MethodDef, MethodReceiver};
use crate::ident::ClassId;
use std::sync::Arc;

/// A returned constructor can infer a narrower binding than its RBS
/// result. Typed emitters need the conversion at construction, before the value
/// is enclosed in the invariant struct.
pub(crate) fn constructor_storage<'a>(actual: &'a Ty, ret: Option<&'a Ty>) -> &'a Ty {
    if let Ty::Class { id, args } = actual
        && let Some(result @ Ty::Class { id: dest, args: slots }) = ret.map(Ty::peel_nilable)
        && id == dest && args.len() == slots.len()
        && args.iter().zip(slots).all(|(a, b)| {
            a == b || matches!(b, Ty::Untyped)
                || (b != b.peel_nilable() && (matches!(a, Ty::Nil) || a == b.peel_nilable()))
        })
    {
        return result;
    }
    actual
}

impl crate::dialect::MethodDef {
    pub(crate) fn accepts_rbs_parameters(&self, sig: &Ty) -> bool {
        let Ty::Fn(f) = sig else { return false };
        f.params.len() == self.params.len() && f.params.iter().zip(&self.params).all(|(d, p)| d.kind == p.ty_kind())
    }

    /// Match the original Ruby declaration after keyword alignment.
    /// Ingest sometimes flattens optional keywords and **opts into
    /// optional positionals. Those slots still require keyword RBS.
    pub(crate) fn accepts_attached_singleton(&self) -> bool {
        use super::ParamKind;
        let Some(Ty::Fn(f)) = &self.signature else { return false };
        // MethodDef carries &block separately. An implicit yield also
        // accepts a block without adding a positional argument.
        let params = f.params.iter().filter(|p| p.kind != ParamKind::Block);
        params.clone().count() == self.params.len() && params.zip(&self.params).all(|(d, p)| {
            let kind = if p.from_keyword {
                ParamKind::Keyword { required: false }
            } else if p.from_kwrest {
                ParamKind::KeywordRest
            } else {
                p.ty_kind()
            };
            d.kind == kind && (!matches!(kind, ParamKind::Keyword { .. }) || d.name == p.name)
        })
    }

    /// RBS groups required and optional keywords, while Ruby keeps source
    /// order. Align once before body typing and positional target emission.
    pub(crate) fn attach_library_signature(&mut self, mut sig: Ty) {
        use super::ParamKind;
        // Neither a singleton factory nor a concrete initializer needs to
        // mention T. Both still have to agree with the Ruby argument order.
        if (sig.contains_class_param() || self.receiver == MethodReceiver::Class
            || self.name.as_str() == "initialize")
            && let Ty::Fn(function) = &mut sig
        {
            // The RBS parser preserves the spelling of (T | nil)? for
            // round trips. Its executable signature has just one nil.
            for ty in std::iter::once(&mut function.ret).chain(function.params.iter_mut().map(|p| &mut p.ty)) {
                let (value, layers) = ty.collapse_nilable();
                if layers != 0 && value.contains_class_param() {
                    *ty = value.clone().into();
                }
            }
            for (i, param) in self.params.iter().enumerate() {
                if (param.keyword || param.from_keyword)
                    && function
                        .params
                        .get(i)
                        .is_some_and(|p| matches!(p.kind, ParamKind::Keyword { .. }))
                    && let Some(j) = function.params.iter().position(|p| {
                        matches!(p.kind, ParamKind::Keyword { .. }) && p.name == param.name
                    })
                    && i != j
                {
                    function.params.swap(i, j);
                }
            }
        }
        self.signature = Some(sig);
    }
}

impl LibraryClass {
    /// The emitters look up parameter lists by name. Keep the instance
    /// entry for a typed value receiver even when a singleton method has
    /// the same name. Only colliding pairs need a separate lookup key.
    pub(crate) fn parameter_keys<'a>(
        methods: impl Iterator<Item = &'a MethodDef> + Clone,
    ) -> impl Iterator<Item = (&'a MethodDef, std::borrow::Cow<'a, str>)> {
        use std::borrow::Cow;
        let mut instances = crate::det::HashSet::default();
        if methods
            .clone()
            .any(|m| m.signature.as_ref().is_some_and(Ty::contains_class_param))
        {
            instances.extend(
                methods
                    .clone()
                    .filter(|m| m.receiver == MethodReceiver::Instance)
                    .map(|m| m.name.clone()),
            );
        }
        methods.map(move |m| {
            let name = m.name.as_str();
            let key = if m.receiver == MethodReceiver::Class && instances.contains(&m.name) {
                Cow::Owned(format!("self.{name}"))
            } else {
                Cow::Borrowed(name)
            };
            (m, key)
        })
    }

    pub fn class_params(&self) -> Option<&Arc<ClassParams>> {
        self.methods()
            .find_map(|m| m.signature.as_ref()?.class_binder(&self.name))
    }
}

impl ClassParams {
    pub(crate) fn instance_type(self: &Arc<Self>) -> Ty {
        Ty::Class {
            id: self.owner.clone(),
            args: (0..self.names.len())
                .map(|index| Ty::TypeParam {
                    binder: self.clone(),
                    index,
                })
                .collect(),
        }
    }
}

impl Ty {
    pub(crate) fn class_binder(&self, owner: &ClassId) -> Option<&Arc<ClassParams>> {
        let Ty::TypeParam { binder, .. } = self.find_type(
            &|ty| matches!(ty, Ty::TypeParam { binder, .. } if &binder.owner == owner),
        )?
        else {
            return None;
        };
        Some(binder)
    }

    /// An inherited signature can still contain the ancestor's parameters.
    /// Until superclass arguments are projected, the receiver cannot bind
    /// those slots. Keep late-bound instance returns on the actual receiver.
    pub(crate) fn subst_receiver(&self, owner: &ClassId, receiver: &Ty) -> Ty {
        let mut applied = self.subst_self(receiver);
        if matches!(receiver, Ty::Class { args, .. } if !args.is_empty())
            && let Ty::Fn(sig) = &mut applied
            && let Some(result) = sig.ret.normalized_result()
        {
            sig.ret = result.into();
        }
        if matches!(receiver, Ty::Class { id, .. } if id != owner)
            && self.class_binder(owner).is_some()
        {
            applied.subst_self(&Ty::Class {
                id: owner.clone(),
                args: Default::default(),
            })
        } else {
            applied
        }
    }

    pub(crate) fn contains_class_param(&self) -> bool {
        self.find_type(&|ty| matches!(ty, Ty::TypeParam { .. }))
            .is_some()
    }

    pub(crate) fn find_type(&self, matches: &dyn Fn(&Ty) -> bool) -> Option<&Ty> {
        if matches(self) {
            return Some(self);
        }
        match self {
            Ty::Array { elem } => elem.find_type(matches),
            Ty::Hash { key, value } => key.find_type(matches).or_else(|| value.find_type(matches)),
            Ty::Class { args, .. } | Ty::Tuple { elems: args } | Ty::Union { variants: args } => {
                args.iter().find_map(|ty| ty.find_type(matches))
            }
            Ty::Record { row } => row.fields.values().find_map(|ty| ty.find_type(matches)),
            Ty::Fn(sig) => sig
                .params
                .iter()
                .find_map(|p| p.ty.find_type(matches))
                .or_else(|| sig.ret.find_type(matches))
                .or_else(|| sig.block.as_ref()?.find_type(matches)),
            _ => None,
        }
    }

    /// Infer positional constructor arguments by matching the parameter
    /// pattern against each argument. Never bind a nested class's variables.
    pub(crate) fn constructed_type(&self, owner: &ClassId, args: &[crate::Expr]) -> Option<Ty> {
        let Ty::Fn(sig) = self else { return None };
        let binder = self.class_binder(owner)?;
        use crate::expr::ExprNode;
        // An unexpanded splat has the type of the whole collection. It
        // cannot be matched to a single positional parameter.
        if args.iter().any(|a| {
            matches!(
                &*a.node,
                ExprNode::Splat { .. } | ExprNode::KeywordSplat { .. }
            )
        }) {
            return None;
        }
        use super::ParamKind;
        // A trailing keyword hash is positional when the constructor
        // has no keyword parameters, as for Box.new(key: value).
        let accepts_keywords = sig
            .params
            .iter()
            .any(|p| matches!(p.kind, ParamKind::Keyword { .. } | ParamKind::KeywordRest));
        let (args, keywords) = match args.split_last() {
            Some((last, positional)) if accepts_keywords => match &*last.node {
                ExprNode::Hash {
                    kwargs: true,
                    entries,
                } => (positional, entries.as_slice()),
                _ => (args, &[][..]),
            },
            _ => (args, &[][..]),
        };
        let mut slots = vec![None; binder.names.len()];
        let mut bind = |pattern: &Ty, value: &crate::Expr| {
            pattern.bind_expr_argument(owner, value, &mut slots);
        };
        for (key, value) in keywords {
            let ExprNode::Lit {
                value: crate::expr::Literal::Sym { value: name },
            } = &*key.node
            else {
                return None;
            };
            if let Some(p) = sig
                .params
                .iter()
                .find(|p| matches!(p.kind, ParamKind::Keyword { .. }) && &p.name == name)
            {
                bind(&p.ty, value);
            } else if let Some(p) = sig
                .params
                .iter()
                .find(|p| matches!(p.kind, ParamKind::KeywordRest))
                && let Ty::Hash { value: pattern, .. } = p.ty.as_ref()
            {
                bind(pattern, value);
            }
        }
        // Reserve trailing required arguments before consuming an optional
        // or a splat. Keyword parameters have no positional slot.
        let mut next = 0;
        for (i, param) in sig.params.iter().enumerate() {
            let tail = || {
                sig.params[i + 1..]
                    .iter()
                    .filter(|p| matches!(p.kind, ParamKind::Required))
                    .count()
            };
            let (pattern, count) = match param.kind {
                ParamKind::Required => (param.ty.as_ref(), 1),
                ParamKind::Optional if args.len() > next + tail() => (param.ty.as_ref(), 1),
                ParamKind::Rest => {
                    let Ty::Array { elem } = param.ty.as_ref() else {
                        continue;
                    };
                    (elem.as_ref(), args.len().saturating_sub(next + tail()))
                }
                _ => continue,
            };
            for arg in args.iter().skip(next).take(count) {
                bind(pattern, arg);
            }
            next += count;
        }
        Some(Ty::Class {
            id: owner.clone(),
            args: slots
                .into_iter()
                .map(|t| t.unwrap_or(Ty::Untyped))
                .collect(),
        })
    }

    /// Ruby array literals acquire tuple positions from the formal type.
    /// A splat or a different arity cannot be zipped positionally.
    pub(crate) fn tuple_literal<'a>(
        &'a self,
        arg: &'a crate::Expr,
    ) -> Option<impl ExactSizeIterator<Item = (&'a Ty, &'a crate::Expr)>> {
        use crate::expr::ExprNode;
        let Ty::Tuple { elems } = self.peel_nilable() else { return None };
        let ExprNode::Array { elements, .. } = &*arg.node else { return None };
        if elems.len() != elements.len() || elements.iter().any(|e| matches!(&*e.node, ExprNode::Splat { .. })) {
            return None;
        }
        Some(elems.iter().zip(elements))
    }

    /// The ordinary join of conditional branches erases the positional
    /// types of array literals. Preserve each arm until storage is known.
    pub(crate) fn tuple_branches<'a>(&self, arg: &'a crate::Expr) -> Option<(&'a crate::Expr, &'a crate::Expr, &'a crate::Expr)> {
        let crate::expr::ExprNode::If { cond, then_branch, else_branch } = &*arg.node else { return None };
        self.find_type(&|t| matches!(t, Ty::Tuple { .. }))?;
        Some((cond, then_branch, else_branch))
    }

    /// Only the last statement of an argument block contributes a value.
    pub(crate) fn tuple_sequence<'a>(&self, arg: &'a crate::Expr) -> Option<(&'a crate::Expr, &'a [crate::Expr])> {
        let crate::expr::ExprNode::Seq { exprs } = &*arg.node else { return None };
        self.find_type(&|t| matches!(t, Ty::Tuple { .. }))?;
        exprs.split_last()
    }

    /// The targets erase a union of tuples to Value / Any?. Only
    /// reconstruct tuple storage if every variant has the right arity.
    pub(crate) fn accepts_tuple_union(&self, arg: &crate::Expr) -> bool {
        matches!((self.peel_nilable(), &arg.ty),
            (Ty::Tuple { elems }, Some(Ty::Union { variants }))
            if variants.iter().all(|v| matches!(v, Ty::Tuple { elems: fields } if fields.len() == elems.len())))
    }

    pub(crate) fn tuple_index(&self, index: &crate::Expr) -> Option<(super::TupleIndex, &[Ty])> {
        use super::TupleIndex;
        use crate::expr::{ExprNode, Literal};
        let Ty::Tuple { elems } = self.peel_nilable() else { return None };
        let selection = match &*index.node {
            ExprNode::Lit { value: Literal::Int { value } } => {
                let at = if *value < 0 { *value + elems.len() as i64 } else { *value };
                usize::try_from(at).ok().filter(|i| *i < elems.len() && elems[*i] != Ty::Nil)
                    .map_or(TupleIndex::Missing, TupleIndex::Field)
            }
            ExprNode::Range { .. } => return None,
            _ if matches!(index.ty.as_ref().map(Ty::peel_nilable),
                Some(Ty::Class { id, .. }) if id.0.as_str() == "Range") => return None,
            _ => TupleIndex::Dynamic,
        };
        Some((selection, elems))
    }

    pub(crate) fn bind_expr_argument(&self, owner: &ClassId, arg: &crate::Expr, slots: &mut [Option<Ty>]) {
        // A divergent branch never passes a value to the constructor.
        if matches!(arg.ty, Some(Ty::Bottom)) { return; }
        if let Some((last, _)) = self.tuple_sequence(arg) {
            self.bind_expr_argument(owner, last, slots);
            return;
        }
        if let Some((_, yes, no)) = self.tuple_branches(arg) {
            self.bind_expr_argument(owner, yes, slots);
            self.bind_expr_argument(owner, no, slots);
            return;
        }
        if let Some(ty) = &arg.ty {
            let actual = crate::analyze::class_object_arg_ty(arg, ty.clone());
            self.bind_argument(owner, &actual, slots);
        }
        // Array and Hash inference normally uses their joined element type.
        // Recover only tuple positions that this join could not preserve.
        if self.find_type(&|t| matches!(t, Ty::Tuple { .. })).is_some() {
            self.bind_literal_tuples(owner, arg, slots);
        }
    }

    fn bind_literal_tuples(&self, owner: &ClassId, arg: &crate::Expr, slots: &mut [Option<Ty>]) {
        use crate::expr::ExprNode;
        match (self.peel_nilable(), &*arg.node) {
            (_, ExprNode::If { .. }) => self.bind_expr_argument(owner, arg, slots),
            (_, ExprNode::Seq { exprs }) if !exprs.is_empty() => self.bind_expr_argument(owner, arg, slots),
            (Ty::Array { elem }, ExprNode::Array { elements, .. }) => {
                for item in elements { elem.bind_literal_tuples(owner, item, slots); }
            }
            (Ty::Hash { key, value }, ExprNode::Hash { entries, .. }) => {
                for (k, v) in entries {
                    key.bind_literal_tuples(owner, k, slots);
                    value.bind_literal_tuples(owner, v, slots);
                }
            }
            (Ty::Tuple { elems: pattern }, _) => {
                if let Some(pairs) = self.tuple_literal(arg) {
                    for (pattern, item) in pairs {
                        pattern.bind_expr_argument(owner, item, slots);
                    }
                } else if let Some(actual) = &arg.ty {
                    // A typed tuple and a literal can be siblings. The
                    // joined container may no longer carry either shape.
                    let alternatives = match actual {
                        Ty::Union { variants } => variants.as_slice(),
                        _ => std::slice::from_ref(actual),
                    };
                    for alt in alternatives {
                        if matches!(alt, Ty::Tuple { elems } if pattern.len() == elems.len()) {
                            self.bind_argument(owner, alt, slots);
                        } else if !(alt == &Ty::Nil && (self != self.peel_nilable()
                            || matches!(&*arg.node, ExprNode::Ivar { .. }) && actual != &Ty::Nil))
                        {
                            // No positional evidence for this possible value.
                            // Erase only parameters belonging to this tuple.
                            for (i, slot) in slots.iter_mut().enumerate() {
                                if self.find_type(&|t| matches!(t, Ty::TypeParam { binder, index }
                                    if &binder.owner == owner && *index == i)).is_some()
                                {
                                    *slot = Some(Ty::Untyped);
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// The literal fixes T but the pattern still supplies the container
    /// shape. For Array[T?] and [1], storage is Array[Integer?].
    pub(crate) fn argument_storage_type(&self, arg: &crate::Expr) -> Option<Ty> {
        arg.ty.as_ref()?;
        let Ty::TypeParam { binder, .. } =
            self.find_type(&|t| matches!(t, Ty::TypeParam { .. }))?
        else {
            return None;
        };
        let mut slots = vec![None; binder.names.len()];
        self.bind_expr_argument(&binder.owner, arg, &mut slots);
        Some(
            self.subst_self(&Ty::Class {
                id: binder.owner.clone(),
                args: slots
                    .into_iter()
                    .map(|t| t.unwrap_or(Ty::Untyped))
                    .collect(),
            }),
        )
    }

    /// Substituting Integer? for T in Array[T?] gives Array[Integer?].
    /// Only normalize returned values. Parameters and fields retain their
    /// declared storage, as do the arguments of an invariant class.
    pub(crate) fn normalized_result(&self) -> Option<Ty> {
        match self {
            Ty::Array { elem } => Some(Ty::Array { elem: elem.normalized_result()?.into() }),
            Ty::Hash { key, value } => {
                let k = key.normalized_result();
                let v = value.normalized_result();
                if k.is_none() && v.is_none() { return None; }
                Some(Ty::Hash {
                    key: k.map(Arc::new).unwrap_or_else(|| key.clone()),
                    value: v.map(Arc::new).unwrap_or_else(|| value.clone()),
                })
            }
            Ty::Union { variants } if variants.len() == 2 && variants.contains(&Ty::Nil) => {
                let (single, layers) = self.collapse_nilable();
                // T? with T = nil has just one possible Ruby value.
                if single.peel_nilable() == &Ty::Nil { return Some(Ty::Nil); }
                match single.peel_nilable().normalized_result() {
                    Some(inner) => Some(Ty::Union { variants: vec![inner, Ty::Nil].into() }),
                    None => (layers > 0).then(|| single.clone()),
                }
            }
            _ => None,
        }
    }

    /// The Ruby value type and the number of redundant nil layers
    /// introduced by substitution. Do not descend into collection storage.
    pub(crate) fn collapse_nilable(&self) -> (&Ty, usize) {
        let mut ty = self;
        let mut layers = 0;
        while let Ty::Union { variants } = ty.peel_nilable()
            && variants.len() == 2 && variants.contains(&Ty::Nil)
        {
            ty = ty.peel_nilable();
            layers += 1;
        }
        (ty, layers)
    }

    fn bind_argument(&self, owner: &ClassId, actual: &Ty, slots: &mut [Option<Ty>]) {
        let (actual, _) = actual.collapse_nilable();
        match (self, actual) {
            // An empty collection contributes fresh, unconstrained slots.
            // They neither supply a binding nor conflict with a sibling
            // argument that does. Explicit untyped still counts as evidence.
            (_, Ty::Var { .. }) => {}
            (Ty::TypeParam { binder, index }, _) if &binder.owner == owner => {
                let slot = &mut slots[*index];
                *slot = Some(match slot.take() {
                    Some(previous) if &previous != actual => Ty::Untyped,
                    _ => actual.clone(),
                });
            }
            (Ty::Union { variants }, _) if variants.len() == 2 && variants.contains(&Ty::Nil) => {
                let pattern = self.peel_nilable();
                let actual = actual.peel_nilable();
                if !matches!(actual, Ty::Nil) && !matches!(pattern, Ty::Union { .. }) {
                    pattern.bind_argument(owner, actual, slots);
                }
            }
            (Ty::Record { row }, Ty::Record { row: values }) => {
                for (name, pattern) in row.fields.iter() {
                    if let Some(value) = values.fields.get(name) {
                        pattern.bind_argument(owner, value, slots);
                    }
                }
            }
            (Ty::Tuple { elems }, Ty::Tuple { elems: values }) if elems.len() == values.len() => {
                for (pattern, arg) in elems.iter().zip(values.iter()) {
                    pattern.bind_argument(owner, arg, slots);
                }
            }
            (Ty::Array { elem }, Ty::Array { elem: arg }) => elem.bind_argument(owner, arg, slots),
            (Ty::Hash { key, value }, Ty::Hash { key: k, value: v }) => {
                key.bind_argument(owner, k, slots);
                value.bind_argument(owner, v, slots);
            }
            (
                Ty::Class { id, args },
                Ty::Class {
                    id: other,
                    args: values,
                },
            ) if id == other => {
                for (param, arg) in args.iter().zip(values.iter()) {
                    param.bind_argument(owner, arg, slots);
                }
            }
            _ => {}
        }
    }
}
