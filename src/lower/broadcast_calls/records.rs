//! A broadcast asked of a record by its type (`article.broadcast_append_to "s"` in a service, `chat.broadcast_remove` in a
//! controller), for Spinel, which has no `Turbo::Broadcastable` to answer it: written out as the `Broadcasts` call it makes.
//! A form left alone here is reported by the emitted-method check, so nothing is dropped quietly.

use crate::app::App;
use crate::det::HashMap;
use crate::diagnostic::Diagnostic;
use crate::dialect::{Association, ControllerBodyItem, LibraryClass, MethodDef, MethodReceiver, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode, InterpPart, LValue, Literal};
use crate::ident::{ClassId, Symbol, VarId};
use crate::lower::broadcasts::{stream_name, Streamable};
use crate::lower::controller_to_library::broadcasts as shared;
use crate::lower::view_to_library::PartialCallContract;
use crate::naming::{demodulize, snake_case};
use crate::span::Span;
use crate::ty::Ty;

type Partials = HashMap<(String, String), PartialCallContract>;

/// A class whose instances answer `Turbo::Broadcastable`'s calls.
struct Kind<'a> {
    name: &'a str,
    methods: Vec<&'a MethodDef>,
    belongs_to: Vec<&'a Symbol>,
    /// No row, so no GlobalID, and no key but its own.
    rowless: bool,
    /// A row's class is known only from its `type`.
    by_type: bool,
    /// The classes of the app that are kept quiet at times.
    suppressed: &'a [ClassId],
    /// Answers `model_name`, which every call but a refresh asks for.
    named: bool,
}

impl<'a> Kind<'a> {
    fn of_model(model: &'a Model) -> Self {
        Kind {
            name: model.name.0.as_str(),
            methods: model.methods().collect(),
            belongs_to: model
                .associations()
                .filter_map(|a| match a {
                    Association::BelongsTo { name, optional: false, .. } => Some(name),
                    _ => None,
                })
                .collect(),
            rowless: model.parent.is_none(),
            by_type: !model.sti_subclass_names.is_empty(),
            suppressed: &model.suppressed_broadcasts,
            named: true,
        }
    }

    fn of_class(class: &'a LibraryClass) -> Self {
        let methods: Vec<&MethodDef> = class.methods().collect();
        let named = methods.iter().any(|m| m.name.as_str() == "dom_prefix") && methods.iter().any(|m| m.name.as_str() == "dom_key_text");
        Kind { name: class.name.0.as_str(), methods, belongs_to: Vec::new(), rowless: true, by_type: false, suppressed: &[], named }
    }

    fn defines(&self, method: &str) -> bool {
        self.methods.iter().any(|m| m.name.as_str() == method)
    }

    fn plural(&self) -> String {
        crate::naming::pluralize_snake(&crate::naming::underscore(self.name).replace('/', "_"))
    }
}

fn broadcastable(class: &LibraryClass) -> bool {
    !class.is_module && class.includes().any(|i| i.0.as_str().trim_start_matches("::") == "Turbo::Broadcastable")
}

struct Records<'a> {
    models: HashMap<&'a str, Kind<'a>>,
    partials: Partials,
    /// The partials with a Turbo Stream template, which may stand beside an HTML one of the name.
    streams: Partials,
    /// The HTML templates that read nothing of a controller's, by the path a render names.
    alone: HashMap<String, (String, Symbol)>,
    /// The partials a call here hands something else under their record's name.
    loose: std::cell::RefCell<crate::det::HashSet<(String, String)>>,
    /// Every method the app defines: a call of one of these names on a receiver of no known type may be the app's own.
    own: crate::det::HashSet<Symbol>,
    /// Whether a controller class of the app defines a `render` of its own.
    own_render: bool,
}

pub(super) fn apply(app: &mut App) -> Vec<Diagnostic> {
    if !mentions_broadcast(app) {
        return Vec::new();
    }
    let mut left = Vec::new();
    let given = |app: &App| crate::lower::view_to_library::render_locals_keys_for_app(app);
    let before = given(app);
    let owners: Vec<Model> = app.models.clone();
    let classes: Vec<LibraryClass> = app.library_classes.iter().filter(|c| broadcastable(c)).cloned().collect();
    // Read of every view at once, as the emit reads them: two formats of one partial share the locals either is given.
    let contracts = |stream: bool| {
        let (of_format, mut views): (Vec<_>, Vec<_>) = app.views.iter().cloned().partition(|v| (v.format.as_str() == "turbo_stream") == stream);
        let named: crate::det::HashSet<(String, String)> = of_format
            .iter()
            .filter_map(|v| v.name.as_str().rsplit_once('/'))
            .map(|(dir, base)| (crate::naming::camelize_path(&snake_case(dir)), base.trim_start_matches('_').to_string()))
            .collect();
        // Last, as the later of two views of a name is the one answered.
        views.extend(of_format);
        let mut all = crate::lower::view_to_library::partial_call_contracts_with(
            &views,
            &app.controllers,
            &app.library_classes,
            &app.models,
            crate::lower::view_to_library::app_defines_fields_helper(app),
        );
        all.retain(|at, _| named.contains(at));
        all
    };
    let (partials, streams) = (contracts(false), contracts(true));
    let records = Records { models: classes.iter().map(|c| (c.name.0.as_str(), Kind::of_class(c))).chain(owners.iter().map(|m| (m.name.0.as_str(), Kind::of_model(m)))).collect(), partials, streams, own: own_methods(app), own_render: defines_render(app), alone: templates_alone(app), loose: Default::default() };
    for model in &mut app.models {
        let owner = records.models.get(model.name.0.as_str());
        for item in &mut model.body {
            let ModelBodyItem::Method { method, .. } = item else { continue };
            let owner = owner.filter(|_| method.receiver == MethodReceiver::Instance);
            records.rewrite(&mut method.body, owner);
        }
    }
    for class in &mut app.library_classes {
        let owner = match class.is_module {
            true => super::enclosing_model(&class.name, &owners).and_then(|m| records.models.get(m.name.0.as_str())),
            false => records.models.get(class.name.0.as_str()),
        };
        for method in class.methods_mut() {
            let owner = owner.filter(|_| method.receiver == MethodReceiver::Instance);
            records.rewrite(&mut method.body, owner);
        }
    }
    for controller in &mut app.controllers {
        for item in &mut controller.body {
            if let ControllerBodyItem::Action { action, .. } = item {
                records.rewrite(&mut action.body, None);
            }
        }
    }
    // Not in a controller, where `controller_to_library::broadcasts` reads the names it knows and reports the rest.
    for model in &app.models {
        let owner = records.models.get(model.name.0.as_str());
        model.methods().for_each(|m| records.report(&m.body, owner, &mut left));
        // A declaration's, which nothing on Spinel answers where it was not written out.
        for method in model.methods().filter(|m| m.name.as_str().starts_with(super::declared::PREFIX)) {
            if let ExprNode::Send { recv: None, method: called, .. } = &*method.body.node
                && Call::named(called.as_str()).is_some()
            {
                left.push(Diagnostic::unsupported(
                    method.body.span,
                    Some(Symbol::from("spinel")),
                    "broadcast",
                    format!("this declaration of `{}` broadcasts to or renders what is not known until it runs", model.name.0.as_str()),
                ));
            }
        }
    }
    for class in &app.library_classes {
        let owner = records.models.get(class.name.0.as_str());
        class.methods().for_each(|m| records.report(&m.body, owner, &mut left));
    }
    app.test_modules.iter_mut().for_each(call_through);
    crate::lower::for_each_test_body(app, &mut |body| {
        inline_options(body);
        records.rewrite(body, None);
    });
    let after = given(app);
    let loose = records.loose.take();
    keep_locals(app, &before, &after);
    for view in &mut app.views {
        view.any_record = view.name.as_str().rsplit_once('/').is_some_and(|(dir, base)| {
            let stem = base.split('.').next().unwrap_or(base);
            stem.starts_with('_') && loose.contains(&(crate::naming::camelize_path(&snake_case(dir)), stem.trim_start_matches('_').to_string()))
        });
    }
    left
}

/// The calls a strict target has no method for: all but the five its models' own bodies are rewritten from.
pub(super) fn unanswered(app: &App, target: crate::build_target::BuildTarget) -> Vec<Diagnostic> {
    if !mentions_broadcast(app) {
        return Vec::new();
    }
    let kinds: HashMap<&str, Kind> = app.models.iter().map(|m| (m.name.0.as_str(), Kind::of_model(m))).collect();
    let own = own_methods(app);
    let mut out = Vec::new();
    let mut visit = |body: &Expr, owner: bool| unanswered_in(body, owner, &kinds, &own, target, &mut out);
    app.models.iter().flat_map(|m| m.methods()).for_each(|m| visit(&m.body, m.receiver == MethodReceiver::Instance));
    app.library_classes.iter().flat_map(|c| c.methods()).for_each(|m| visit(&m.body, false));
    app.controllers.iter().flat_map(|c| c.actions()).for_each(|a| visit(&a.body, false));
    out
}

fn unanswered_in(
    e: &Expr, owner: bool, kinds: &HashMap<&str, Kind>, own: &crate::det::HashSet<Symbol>, target: crate::build_target::BuildTarget, out: &mut Vec<Diagnostic>,
) {
    const REWRITTEN: [&str; 5] = ["broadcast_append_to", "broadcast_prepend_to", "broadcast_replace_to", "broadcast_update_to", "broadcast_remove_to"];
    if let ExprNode::Send { recv, method, .. } = &*e.node
        && Call::named(method.as_str()).is_some()
        && !REWRITTEN.contains(&method.as_str())
        && !own.contains(method)
    {
        let record = match recv {
            None => owner,
            Some(r) if matches!(&*r.node, ExprNode::SelfRef) => owner,
            Some(r) => matches!(r.ty.as_ref().map(Ty::peel_nilable), Some(Ty::Class { id, .. }) if kinds.contains_key(id.0.as_str())),
        };
        if record {
            out.push(Diagnostic::unsupported(
                e.span,
                Some(Symbol::from(target.as_str())),
                "broadcast",
                format!("`{method}` of a record is answered only by the Ruby family's trees"),
            ));
        }
    }
    if let ExprNode::Send { method, .. } = &*e.node
        && super::suppress::names(method.as_str())
        && !own.contains(method)
    {
        out.push(Diagnostic::unsupported(
            e.span,
            Some(Symbol::from(target.as_str())),
            "broadcast",
            format!("`{method}` is answered only by the Ruby family's trees"),
        ));
    }
    e.node.for_each_child(&mut |c| unanswered_in(c, owner, kinds, own, target, out));
}

fn keep_locals(app: &mut App, before: &HashMap<(String, String), Vec<String>>, after: &HashMap<(String, String), Vec<String>>) {
    let stems = crate::lower::view_to_library::PartialStems::of(&app.views);
    for view in &mut app.views {
        if !view.name.as_str().rsplit('/').next().is_some_and(|base| base.starts_with('_')) {
            continue;
        }
        let key = crate::lower::view_to_library::view_key(view, &stems);
        let Some(names) = before.get(&key) else { continue };
        view.broadcast_locals = names.iter().filter(|n| after.get(&key).is_none_or(|left| !left.contains(n))).cloned().collect();
    }
}

fn templates_alone(app: &App) -> HashMap<String, (String, Symbol)> {
    let closures = crate::lower::view_to_library::view_ivar_closures(&app.views, &app.controllers);
    let reads_ivar = |v: &crate::dialect::View| {
        let Some((dir, base)) = v.name.as_str().rsplit_once('/') else { return true };
        closures.get(&(crate::naming::camelize_path(&snake_case(dir)), base.to_string())).is_none_or(|read| !read.is_empty())
    };
    app.views
        .iter()
        .filter(|v| v.format.as_str() == "html" && !v.jbuilder && !reads_ivar(v))
        .filter_map(|v| {
            let (dir, base) = v.name.as_str().rsplit_once('/')?;
            let stem = base.split('.').next()?;
            let method = crate::lower::view::view_method_name(stem);
            (!stem.starts_with('_')).then(|| (format!("{dir}/{stem}"), (crate::naming::camelize_path(&snake_case(dir)), method)))
        })
        .collect()
}

fn own_methods(app: &App) -> crate::det::HashSet<Symbol> {
    let models = app.models.iter().flat_map(|m| m.methods()).map(|m| m.name.clone());
    models.chain(app.library_classes.iter().flat_map(|c| c.methods()).map(|m| m.name.clone())).collect()
}

fn defines_render(app: &App) -> bool {
    let own = |m: &crate::dialect::MethodDef| m.name.as_str() == "render" && m.receiver == MethodReceiver::Class;
    app.library_classes.iter().filter(|c| c.name.0.as_str().ends_with("Controller")).flat_map(|c| c.methods()).any(own)
        || app.controllers.iter().flat_map(|c| &c.body).any(|item| matches!(item, ControllerBodyItem::ClassMethod { method, .. } if own(method)))
}

fn mentions_broadcast(app: &App) -> bool {
    fn within(e: &Expr) -> bool {
        if let ExprNode::Send { method, .. } = &*e.node
            && (Call::named(method.as_str()).is_some() || super::suppress::names(method.as_str()))
        {
            return true;
        }
        let mut found = false;
        e.node.for_each_child(&mut |c| found = found || within(c));
        found
    }
    app.models.iter().flat_map(|m| m.methods()).any(|m| within(&m.body))
        || app.library_classes.iter().flat_map(|c| c.methods()).any(|m| within(&m.body))
        || app.controllers.iter().flat_map(|c| c.actions()).any(|a| within(&a.body))
        || app.test_modules.iter().flat_map(|m| &m.tests).any(|t| within(&t.body))
}

/// A method of `Turbo::Broadcastable`, read off its name.
struct Call {
    action: &'static str,
    /// `_to`: the arguments name the stream, which is the record itself otherwise.
    to: bool,
    later: bool,
}

impl Call {
    fn named(method: &str) -> Option<Call> {
        let rest = method.strip_prefix("broadcast_")?;
        let (rest, to) = rest.strip_suffix("_to").map_or((rest, false), |r| (r, true));
        let (rest, later) = rest.strip_suffix("_later").map_or((rest, false), |r| (r, true));
        let action = ["replace", "update", "append", "prepend", "before", "after", "remove", "action", "render", "refresh"]
            .into_iter()
            .find(|a| *a == rest)?;
        // turbo-rails has no such methods.
        if (later && matches!(action, "before" | "after" | "remove")) || (!to && matches!(action, "before" | "after")) {
            return None;
        }
        Some(Call { action, to, later })
    }
}

impl<'a> Records<'a> {
    fn rewrite(&self, e: &mut Expr, owner: Option<&Kind>) {
        if let Some(written) = self.call(e, owner).or_else(|| self.channel(e)).or_else(|| self.rendered(e)) {
            *e = written;
            return;
        }
        e.node.for_each_child_mut(&mut |c| self.rewrite(c, owner));
    }

    /// A call left as it was that the emitted-method check passes by: on a receiver of no known type, or in a class that is
    /// no record, on itself.
    fn report(&self, e: &Expr, owner: Option<&Kind>, left: &mut Vec<Diagnostic>) {
        let itself = |recv: &Option<Expr>| recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef));
        if let ExprNode::Send { recv, method, .. } = &*e.node
            && itself(recv)
            && Call::named(method.as_str()).is_some()
            && let Some(owner) = owner.filter(|o| o.rowless && !o.defines(method.as_str()))
        {
            let why = if owner.named { "its arguments are not known until it runs" } else { "the class has no `model_name`, which Rails asks it for" };
            left.push(Diagnostic::unsupported(
                e.span,
                Some(Symbol::from("spinel")),
                "broadcast",
                format!("`{method}` of `{}` is not written out: {why}", owner.name),
            ));
        }
        if let ExprNode::Send { recv: Some(recv), method, .. } = &*e.node
            && Call::named(method.as_str()).is_some()
            && !self.own.contains(method)
            && !matches!(&*recv.node, ExprNode::Const { .. } | ExprNode::SelfRef)
            && untyped(recv)
        {
            left.push(Diagnostic::unsupported(
                e.span,
                Some(Symbol::from("spinel")),
                "broadcast",
                format!("`{method}` is asked of a value whose class is not known here, and is written out only for a model's record"),
            ));
        }
        e.node.for_each_child(&mut |c| self.report(c, owner, left));
    }

    /// The model a receiver of no known type is named after, which the call then checks as it runs.
    fn named_after(&self, e: &Expr) -> Option<&Kind<'a>> {
        let name = match &*e.node {
            ExprNode::Var { name, .. } | ExprNode::Ivar { name } if untyped(e) => name,
            _ => return None,
        };
        self.models.values().find(|m| !m.name.contains("::") && snake_case(m.name) == name.as_str())
    }

    fn model_of(&self, e: &Expr) -> Option<&Kind<'a>> {
        match e.ty.as_ref()?.peel_nilable() {
            Ty::Class { id, .. } => self.models.get(id.0.as_str().trim_start_matches("::")),
            _ => None,
        }
    }

    fn call(&self, e: &Expr, owner: Option<&Kind>) -> Option<Expr> {
        let ExprNode::Send { recv, method, args, block: None, .. } = &*e.node else { return None };
        let call = Call::named(method.as_str())?;
        let span = e.span;
        if let Some(sent) = self.where_a_stream_is_named(e, &call, owner) {
            return Some(sent);
        }
        if let Some(recv) = recv
            && !self.own.contains(method)
            && let Some(model) = self.named_after(recv)
        {
            let class = Ty::Class { id: ClassId(Symbol::from(model.name)), args: Vec::new().into() };
            let mut known = recv.clone();
            known.ty = Some(class);
            let mut typed = e.clone();
            // Every read of the name in the call is of the same record.
            retype(&mut typed, &known);
            let then_branch = self.call(&typed, owner)?;
            let mut cond = send(recv.clone(), "is_a?", vec![Expr::new(span, ExprNode::Const { path: vec![Symbol::from(model.name)] })], span);
            cond.ty = Some(Ty::Bool);
            let raised = no_method(&format!("undefined method '{method}' for a value that is no {}", model.name), span);
            let mut checked = Expr::new(span, ExprNode::If { cond, then_branch, else_branch: raised });
            checked.ty = Some(Ty::Nil);
            return Some(checked);
        }
        let (model, record) = match recv {
            Some(recv) if matches!(&*recv.node, ExprNode::SelfRef) => (owner?, recv.clone()),
            Some(recv) => (self.model_of(recv)?, recv.clone()),
            None => (owner?, Expr::new(span, ExprNode::SelfRef)),
        };
        // Not over the app's own method of the name.
        if model.defines(method.as_str()) {
            return None;
        }
        // Not a row whose class only its `type` column tells: the partial and the names follow that class.
        if model.by_type {
            return None;
        }
        // Nor a class with no `model_name`: Rails raises NameError.
        if !model.named && call.action != "refresh" {
            return None;
        }
        // Asked first where it may be nil: the call written out may not read it, and Ruby raises before the call is made.
        let may_be_nil = matches!(&*record.node, ExprNode::Ivar { .. }) || !matches!(&record.ty, Some(Ty::Class { .. }) | None);
        // Read once: a receiver may be a query.
        let (bind, record) = match &*record.node {
            ExprNode::SelfRef | ExprNode::Var { .. } | ExprNode::Ivar { .. } => (None, record),
            _ => {
                let name = Symbol::from(format!("bc_{}_{}", snake_case(demodulize(model.name)), span.end));
                let mut read = Expr::new(span, ExprNode::Var { id: VarId(0), name: name.clone() });
                read.ty = record.ty.clone();
                let mut bind = Expr::new(span, ExprNode::Assign { target: LValue::Var { id: VarId(0), name }, value: record.clone() });
                bind.ty = record.ty.clone();
                (Some(bind), read)
            }
        };
        let (positional, options) = options(args)?;
        let (positional, given_action) = match (call.action, call.to, positional) {
            ("action", false, [name]) => (&[][..], Some(name.clone())),
            (_, _, rest) => (rest, None),
        };
        if call.to == positional.is_empty() {
            return None;
        }
        let positional = flat(positional);
        // turbo-rails' `broadcast_render_later_to` alone names its stream with the blank parts in it.
        if call.later && call.action == "render" && positional.iter().any(|s| blank(s) || self.may_be_nil(s)) {
            return None;
        }
        // Blank parts are left out of the name, and a broadcast to nothing but those is none.
        let positional: Vec<Expr> = positional.into_iter().filter(|s| !blank(s)).collect();
        if call.to && positional.is_empty() {
            let mut nothing = Expr::new(span, ExprNode::Seq { exprs: bind.into_iter().chain([Expr::new(span, ExprNode::Lit { value: Literal::Nil })]).collect() });
            nothing.ty = Some(Ty::Nil);
            return Some(nothing);
        }
        let stream = if call.to {
            self.stream(&positional, owner)?
        } else {
            stream_name(&[named(model, &record)?])
        };
        let mut binds: Vec<Expr> = bind.into_iter().collect();
        if may_be_nil && recv.as_ref().is_some_and(|r| !matches!(&*r.node, ExprNode::SelfRef)) {
            let mut cond = read(&record, "nil?");
            cond.ty = Some(Ty::Bool);
            let raised = no_method(&format!("undefined method '{method}' for nil"), span);
            let nothing = Expr::new(span, ExprNode::Lit { value: Literal::Nil });
            binds.push(Expr::new(span, ExprNode::If { cond, then_branch: raised, else_branch: nothing }));
        }
        let mut written = self.written(&call, model, &record, stream, given_action, options, span)?;
        // A refresh asks for its own job.
        if call.later && call.action != "refresh" {
            // Not as the job runs: only the partial is rendered then, and what it is given is the call's.
            hoist(&mut written, &mut binds);
            written = later(call.action, written, span);
        }
        written = super::suppress::unless_suppressed(written, &ClassId(Symbol::from(model.name)), model.suppressed, model.by_type, Some(&record));
        if binds.is_empty() {
            return Some(written);
        }
        binds.push(written);
        let mut all = Expr::new(span, ExprNode::Seq { exprs: binds });
        all.ty = Some(Ty::Nil);
        Some(all)
    }

    #[allow(clippy::too_many_arguments)]
    fn written(
        &self, call: &Call, model: &Kind, record: &Expr, stream: Expr, given_action: Option<Expr>, mut options: Vec<(Symbol, Expr)>, span: Span,
    ) -> Option<Expr> {
        let mut take = |name: &str| options.iter().position(|(k, _)| k.as_str() == name).map(|i| options.remove(i).1);
        if call.action == "refresh" {
            return options.is_empty().then(|| {
                let method = if call.later { "broadcast_refresh_later_to" } else { "broadcast_refresh_to" };
                send(streams_channel(span), method, vec![stream], span)
            });
        }
        let (partial, locals, mut html) = (take("partial"), take("locals"), take("html"));
        if html.is_none() && partial.is_none() {
            html = match (take("render"), take("template")) {
                (Some(render), None) if matches!(&*render.node, ExprNode::Lit { value: Literal::Bool { value: false } }) => Some(lit_str("", span)),
                (None, Some(template)) if locals.is_none() => Some(self.page(&literal(&template)?, span)?),
                (None, None) => None,
                _ => return None,
            };
        }
        // Not dropped: Ruby works the locals out though the markup needs none.
        if html.is_some() && locals.is_some() {
            return None;
        }
        if call.action == "render" {
            let body = match html {
                Some(html) if partial.is_none() => text(html)?,
                Some(_) => return None,
                None => self.partial(model, record, partial, locals, true, span)?,
            };
            return options.is_empty().then(|| broadcasts("broadcast_raw", vec![("stream", stream), ("html", body)], span));
        }
        let action = match given_action.or_else(|| take("action")) {
            Some(name) if call.action == "action" => literal(&name)?,
            None if call.action != "action" => call.action.to_string(),
            _ => return None,
        };
        let mut attributes = take("attributes").map_or(Some(String::new()), |a| shared::element_attributes(&a, span))?;
        let target = match (take("target"), take("targets")) {
            (Some(target), None) => self.target(target, model, record, span)?,
            (None, Some(targets)) => {
                attributes.push_str(&format!(" targets=\"{}\"", crate::lower::view_to_library::html_escape_fold(&literal(&targets)?)));
                lit_str("", span)
            }
            (Some(_), Some(_)) => return None,
            (None, None) => match call.action {
                "replace" | "update" | "remove" => element_id(model, record, None, span)?,
                "append" | "prepend" | "action" => match model.methods.iter().find(|m| m.name.as_str() == "broadcast_target_default") {
                    None => lit_str(&model.plural(), span),
                    // The class's own, which turbo-rails asks for the list.
                    Some(own) if own.receiver == MethodReceiver::Class => {
                        let class = Expr::new(span, ExprNode::Const { path: model.name.split("::").map(Symbol::from).collect() });
                        self.target(Expr { ty: Some(Ty::Str), ..read(&class, "broadcast_target_default") }, model, record, span)?
                    }
                    Some(_) => return None,
                },
                _ => return None,
            },
        };
        let html = match html {
            _ if call.action == "remove" => (partial.is_none() && locals.is_none() && html.is_none()).then(|| lit_str("", span))?,
            Some(html) if partial.is_none() => text(html)?,
            Some(_) => return None,
            None => self.partial(model, record, partial, locals, false, span)?,
        };
        if !options.is_empty() {
            return None;
        }
        Some(sent(&action, stream, target, (action != "remove" || call.action == "action").then_some(html), &attributes, span))
    }

    /// The partial the call names, or the record's own, given the record under its model's name as turbo-rails gives it.
    fn partial(&self, model: &Kind, record: &Expr, partial: Option<Expr>, locals: Option<Expr>, stream: bool, span: Span) -> Option<Expr> {
        let name = model.name;
        let element = snake_case(demodulize(name));
        let path = match partial {
            Some(p) => match &*p.node {
                ExprNode::Lit { value: Literal::Str { value } } if value.contains('/') => value.clone(),
                _ => return None,
            },
            None if model.defines("to_partial_path") => written_path(model)?,
            None => {
                let mut dirs: Vec<String> = name.split("::").map(snake_case).collect();
                *dirs.last_mut()? = crate::naming::pluralize_snake(demodulize(name));
                format!("{}/{element}", dirs.join("/"))
            }
        };
        let mut given = match locals {
            None => Vec::new(),
            Some(l) => {
                let ExprNode::Hash { entries, .. } = &*l.node else { return None };
                entries.iter().map(|(k, v)| Some((key(k)?, v.clone()))).collect::<Option<Vec<_>>>()?
            }
        };
        if !given.iter().any(|(k, _)| k.as_str() == element) {
            given.push((Symbol::from(element.as_str()), record.clone()));
        }
        self.view(&path, given, stream, span)
    }

    /// `Turbo::StreamsChannel.broadcast_replace_to "s", target: "t", partial: "a/b", locals: { … }`: a partial a call names is
    /// one to compile in, and its streams and attributes are the call's to spell. One read only as it runs is the runtime's.
    fn channel(&self, e: &Expr) -> Option<Expr> {
        let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*e.node else { return None };
        let ExprNode::Const { path } = &*recv.node else { return None };
        if path.iter().map(|s| s.as_str().trim_start_matches("::")).filter(|s| !s.is_empty()).collect::<Vec<_>>() != ["Turbo", "StreamsChannel"] {
            return None;
        }
        let call = Call::named(method.as_str()).filter(|c| c.to && c.action != "refresh")?;
        let span = e.span;
        let (positional, mut options) = options(args)?;
        let mut take = |name: &str| options.iter().position(|(k, _)| k.as_str() == name).map(|i| options.remove(i).1);
        // `content:` is `html:` as it is given, which a call has one of.
        let html = match (take("partial"), take("html").or_else(|| take("content")), take("locals")) {
            (Some(partial), None, locals) => {
                let ExprNode::Lit { value: Literal::Str { value: path } } = &*partial.node else { return None };
                Some(self.view(path, locals_of(locals)?, call.action == "render", span)?)
            }
            (None, Some(html), None) => Some(match text(html.clone()) {
                Some(known) => known,
                None => Expr { ty: Some(Ty::Str), ..read(&html, "to_s") },
            }),
            (None, None, None) if call.action == "remove" => None,
            _ => return None,
        };
        let positional = flat(positional);
        if positional.is_empty() {
            return None;
        }
        let stream = self.stream(&positional, None)?;
        let mut written = if call.action == "render" {
            if !options.is_empty() {
                return None;
            }
            broadcasts("broadcast_raw", vec![("stream", stream), ("html", html?)], span)
        } else {
            let action = match take("action") {
                Some(name) if call.action == "action" => literal(&name)?,
                None if call.action != "action" => call.action.to_string(),
                _ => return None,
            };
            let mut attributes = take("attributes").map_or(Some(String::new()), |a| shared::element_attributes(&a, span))?;
            let target = match (take("target"), take("targets")) {
                (Some(target), None) => match literal(&target) {
                    Some(id) => lit_str(&crate::lower::view_to_library::html_escape_fold(&id), span),
                    None if matches!(&*target.node, ExprNode::StringInterp { .. }) || matches!(target.ty, Some(Ty::Str)) => escaped(target, span),
                    None => self.element(&target, span)?,
                },
                (None, Some(targets)) => {
                    attributes.push_str(&format!(" targets=\"{}\"", crate::lower::view_to_library::html_escape_fold(&literal(&targets)?)));
                    lit_str("", span)
                }
                _ => return None,
            };
            if !options.is_empty() {
                return None;
            }
            sent(&action, stream, target, html, &attributes, span)
        };
        if !call.later {
            return Some(written);
        }
        let mut binds = Vec::new();
        hoist(&mut written, &mut binds);
        binds.push(later(call.action, written, span));
        let mut all = Expr::new(span, ExprNode::Seq { exprs: binds });
        all.ty = Some(Ty::Nil);
        Some(all)
    }

    /// `ApplicationController.render(record)`: the record's own partial.
    fn rendered(&self, e: &Expr) -> Option<Expr> {
        let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*e.node else { return None };
        if self.own_render || method.as_str() != "render" || !matches!(&*recv.node, ExprNode::Const { path } if path.last().is_some_and(|s| s.as_str().ends_with("Controller"))) {
            return None;
        }
        if let [template, options] = args.as_slice()
            && let ExprNode::Lit { value: Literal::Str { value: path } } = &*template.node
            && let ExprNode::Hash { entries, .. } = &*options.node
            && matches!(entries.as_slice(), [(k, v)] if key(k).is_some_and(|k| k.as_str() == "layout") && matches!(&*v.node, ExprNode::Lit { value: Literal::Bool { value: false } }))
        {
            return self.page(path, e.span);
        }
        let [record] = args.as_slice() else { return None };
        if let ExprNode::Hash { entries, .. } = &*record.node {
            let mut options = entries.iter().map(|(k, v)| Some((key(k)?, v.clone()))).collect::<Option<Vec<_>>>()?;
            let mut take = |name: &str| options.iter().position(|(k, _)| k.as_str() == name).map(|i| options.remove(i).1);
            // `attributes:` is a broadcast's, which a render given the same Hash reads nothing of.
            let (partial, locals, _) = (take("partial")?, take("locals"), take("attributes"));
            let ExprNode::Lit { value: Literal::Str { value: path } } = &*partial.node else { return None };
            return if options.is_empty() { self.view(path, locals_of(locals)?, false, e.span) } else { None };
        }
        let model = self.model_of(record).or_else(|| self.named_after(record)).filter(|m| !m.by_type && m.named)?;
        self.partial(model, record, None, None, false, e.span)
    }

    /// A template with no layout around it.
    fn page(&self, path: &str, span: Span) -> Option<Expr> {
        let (module, method) = self.alone.get(path)?;
        let views = std::iter::once("Views").chain(module.split("::")).map(Symbol::from).collect();
        let mut page = send(Expr::new(span, ExprNode::Const { path: views }), method.as_str(), Vec::new(), span);
        page.ty = Some(Ty::Str);
        Some(shared::wrap_broadcast_render(page))
    }

    fn view(&self, path: &str, given: Vec<(Symbol, Expr)>, stream: bool, span: Span) -> Option<Expr> {
        let (dir, stem) = path.rsplit_once('/')?;
        let at = (crate::naming::camelize_path(&snake_case(dir)), stem.trim_start_matches('_').to_string());
        // Rails looks for a Turbo Stream template where the call renders the stream itself, and for HTML otherwise.
        let partials = if stream { &self.streams } else { &self.partials };
        // Not one that reads a controller's `@…`: there is no request here to answer it.
        let contract = partials.get(&at)?;
        if !contract.closure.is_empty() {
            return None;
        }
        let plain = |v: &Expr| {
            matches!(&*v.node, ExprNode::Lit { value } if !matches!(value, Literal::Nil)) || matches!(&*v.node, ExprNode::StringInterp { .. }) || matches!(v.ty, Some(Ty::Str | Ty::Sym | Ty::Int))
        };
        if given.iter().any(|(k, v)| k.as_str() == contract.record && plain(v)) {
            self.loose.borrow_mut().insert(at.clone());
        }
        let mut view = crate::lower::controller_to_library::rewrites::partial_view_call_with_record(path, &given, None, None, partials, None, span)?;
        if stream && let ExprNode::Send { method, .. } = &mut *view.node {
            *method = crate::lower::view::view_method_name_for(&at.1, "turbo_stream");
        }
        Some(shared::wrap_broadcast_render(view))
    }

    fn target(&self, value: Expr, model: &Kind, record: &Expr, span: Span) -> Option<Expr> {
        if let Some(text) = literal(&value) {
            return Some(lit_str(&crate::lower::view_to_library::html_escape_fold(&text), span));
        }
        if let ExprNode::Array { elements, .. } = &*value.node {
            let [of, prefix] = elements.as_slice() else { return None };
            let named = self.named_record(of, model, record)?;
            return element_id(named, of, Some(&literal(prefix)?), span);
        }
        if let Some(named) = self.named_record(&value, model, record) {
            return element_id(named, &value, None, span);
        }
        Some(escaped(text(value)?, span))
    }

    /// The element a record names, or a record and a prefix: not one that may be nil, for which turbo-rails writes no target.
    fn element(&self, target: &Expr, span: Span) -> Option<Expr> {
        let (of, prefix) = match &*target.node {
            ExprNode::Array { elements, .. } => match elements.as_slice() {
                [of] => (of, None),
                [of, prefix] => (of, Some(literal(prefix)?)),
                _ => return None,
            },
            _ => (target, None),
        };
        // One of no known type, by the model it is named after: another answers no id of an element, and Ruby raises.
        let model = self.model_of(of).filter(|_| matches!(of.ty, Some(Ty::Class { .. }))).or_else(|| self.named_after(of).filter(|m| !m.rowless))?;
        // A key may be text of the app's users.
        Some(escaped(element_id(model, of, prefix.as_deref(), span)?, span))
    }

    fn named_record<'m>(&'m self, e: &Expr, model: &'m Kind<'a>, record: &Expr) -> Option<&'m Kind<'a>> {
        if matches!((&*e.node, &*record.node), (ExprNode::SelfRef, ExprNode::SelfRef)) {
            return Some(model);
        }
        // Not one that may be nil: turbo-rails writes no target for it.
        self.model_of(e).filter(|_| matches!(e.ty, Some(Ty::Class { .. })))
    }

    /// A call whose one streamable may be blank (`broadcast_append_to article` with no article, or a column's text), for which
    /// turbo-rails sends nothing.
    fn where_a_stream_is_named(&self, e: &Expr, call: &Call, owner: Option<&Kind>) -> Option<Expr> {
        let ExprNode::Send { recv, args, .. } = &*e.node else { return None };
        if !call.to || call.later && call.action == "render" || !recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef)) {
            return None;
        }
        let (positional, _) = options(args)?;
        let [only] = flat(positional).try_into().ok()?;
        let only: Expr = only;
        let span = only.span;
        let (missing, sure) = if self.may_be_nil(&only) {
            let Some(class) = only.ty.as_ref().map(|t| t.peel_nilable().clone()) else { return None };
            (read(&only, "nil?"), Expr { ty: Some(class), ..only })
        } else if matches!(&*only.node, ExprNode::Send { .. } | ExprNode::Ivar { .. }) && matches!(only.ty.as_ref().map(Ty::peel_nilable), Some(Ty::Str)) {
            let text = Expr { ty: Some(Ty::Str), ..Expr::new(span, ExprNode::StringInterp { parts: vec![InterpPart::Expr { expr: only.clone() }] }) };
            let bare = Expr { ty: Some(Ty::Str), ..read(&text, "strip") };
            (read(&bare, "empty?"), Expr { ty: Some(Ty::Str), ..Expr::new(span, ExprNode::Cast { value: only, target_ty: Ty::Str }) })
        } else {
            return None;
        };
        let mut named = e.clone();
        if let ExprNode::Send { args, .. } = &mut *named.node {
            args.splice(..positional.len(), [sure]);
        }
        let sent = self.call(&named, owner)?;
        let cond = Expr { ty: Some(Ty::Bool), ..missing };
        let nothing = Expr { ty: Some(Ty::Nil), ..Expr::new(e.span, ExprNode::Lit { value: Literal::Nil }) };
        Some(Expr { ty: Some(Ty::Nil), ..Expr::new(e.span, ExprNode::If { cond, then_branch: nothing, else_branch: sent }) })
    }

    /// A record of the owner's that a `belongs_to` may not have.
    fn may_be_nil(&self, e: &Expr) -> bool {
        matches!(&*e.node, ExprNode::Send { recv: Some(r), args, block: None, .. } if args.is_empty() && matches!(&*r.node, ExprNode::SelfRef))
            && matches!(e.ty, Some(Ty::Union { .. }))
            && self.model_of(e).is_some_and(|m| !m.rowless)
    }

    /// The stream's name. turbo-rails leaves a blank part out, with its `:`, so one that may be nil brings its own.
    fn stream(&self, parts: &[Expr], owner: Option<&Kind>) -> Option<Expr> {
        let may_be_nil = |e: &Expr| self.may_be_nil(e);
        let Some(sure) = parts.iter().position(|e| !may_be_nil(e)).filter(|_| parts.iter().any(may_be_nil)) else {
            return Some(stream_name(&parts.iter().map(|s| self.streamable(s, owner)).collect::<Option<Vec<_>>>()?));
        };
        let mut name = Vec::new();
        let colon = || InterpPart::Text { value: ":".to_string() };
        for (i, part) in parts.iter().enumerate() {
            let before = i < sure;
            if !may_be_nil(part) {
                if i > sure {
                    name.push(colon());
                }
                name.push(InterpPart::Expr { expr: stream_name(&[self.streamable(part, owner)?]) });
                continue;
            }
            let id = InterpPart::Expr { expr: read(part, "to_gid_param") };
            let text = if before { vec![id, colon()] } else { vec![colon(), id] };
            let mut cond = read(part, "nil?");
            cond.ty = Some(Ty::Bool);
            let named = Expr { ty: Some(Ty::Str), ..Expr::new(part.span, ExprNode::StringInterp { parts: text }) };
            let mut either = Expr::new(part.span, ExprNode::If { cond, then_branch: lit_str("", part.span), else_branch: named });
            either.ty = Some(Ty::Str);
            name.push(InterpPart::Expr { expr: either });
        }
        Some(Expr { ty: Some(Ty::Str), ..Expr::new(parts[0].span, ExprNode::StringInterp { parts: name }) })
    }

    fn streamable(&self, e: &Expr, owner: Option<&Kind>) -> Option<Streamable> {
        if let Some(text) = literal(e) {
            // Not a blank one, which turbo-rails leaves out of the name.
            return (!text.trim().is_empty()).then_some(Streamable::Literal(text));
        }
        if matches!(&*e.node, ExprNode::SelfRef) {
            return named(owner?, e);
        }
        if let Some(Ty::Class { .. }) = &e.ty
            && let Some(model) = self.model_of(e)
        {
            return named(model, e);
        }
        // One of no known type, by the model it is named after: another's answers no `to_gid_param`, and Ruby raises.
        if let Some(model) = self.named_after(e).filter(|m| !m.rowless) {
            return named(model, e);
        }
        if let (ExprNode::Send { recv: None, method, args, block: None, .. }, Some(owner)) = (&*e.node, owner)
            && args.is_empty()
            && owner.belongs_to.contains(&method)
        {
            return Some(Streamable::Record { record: e.clone() });
        }
        match &*e.node {
            // Text `where_a_stream_is_named` asks about first.
            ExprNode::Cast { target_ty: Ty::Str, .. } => Some(Streamable::Text { value: e.clone() }),
            // Text of its own, so never blank.
            ExprNode::StringInterp { parts } if parts.iter().any(|p| matches!(p, InterpPart::Text { value } if !value.trim().is_empty())) => {
                Some(Streamable::Text { value: e.clone() })
            }
            _ => None,
        }
    }
}

fn read(record: &Expr, method: &str) -> Expr {
    Expr::new(
        record.span,
        ExprNode::Send { recv: Some(record.clone()), method: Symbol::from(method), args: Vec::new(), block: None, parenthesized: false },
    )
}

/// `record.to_gid_param || record.to_param`, as turbo-rails names a stream.
fn named(model: &Kind, record: &Expr) -> Option<Streamable> {
    if !model.rowless {
        return Some(Streamable::Record { record: record.clone() });
    }
    // Not `ActiveModel::Conversion`'s own, which has none until `persisted?` is the app's too.
    model.defines("to_param").then(|| Streamable::Text { value: read(record, "to_param") })
}

fn element_id(model: &Kind, record: &Expr, prefix: Option<&str>, span: Span) -> Option<Expr> {
    if !model.rowless {
        let prefix = prefix.map(|p| Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: Symbol::from(p) } }));
        return Some(shared::runtime_dom_id(record.clone(), prefix, span));
    }
    // `ingest::active_model_conversion`'s, or the `id` a class that includes `ActiveModel::Model` is keyed by.
    let (key, none) = match model.defines("dom_key_text") {
        true => ("dom_key_text", "empty?"),
        false if model.defines("to_key") => return None,
        false => ("id", "nil?"),
    };
    let element = crate::naming::underscore(model.name).replace('/', "_");
    let mut keyed = Expr::new(
        span,
        ExprNode::StringInterp {
            parts: vec![
                InterpPart::Text { value: prefix.map_or(format!("{element}_"), |p| format!("{p}_{element}_")) },
                InterpPart::Expr { expr: read(record, key) },
            ],
        },
    );
    keyed.ty = Some(Ty::Str);
    let mut cond = read(&read(record, key), none);
    cond.ty = Some(Ty::Bool);
    let mut id = Expr::new(
        span,
        ExprNode::If { cond, then_branch: lit_str(&format!("{}_{element}", prefix.unwrap_or("new")), span), else_branch: keyed },
    );
    id.ty = Some(Ty::Str);
    Some(id)
}

/// The path a model's own `to_partial_path` writes out.
fn written_path(model: &Kind) -> Option<String> {
    let mut body = &model.methods.iter().find(|m| m.name.as_str() == "to_partial_path")?.body;
    while let ExprNode::Seq { exprs } = &*body.node {
        let [only] = exprs.as_slice() else { return None };
        body = only;
    }
    match &*body.node {
        ExprNode::Lit { value: Literal::Str { value } } if value.contains('/') => Some(value.clone()),
        _ => None,
    }
}

pub(crate) fn untyped(e: &Expr) -> bool {
    matches!(e.ty, None | Some(Ty::Untyped | Ty::Var { .. }))
}

fn retype(e: &mut Expr, known: &Expr) {
    let same = match (&*e.node, &*known.node) {
        (ExprNode::Var { name: a, .. }, ExprNode::Var { name: b, .. }) | (ExprNode::Ivar { name: a }, ExprNode::Ivar { name: b }) => a == b,
        _ => false,
    };
    if same {
        e.ty = known.ty.clone();
        return;
    }
    e.node.for_each_child_mut(&mut |c| retype(c, known));
}

/// The arguments before the options, and the options; `None` where a splat or a key that is no Symbol hides one.
fn options(args: &[Expr]) -> Option<(&[Expr], Vec<(Symbol, Expr)>)> {
    if args.iter().any(|a| matches!(&*a.node, ExprNode::Splat { .. })) {
        return None;
    }
    let Some((last, rest)) = args.split_last() else { return Some((args, Vec::new())) };
    let ExprNode::Hash { entries, kwargs: true } = &*last.node else { return Some((args, Vec::new())) };
    let options = entries.iter().map(|(k, v)| Some((key(k)?, v.clone()))).collect::<Option<Vec<_>>>()?;
    Some((rest, options))
}

fn blank(e: &Expr) -> bool {
    match &*e.node {
        ExprNode::Lit { value: Literal::Nil | Literal::Bool { value: false } } => true,
        ExprNode::Lit { value: Literal::Str { value } } => value.trim().is_empty(),
        _ => false,
    }
}

/// `[message, :special]` as a stream is `message, :special`: turbo-rails flattens what it is given.
fn flat(streamables: &[Expr]) -> Vec<Expr> {
    streamables
        .iter()
        .flat_map(|s| match &*s.node {
            ExprNode::Array { elements, .. } => flat(elements),
            _ => vec![s.clone()],
        })
        .collect()
}

fn no_method(message: &str, span: Span) -> Expr {
    let class = Expr::new(span, ExprNode::Const { path: vec![Symbol::from("NoMethodError")] });
    Expr::new(
        span,
        ExprNode::Send { recv: None, method: Symbol::from("raise"), args: vec![class, lit_str(message, span)], block: None, parenthesized: false },
    )
}

fn key(e: &Expr) -> Option<Symbol> {
    match &*e.node {
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value.clone()),
        _ => None,
    }
}

fn literal(e: &Expr) -> Option<String> {
    match &*e.node {
        ExprNode::Lit { value: Literal::Str { value } } => Some(value.clone()),
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value.as_str().to_string()),
        _ => None,
    }
}

/// `e` where it is known to be a String.
fn text(e: Expr) -> Option<Expr> {
    let known = matches!(&*e.node, ExprNode::Lit { value: Literal::Str { .. } } | ExprNode::StringInterp { .. }) || matches!(e.ty, Some(Ty::Str));
    known.then_some(e)
}

fn escaped(value: Expr, span: Span) -> Expr {
    let helpers = Expr::new(span, ExprNode::Const { path: vec![Symbol::from("ActionView"), Symbol::from("ViewHelpers")] });
    let mut escaped = send(helpers, "html_escape", vec![value], span);
    escaped.ty = Some(Ty::Str);
    escaped
}

fn lit_str(value: &str, span: Span) -> Expr {
    let mut e = Expr::new(span, ExprNode::Lit { value: Literal::Str { value: value.to_string() } });
    e.ty = Some(Ty::Str);
    e
}

/// The `Broadcasts` call that sends one action: by its own method where it has one, which a test's mock of the channel counts.
fn sent(action: &str, stream: Expr, target: Expr, html: Option<Expr>, attributes: &str, span: Span) -> Expr {
    let direct = matches!(action, "replace" | "update" | "append" | "prepend" | "remove");
    let mut entries = vec![("stream", stream), ("target", target)];
    if !direct {
        entries.insert(0, ("action", Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: Symbol::from(action) } })));
    }
    match html {
        _ if action == "remove" => {}
        Some(html) => entries.push(("html", html)),
        None => entries.push(("html", lit_str("", span))),
    }
    if !attributes.is_empty() {
        entries.push(("attributes", lit_str(attributes, span)));
    }
    broadcasts(if direct { action } else { "record" }, entries, span)
}

fn locals_of(locals: Option<Expr>) -> Option<Vec<(Symbol, Expr)>> {
    match locals.map(|l| *l.node) {
        None => Some(Vec::new()),
        Some(ExprNode::Hash { entries, .. }) => entries.into_iter().map(|(k, v)| Some((key(&k)?, v))).collect(),
        Some(_) => None,
    }
}

fn later(action: &str, body: Expr, span: Span) -> Expr {
    let job = if action == "render" { "Turbo::Streams::BroadcastJob" } else { "Turbo::Streams::ActionBroadcastJob" };
    let work = Expr::new(
        span,
        ExprNode::Lambda {
            params: Vec::new(),
            rest_param: None,
            extra_params: Vec::new(),
            block_param: None,
            block_locals: Vec::new(),
            body,
            block_style: crate::expr::BlockStyle::Brace,
        },
    );
    send(streams_channel(span), "_rh_later", vec![lit_str(job, span), work], span)
}

/// A test's `delegate :render, to: ApplicationController`: its calls ask the controller, and the method that passes anything on,
/// which a compiled tree has nothing to pass to, goes.
fn call_through(tests: &mut crate::dialect::TestModule) {
    let through: Vec<(Symbol, Expr)> = tests
        .helpers
        .iter()
        .filter_map(|h| {
            let ExprNode::Send { recv: Some(recv), method, args, .. } = &*h.body.node else { return None };
            let class = matches!(&*recv.node, ExprNode::Const { path } if path.last().is_some_and(|s| s.as_str().ends_with("Controller")));
            // Only one that passes on what it is given, whatever that is.
            let given = |e: &Expr| matches!(&*e.node, ExprNode::Var { name, .. } if h.params.iter().any(|p| p.name == *name));
            fn passes(e: &Expr, given: &dyn Fn(&Expr) -> bool) -> bool {
                match &*e.node {
                    ExprNode::Splat { value } | ExprNode::KeywordSplat { value } => given(value),
                    ExprNode::Hash { entries, kwargs: true } => entries.iter().all(|(k, _)| passes(k, given)),
                    ExprNode::ForwardArgs => true,
                    _ => given(e),
                }
            }
            let any = !h.params.is_empty() && h.params.iter().all(|p| p.rest) && !args.is_empty() && args.iter().all(|a| passes(a, &given));
            (class && any && *method == h.name && method.as_str() == "render").then(|| (h.name.clone(), recv.clone()))
        })
        .collect();
    if through.is_empty() {
        return;
    }
    fn ask(e: &mut Expr, through: &[(Symbol, Expr)]) {
        e.node.for_each_child_mut(&mut |c| ask(c, through));
        if let ExprNode::Send { recv: recv @ None, method, .. } = &mut *e.node
            && let Some((_, class)) = through.iter().find(|(name, _)| name == method)
        {
            *recv = Some(class.clone());
        }
    }
    tests.helpers.retain(|h| !through.iter().any(|(name, _)| *name == h.name));
    tests.setup.iter_mut().chain(tests.tests.iter_mut().map(|t| &mut t.body)).chain(tests.helpers.iter_mut().map(|h| &mut h.body)).for_each(|body| ask(body, &through));
}

/// `options = { partial: … }` of a test, put where `render(options)` and `**options` read it, which name the partial there. Only
/// one assigned once, of values that are the same wherever they are read.
fn inline_options(body: &mut Expr) {
    fn fixed(e: &Expr) -> bool {
        match &*e.node {
            ExprNode::Lit { .. } | ExprNode::Ivar { .. } => true,
            ExprNode::Hash { entries, .. } => entries.iter().all(|(k, v)| fixed(k) && fixed(v)),
            _ => false,
        }
    }
    fn collect(e: &Expr, found: &mut HashMap<Symbol, Option<Expr>>) {
        if let ExprNode::Assign { target: LValue::Var { name, .. }, value } = &*e.node {
            let literal = matches!(&*value.node, ExprNode::Hash { .. }) && fixed(value);
            let once = !found.contains_key(name);
            found.insert(name.clone(), (literal && once).then(|| value.clone()));
        }
        // One it is asked to change is not the Hash it was.
        if let ExprNode::Send { recv: Some(r), .. } = &*e.node
            && let ExprNode::Var { name, .. } = &*r.node
        {
            found.insert(name.clone(), None);
        }
        e.node.for_each_child(&mut |c| collect(c, found));
    }
    fn held<'a>(e: &Expr, found: &'a HashMap<Symbol, Option<Expr>>) -> Option<&'a Expr> {
        let ExprNode::Var { name, .. } = &*e.node else { return None };
        found.get(name)?.as_ref()
    }
    /// The pairs `value` holds: a Hash as it is written, the local, or one merged into another.
    fn pairs(value: &Expr, found: &HashMap<Symbol, Option<Expr>>) -> Option<Vec<(Expr, Expr)>> {
        match &*value.node {
            ExprNode::Hash { entries, .. } => Some(entries.clone()),
            ExprNode::Send { recv: Some(under), method, args, block: None, .. } if method.as_str() == "merge" => {
                let [over] = args.as_slice() else { return None };
                let over = pairs(over, found)?;
                let named = |k: &Expr| over.iter().any(|(o, _)| key(o).is_some() && key(o) == key(k));
                let mut all: Vec<(Expr, Expr)> = pairs(under, found)?.into_iter().filter(|(k, _)| !named(k)).collect();
                all.extend(over.iter().cloned());
                Some(all)
            }
            _ => pairs(held(value, found)?, found),
        }
    }
    fn put(e: &mut Expr, found: &HashMap<Symbol, Option<Expr>>) {
        e.node.for_each_child_mut(&mut |c| put(c, found));
        let ExprNode::Send { recv: Some(_), method, args, .. } = &mut *e.node else { return };
        if method.as_str() == "render"
            && let [only] = args.as_mut_slice()
            && let Some(hash) = held(only, found)
        {
            *only = hash.clone();
        }
        if !method.as_str().starts_with("broadcast_") {
            return;
        }
        let mut entries = Vec::new();
        let mut spread = false;
        for arg in args.iter() {
            match &*arg.node {
                ExprNode::KeywordSplat { value } => {
                    let Some(more) = pairs(value, found) else { return };
                    spread = true;
                    entries.extend(more);
                }
                ExprNode::Hash { entries: own, kwargs: true } => {
                    for (k, v) in own {
                        match &*k.node {
                            ExprNode::KeywordSplat { value } => {
                                let Some(more) = pairs(value, found) else { return };
                                spread = true;
                                entries.extend(more);
                            }
                            _ => entries.push((k.clone(), v.clone())),
                        }
                    }
                }
                // `target: "t", **options` as ingest writes it: the pairs, and the Hash merged into them.
                ExprNode::Send { method, .. } if method.as_str() == "merge" => {
                    let Some(more) = pairs(arg, found) else { return };
                    spread = true;
                    entries.extend(more);
                }
                _ => {}
            }
        }
        if spread {
            let span = args.last().map_or(e.span, |a| a.span);
            args.retain(|a| match &*a.node {
                ExprNode::KeywordSplat { .. } | ExprNode::Hash { kwargs: true, .. } => false,
                ExprNode::Send { method, .. } => method.as_str() != "merge",
                _ => true,
            });
            args.push(Expr::new(span, ExprNode::Hash { entries, kwargs: true }));
        }
    }
    fn writes(e: &Expr, out: &mut crate::det::HashSet<Symbol>) {
        if let ExprNode::Assign { target: LValue::Ivar { name }, .. } | ExprNode::OpAssign { target: LValue::Ivar { name }, .. } = &*e.node {
            out.insert(name.clone());
        }
        e.node.for_each_child(&mut |c| writes(c, out));
    }
    fn reads(e: &Expr, written: &crate::det::HashSet<Symbol>) -> bool {
        let mut found = matches!(&*e.node, ExprNode::Ivar { name } if written.contains(name));
        e.node.for_each_child(&mut |c| found = found || reads(c, written));
        found
    }
    let mut found = HashMap::default();
    collect(body, &mut found);
    let mut written = Default::default();
    writes(body, &mut written);
    // Read where the Hash was made, not where it is used: the test may have set it again.
    found.values_mut().filter(|h| h.as_ref().is_some_and(|h| reads(h, &written))).for_each(|h| *h = None);
    if found.values().any(Option::is_some) {
        put(body, &found);
    }
}

/// Moves what `call` is given out of it, each to a local bound before it, down to the arguments of the partial it renders.
fn hoist(call: &mut Expr, binds: &mut Vec<Expr>) {
    let rendering = |e: &Expr| matches!(&*e.node, ExprNode::Send { recv: Some(r), .. }
        if matches!(&*r.node, ExprNode::Const { path } if matches!(path.first().map(|s| s.as_str()), Some("Views")) || path.last().is_some_and(|s| s.as_str() == "ViewHelpers")))
        && !matches!(&*e.node, ExprNode::Send { method, .. } if matches!(method.as_str(), "dom_id" | "html_escape"));
    let ExprNode::Send { args, .. } = &mut *call.node else { return };
    for arg in args {
        if let ExprNode::Hash { entries, kwargs: true } = &mut *arg.node {
            for (_, value) in entries {
                hoist_value(value, &rendering, binds);
            }
        } else {
            hoist_value(arg, &rendering, binds);
        }
    }
}

fn hoist_value(value: &mut Expr, rendering: &dyn Fn(&Expr) -> bool, binds: &mut Vec<Expr>) {
    if let ExprNode::Cast { value: inner, .. } = &mut *value.node {
        return hoist_value(inner, rendering, binds);
    }
    if rendering(value) {
        return hoist(value, binds);
    }
    if matches!(&*value.node, ExprNode::Lit { .. } | ExprNode::SelfRef) {
        return;
    }
    let name = Symbol::from(format!("bc_given_{}_{}", value.span.end, binds.len()));
    let mut read = Expr::new(value.span, ExprNode::Var { id: VarId(0), name: name.clone() });
    read.ty = value.ty.clone();
    let given = std::mem::replace(value, read);
    let ty = given.ty.clone();
    let mut bind = Expr::new(given.span, ExprNode::Assign { target: LValue::Var { id: VarId(0), name }, value: given });
    bind.ty = ty;
    binds.push(bind);
}

fn streams_channel(span: Span) -> Expr {
    Expr::new(span, ExprNode::Const { path: vec![Symbol::from("Turbo"), Symbol::from("StreamsChannel")] })
}

fn send(recv: Expr, method: &str, args: Vec<Expr>, span: Span) -> Expr {
    let mut e = Expr::new(span, ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block: None, parenthesized: true });
    e.ty = Some(Ty::Nil);
    e
}

fn broadcasts(method: &str, entries: Vec<(&str, Expr)>, span: Span) -> Expr {
    let entries = entries
        .into_iter()
        .map(|(k, v)| (Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: Symbol::from(k) } }), v))
        .collect();
    let options = Expr::new(span, ExprNode::Hash { entries, kwargs: true });
    send(Expr::new(span, ExprNode::Const { path: vec![Symbol::from("Broadcasts")] }), method, vec![options], span)
}
