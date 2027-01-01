//! Opt-in preparation of analyzed application code for a typed library.
//! Keep the original tree available for diagnostics and other providers.
use super::{Form, OWNER, RelationApi, relation_ty};
use crate::{
    App, ClassId, Symbol, Ty,
    analyze::{
        ClassInfo, ConstResolver, singleton_of, source_finder_classes, source_instance_method,
    },
    det::HashMap,
    dialect::{MethodDef, MethodReceiver, Model, Param, Scope},
    expr::{
        ArrayStyle, CLASS_OBJECT_VALUE, Expr, ExprNode as N, INDEXER_CLASS_QUERY_VALUE,
        INDEXER_INSTANCE_VALUE, LValue, Literal,
    },
    lower::typing::with_ty,
};
use std::sync::Arc;

impl RelationApi {
    /// Bind a complete method or return the first unsupported Relation send.
    /// This is a type and call-shape check. A provider must still check its
    /// available methods, column types and supported argument values.
    pub fn lower_method(
        &self,
        app: &App,
        owner: &ClassId,
        source: &MethodDef,
    ) -> Result<MethodDef, Symbol> {
        let mut method = source.clone();
        let root = match source.receiver {
            MethodReceiver::Class => app.models.iter().find(|m| m.name == *owner),
            MethodReceiver::Instance => None,
        };
        Flow::new(self, app).body(&mut method.params, &mut method.body, Root::outer(root))?;
        if let Some(sig) = &mut method.signature {
            materialize(sig);
        }
        Ok(method)
    }

    /// Inspect a discarded statement in a method already lowered by
    /// lower_method. Never turn an overridden model method into a transaction.
    pub fn write_transaction<'a>(
        &self,
        app: &App,
        owner: &ClassId,
        stmt: &'a Expr,
    ) -> Option<super::WriteTransaction<'a>> {
        let N::Send {
            recv: Some(recv),
            method,
            args,
            block: Some(block),
            ..
        } = &*stmt.node
        else {
            return None;
        };
        if method.as_str() != "transaction"
            || !args.is_empty()
            || !matches!(&*recv.node, N::Const { .. })
        {
            return None;
        }
        let flow = Flow::new(self, app);
        if &flow.forward(recv, method).ok()??.name != owner {
            return None;
        }
        let tx = super::writes::transaction(block, owner, &flow.resolver, |base| {
            flow.model(base).is_some_and(|model| &model.name == owner)
        })?;
        // A bare raise can be an application method. The statement API
        // does not retain the enclosing method side, so check both sides.
        if tx.rollback && (source_instance_method(app, owner, "raise")
            || ClassInfo::source_class_method(&flow.classes, owner, &"raise".into())
            || ClassInfo::class_method_ownership_unknown(&flow.classes, owner, &"raise".into()))
        {
            return None;
        }
        for write in tx.writes {
            self.bind_call(write, owner, Some(app))?;
        }
        Some(tx)
    }

    /// Prepare a controller action without treating implicit sends such as
    /// params as model forwards. Keep rendering and request lowering separate.
    pub fn lower_action(&self, app: &App, source: &Expr) -> Result<Expr, Symbol> {
        let mut body = source.clone();
        Flow::new(self, app).visit(&mut body, Root::outer(None))?;
        Ok(body)
    }

    /// Keep a named scope as a call so its receiver and arguments run once.
    pub fn lower_scope(&self, app: &App, model: &Model, source: &Scope) -> Result<Scope, Symbol> {
        let mut scope = source.clone();
        Flow::new(self, app).body(&mut scope.params, &mut scope.body, Root::outer(Some(model)))?;
        Ok(scope)
    }
}

// Replace only the analyzer's abstract relation leaves. In particular,
// keep the nil arm of a conditional return and the shape of signatures.
fn materialize(ty: &mut Ty) {
    if ty.find_type(&|t| matches!(t, Ty::Relation { .. })).is_none() {
        return;
    }
    match ty {
        Ty::Relation { of } => *ty = relation_ty(of),
        Ty::Array { elem } => materialize(Arc::make_mut(elem)),
        Ty::Hash { key, value } => {
            materialize(Arc::make_mut(key));
            materialize(Arc::make_mut(value));
        }
        Ty::Class { args, .. } | Ty::Tuple { elems: args } | Ty::Union { variants: args } => {
            args.iter_mut().for_each(materialize);
        }
        Ty::Record { row } => row.fields.values_mut().for_each(materialize),
        Ty::Fn(sig) => {
            for p in sig.params.iter_mut() {
                materialize(Arc::make_mut(&mut p.ty));
            }
            if let Some(block) = &mut sig.block {
                materialize(Arc::make_mut(block));
            }
            materialize(Arc::make_mut(&mut sig.ret));
        }
        _ => {}
    }
}

struct Flow<'a> {
    api: &'a RelationApi,
    app: &'a App,
    classes: HashMap<ClassId, ClassInfo>,
    resolver: Arc<ConstResolver>,
}

#[derive(Clone, Copy)]
struct Root<'a> {
    model: Option<&'a Model>,
    rebound: bool,
    in_local: bool,
}

impl<'a> Root<'a> {
    fn outer(model: Option<&'a Model>) -> Self {
        Self { model, rebound: false, in_local: false }
    }
}

// A sequence can carry its result type on just the final expression.
fn result_type(e: &Expr) -> Option<&Ty> {
    match (&e.ty, &*e.node) {
        (None, N::Seq { exprs }) => result_type(exprs.last()?),
        _ => e.ty.as_ref(),
    }
}

fn row_type(ty: &Ty) -> Option<&ClassId> {
    match ty {
        Ty::Relation { of } => Some(of),
        Ty::Class { id, args } if id.0.as_str() == OWNER => match args.as_slice() {
            [Ty::Class { id, .. }] => Some(id),
            _ => None,
        },
        _ => None,
    }
}

fn relation_receiver(ty: &Ty) -> bool {
    row_type(ty).is_some()
        || matches!(ty, Ty::Union { variants } if variants.iter().any(relation_receiver))
}

impl<'a> Flow<'a> {
    fn new(api: &'a RelationApi, app: &'a App) -> Self {
        let resolver = app.const_resolver.for_sources(&app.sources);
        let classes = source_finder_classes(app, &resolver);
        Self { api, app, classes, resolver }
    }

    fn body(&self, params: &mut [Param], body: &mut Expr, root: Root<'_>) -> Result<(), Symbol> {
        for default in params.iter_mut().filter_map(|p| p.default.as_mut()) {
            self.visit(default, root)?;
        }
        self.visit(body, root)
    }

    fn app_method(&self, model: &Model, method: &Symbol) -> bool {
        ClassInfo::source_class_method(&self.classes, &model.name, method)
    }

    // A nominal Article type alone also describes an instance. Only trust
    // constants and class objects proven by the analyzer.
    fn class_object(&self, recv: &Expr) -> Option<ClassId> {
        let ty = result_type(recv);
        if (recv.decisions & CLASS_OBJECT_VALUE != 0 || singleton_of(ty).is_some())
            && let Some(Ty::Class { id, .. }) = singleton_of(ty).or(ty)
        {
            return Some(id.clone());
        }
        // Scope defaults can reach us before the typer stamps constants.
        // Prefer the source namespace to the spelling of a bare constant.
        let N::Const { path } = &*recv.node else { return None };
        if let Some(id) = self.resolver.namespace(recv.span, path) {
            return Some(id.clone());
        }
        let path = path.iter().map(Symbol::as_str).collect::<Vec<_>>().join("::");
        let id = ClassId(path.trim_start_matches("::").into());
        self.classes.contains_key(&id).then_some(id)
    }

    fn model(&self, recv: &Expr) -> Option<&Model> {
        let id = self.class_object(recv)?;
        self.app.models.iter().find(|m| m.name == id)
    }

    // A user-defined eval/exec can yield normally. Check ownership on
    // the actual receiver side, including ordinary Ruby service classes.
    fn overrides_eval(&self, recv: &Expr, method: &Symbol) -> bool {
        if let Some(id) = self.class_object(recv) {
            ClassInfo::source_class_method(&self.classes, &id, method)
        } else {
            matches!(result_type(recv), Some(Ty::Class { id, .. })
                if source_instance_method(self.app, id, method.as_str()))
        }
    }

    fn query(&self, method: &Symbol, ty: Option<&Ty>) -> bool {
        ty.and_then(row_type).is_some()
            || self.api.0.iter().any(|entry| entry.message == *method)
            || crate::catalog::is_relation_builder_name(method.as_str())
    }

    fn qualify(&self, e: &mut Expr, root: Root<'_>) -> Result<(), Symbol> {
        let N::Send { recv, method, .. } = &mut *e.node else {
            return Ok(());
        };
        // Ingest already qualified some bare model calls with a synthetic
        // constant. Only that receiver follows a block's new self.
        let inserted = root.rebound
            && recv
                .as_ref()
                .is_some_and(|r| r.span.is_synthetic() && matches!(&*r.node, N::Const { .. }));
        if (inserted || recv.as_ref().is_none_or(|r| matches!(&*r.node, N::SelfRef)))
            && self.query(method, e.ty.as_ref())
        {
            // The analyzer typed later reads of this local against the
            // original self. Do not bind a new model under that stale type.
            if root.rebound && (root.in_local || root.model.is_none()) {
                return Err(method.clone());
            }
            let Some(model) = root.model else { return Ok(()) };
            if self.app_method(model, method) {
                if inserted {
                    *recv = None;
                }
            } else {
                *recv = Some(with_ty(
                    Expr::new(e.span, N::Const { path: model.name.const_path() }),
                    Ty::Class { id: model.name.clone(), args: Default::default() },
                ));
            }
        }
        Ok(())
    }

    fn visit(&self, e: &mut Expr, root: Root<'_>) -> Result<(), Symbol> {
        self.qualify(e, root)?;
        if let N::Send { recv: Some(recv), method, args, block, .. } = &mut *e.node {
            self.receiver(recv, method, root)?;
            for arg in args {
                self.visit(arg, root)?;
            }
            if let Some(block) = block {
                if matches!(
                    method.as_str(),
                    "instance_eval"
                        | "instance_exec"
                        | "class_eval"
                        | "class_exec"
                        | "module_eval"
                        | "module_exec"
                ) && matches!(&*block.node, N::Lambda { .. })
                {
                    // A Relation still has to satisfy the blockless RBS
                    // contract, even when it is one arm of a union.
                    if result_type(recv).is_some_and(relation_receiver) {
                        return Err(method.clone());
                    }
                    if matches!(&*recv.node, N::SelfRef) || self.overrides_eval(recv, method) {
                        self.visit(block, root)?;
                    } else {
                        let inner = Root { model: self.model(recv), rebound: true, ..root };
                        self.visit(block, inner)?;
                        if let N::Lambda { body, .. } = &*block.node
                            && let Some(ty) = result_type(body)
                        {
                            e.ty = Some(ty.clone());
                        }
                    }
                    if let Some(ty) = &mut e.ty {
                        materialize(ty);
                    }
                    return Ok(());
                }
                self.visit(block, root)?;
            }
            self.send(e)?;
        } else {
            let local = match &*e.node {
                N::Assign { target, .. } | N::OpAssign { target, .. } => {
                    matches!(target, LValue::Var { .. })
                }
                N::MultiAssign { targets, .. } => {
                    targets.iter().any(|t| matches!(t, LValue::Var { .. }))
                }
                _ => false,
            };
            let root = Root { in_local: root.in_local || local, ..root };
            let mut result = Ok(());
            e.node.for_each_child_mut(&mut |child| {
                if result.is_ok() {
                    result = self.visit(child, root);
                }
            });
            result?;
        }
        // A rebound block's analyzed sequence may still name the outer
        // model. Use the corrected last expression, as Ruby does.
        if let N::Seq { exprs } = &*e.node
            && (e.ty.is_none() || root.rebound)
            && let Some(ty) = exprs.last().and_then(result_type)
        {
            e.ty = Some(ty.clone());
        }
        if let Some(ty) = &mut e.ty {
            materialize(ty);
        } else if let N::Lit { value } = &*e.node {
            // The analyzer does not stamp literals in scope defaults.
            e.ty = match value {
                Literal::Int { .. } => Some(Ty::Int),
                Literal::Str { .. } => Some(Ty::Str),
                _ => None,
            };
        }
        Ok(())
    }

    // Bind from the inside out so both untyped defaults and newly qualified
    // calls supply their result to the next link. A dotted marker is the
    // exception: leave it intact and visit just its base.
    fn receiver(&self, recv: &mut Expr, method: &Symbol, root: Root<'_>) -> Result<(), Symbol> {
        // The narrow batch proxy is only valid as the immediate receiver
        // of a supported write. It must not escape as an ordinary Relation.
        if matches!(method.as_str(), "update_all" | "delete_all")
            && let N::Send {
                recv: Some(base),
                method: name,
                block: None,
                ..
            } = &mut *recv.node
            && self
                .api
                .0
                .iter()
                .any(|e| e.message == *name && e.form == Form::Batch)
        {
            // Probe a copy so ordinary or overridden methods still visit
            // their receiver and arguments exactly once on the normal path.
            let mut rows = base.clone();
            self.visit(&mut rows, root)?;
            let Some(model) = result_type(&rows).and_then(row_type) else {
                return self.visit(recv, root);
            };
            if !super::writes::filtered(&rows, model, |root| {
                self.model(root).is_some_and(|m| &m.name == model)
            }) {
                return Err(name.clone());
            }
            let model = model.clone();
            *base = rows;
            let call = self
                .api
                .bind_call(recv, &model, Some(self.app))
                .ok_or_else(|| method.clone())?;
            if call.form != Form::Batch {
                return Err(method.clone());
            }
            recv.ty = Some(call.result);
            let N::Send { args, .. } = &mut *recv.node else {
                unreachable!()
            };
            args[0] = super::batch_size(&args[0])
                .ok_or_else(|| method.clone())?
                .clone();
            return Ok(());
        }
        if let N::Send { method: name, args, block: None, .. } = &*recv.node
            && args.is_empty()
            && self.api.0.iter().any(|e| e.message == *method && e.marker.as_ref() == Some(name))
        {
            self.qualify(recv, root)?;
            if let N::Send { recv: Some(base), method: name, .. } = &mut *recv.node {
                self.visit(base, root)?;
                if let Some(id) = result_type(base).and_then(row_type) {
                    recv.ty = Some(relation_ty(id));
                } else if let Some(model) = self.forward(base, name)? {
                    recv.ty = Some(relation_ty(&model.name));
                } else if recv.ty.as_ref().and_then(row_type).is_some() {
                    return Err(name.clone());
                }
                return Ok(());
            }
        }
        self.visit(recv, root)
    }

    fn forward(&self, recv: &Expr, name: &Symbol) -> Result<Option<&Model>, Symbol> {
        if let Some(model) = self.model(recv) {
            if ClassInfo::class_method_ownership_unknown(&self.classes, &model.name, name) {
                return Err(name.clone());
            }
            return Ok((!self.app_method(model, name)).then_some(model));
        }
        // A branch that mixes models (or a model and nil) cannot select
        // one forward. Leave ordinary instance methods alone.
        let is_model = |ty: &Ty| {
            matches!(singleton_of(Some(ty)).unwrap_or(ty), Ty::Class { id, .. }
            if self.app.models.iter().any(|m| m.name == *id))
        };
        let ambiguous = match result_type(recv) {
            Some(Ty::Union { variants }) => {
                variants.iter().any(is_model) && recv.decisions & INDEXER_INSTANCE_VALUE == 0
            }
            Some(ty) => recv.decisions & INDEXER_CLASS_QUERY_VALUE != 0 && is_model(ty),
            None => false,
        };
        if ambiguous {
            return Err(name.clone());
        }
        Ok(None)
    }

    fn send(&self, e: &mut Expr) -> Result<(), Symbol> {
        let N::Send { recv: Some(recv), method, .. } = &*e.node else {
            return Ok(());
        };
        let model = if let Some(id) = result_type(recv).and_then(row_type) {
            id
        } else if result_type(recv).is_some_and(relation_receiver) {
            return Err(method.clone());
        } else if self.query(method, e.ty.as_ref())
            && let Some(model) = self.forward(recv, method)?
        {
            // The public Relation API also includes instance-only calls
            // such as to_a. Builders like Base.none are also forwarded
            // by the Ruby runtime but catalogued only on Relation.
            if crate::catalog::lookup(method.as_str(), crate::catalog::ReceiverContext::Class)
                .is_none()
                && !crate::catalog::is_relation_builder_name(method.as_str())
            {
                return Err(method.clone());
            }
            &model.name
        } else {
            return Ok(());
        };
        let call = self.api.bind_call(e, model, Some(self.app)).ok_or_else(|| method.clone())?;
        if call.form == Form::Batch { return Err(method.clone()); }
        let dotted = call.marker.is_some();
        let (name, form, result) = (call.name.clone(), call.form, call.result);
        let N::Send { recv, method, args, .. } = &mut *e.node else { unreachable!() };
        if dotted {
            let N::Send { recv: base, .. } = &mut *recv.as_mut().unwrap().node else {
                unreachable!()
            };
            *recv = base.take();
        }
        *method = name;
        if form == Form::Bound {
            let elements = args.split_off(1);
            let elem = if elements.iter().all(|arg| arg.ty == Some(Ty::Int)) {
                Ty::Int
            } else if elements.iter().all(|arg| arg.ty == Some(Ty::Str)) {
                Ty::Str
            } else {
                Ty::Union { variants: vec![Ty::Int, Ty::Str].into() }
            };
            args.push(with_ty(
                Expr::new(e.span, N::Array { elements, style: ArrayStyle::Brackets }),
                Ty::Array { elem: elem.into() },
            ));
        }
        e.ty = Some(result);
        Ok(())
    }
}
