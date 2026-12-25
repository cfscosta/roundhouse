//! `form_with(model: x) do |f| … render "x/fields", form: f … end`: a partial
//! handed the builder alone reads the form's record through it, which the
//! partial lowering (`lower::view_to_library::partial_form_bindings`) binds
//! from a local holding the record. Such a render gains that local,
//! `__<local>_object: f.object`, so the partial is bound as one handed the
//! record is; Rails passes no such local, and the partial reads nothing
//! else of it. A strict-locals partial declares it first, the position its
//! lowering reads the record from.
//!
//! A `fields_for` builder's names are known only when it runs
//! (`owner[things_attributes][0]`), so its render hands them too, as
//! `__<local>_name: ff.object_name`, and so does every form's render of the
//! same partial. Not where the partial does with the builder what only
//! Rails' object answers: that one is still handed the object.

use crate::App;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;
use crate::span::Span;

pub(super) fn add(app: &mut App) {
    let (named, object_only) = named_partials(app);
    let indexed = indexed_partials(app, &named);
    let mut added: Vec<(String, Symbol)> = Vec::new();
    for view in &mut app.views {
        let own_dir = view.name.as_str().rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
        let mut found = Vec::new();
        let scope = Scope { own_dir: &own_dir, named: &named, object_only: &object_only, indexed: &indexed };
        scopes(&mut view.body, &scope, &mut found);
        // A partial's own builder is a local: what it forwards is bound from the partial's caller.
        if let Some((_, base)) = view.name.as_str().rsplit_once('/').filter(|(_, b)| b.starts_with('_')) {
            let own = format!("{own_dir}/{base}");
            for (_, local) in named.iter().filter(|(name, _)| *name == own) {
                renders(&mut view.body, local, None, &scope, true, &mut found);
            }
        }
        for (path, local) in found {
            let (dir, base) = match path.rsplit_once('/') {
                Some((d, b)) => (d.to_string(), b.to_string()),
                None => (own_dir.clone(), path),
            };
            added.push((format!("{dir}/_{base}"), local));
        }
    }
    for (name, local) in added {
        for view in app.views.iter_mut().filter(|v| v.name.as_str() == name) {
            if let Some(locals) = &mut view.strict_locals
                && !locals.iter().any(|p| p.name == local)
            {
                if !local.as_str().ends_with("_object") {
                    locals.push(crate::dialect::Param::keyword(local.clone(), Some(Expr::new(Span::synthetic(), ExprNode::Lit { value: Literal::Nil }))));
                } else {
                    locals.insert(0, crate::dialect::Param::positional(local.clone()));
                }
            }
        }
    }
}

struct Scope<'a> {
    own_dir: &'a str,
    /// The partials handed a builder's names, with the local the builder comes in.
    named: &'a [(String, Symbol)],
    /// Those a `fields_for` or a form with a builder of its own hands the object, which every other render then hands too.
    object_only: &'a [String],
    /// Those of them that read its `index`, or hand it on to one that does.
    indexed: &'a [String],
}

fn partial_name(path: &str, own_dir: &str) -> String {
    let (dir, base) = path.rsplit_once('/').unwrap_or((own_dir, path));
    format!("{dir}/_{base}")
}

/// `render "x", a: b` or `render partial: "x", locals: { a: b }`: the path and the locals.
fn render_call(e: &Expr) -> Option<(&str, &[(Expr, Expr)])> {
    let ExprNode::Send { recv: None, method, args, .. } = &*e.node else { return None };
    if method.as_str() != "render" {
        return None;
    }
    let key = |k: &Expr, name: &str| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == name);
    match args.as_slice() {
        [first] => {
            let ExprNode::Hash { entries, kwargs: true } = &*first.node else { return None };
            let path = entries.iter().find(|(k, _)| key(k, "partial"))?;
            let locals = entries.iter().find(|(k, _)| key(k, "locals"))?;
            match (&*path.1.node, &*locals.1.node) {
                (ExprNode::Lit { value: Literal::Str { value } }, ExprNode::Hash { entries, .. }) => Some((value, entries)),
                _ => None,
            }
        }
        [path, locals] => match (&*path.node, &*locals.node) {
            (ExprNode::Lit { value: Literal::Str { value } }, ExprNode::Hash { entries, kwargs: true }) => Some((value, entries)),
            _ => None,
        },
        _ => None,
    }
}

fn reads(e: &Expr, name: &Symbol) -> bool {
    match &*e.node {
        ExprNode::Var { name: n, .. } => n == name,
        ExprNode::Send { recv: None, method, args, block: None, .. } => args.is_empty() && method == name,
        _ => false,
    }
}

/// `local_assigns[:f]`, or a method of it given the name.
fn asks_local_assigns(e: &Expr, name: &Symbol) -> bool {
    matches!(&*e.node, ExprNode::Send { recv: Some(recv), args, .. }
        if reads(recv, &Symbol::from("local_assigns"))
            && args.iter().any(|a| match &*a.node {
                ExprNode::Lit { value: Literal::Sym { value } } => value == name,
                ExprNode::Lit { value: Literal::Str { value } } => value == name.as_str(),
                _ => false,
            }))
}

fn mentions(e: &Expr, name: &Symbol) -> bool {
    let mut found = reads(e, name);
    e.node.for_each_child(&mut |c| found |= mentions(c, name));
    found
}

/// Whether a `form_with` chooses its builder: a nested builder is then that class's object, which its partials call.
fn own_builder(args: &[Expr]) -> bool {
    args.iter().any(|a| matches!(&*a.node, ExprNode::Hash { entries, .. } if entries.iter().any(|(k, _)| {
        matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "builder")
    })))
}

/// The builder's name and the block of a form or a `fields_for`, as `scopes` reads them.
fn builder_block(e: &Expr) -> Option<(&Symbol, &Expr)> {
    let ExprNode::Send { recv, method, block: Some(block), .. } = &*e.node else { return None };
    let known = match recv {
        None => matches!(method.as_str(), "form_with" | "form_for"),
        Some(_) => method.as_str() == "fields_for",
    };
    match &*block.node {
        ExprNode::Lambda { params, extra_params, body, .. } if known && extra_params.is_empty() => Some((params.first()?, body)),
        _ => None,
    }
}

fn indexed_partials(app: &App, named: &[(String, Symbol)]) -> Vec<String> {
    fn asks(e: &Expr, name: &Symbol, on: &dyn Fn(&str) -> bool) -> bool {
        if let ExprNode::Send { recv: Some(recv), method, .. } = &*e.node
            && method.as_str() == "index"
            && reads(recv, name)
        {
            return true;
        }
        if let Some((path, locals)) = render_call(e)
            && locals.iter().any(|(_, v)| reads(v, name))
            && on(path)
        {
            return true;
        }
        let mut found = false;
        e.node.for_each_child(&mut |c| found |= asks(c, name, on));
        found
    }
    let mut out: Vec<String> = Vec::new();
    loop {
        let before = out.len();
        for (name, local) in named.iter().filter(|(name, _)| !out.contains(name)).cloned().collect::<Vec<_>>() {
            let dir = name.rsplit_once('/').map(|(d, _)| d).unwrap_or_default();
            if app.views.iter().any(|v| v.name.as_str() == name && asks(&v.body, &local, &|path| out.contains(&partial_name(path, dir)))) {
                out.push(name);
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

/// The partials some `fields_for` hands its builder, and those they hand it on to, where the lowering answers all they ask;
/// and the names of the others.
fn named_partials(app: &App) -> (Vec<(String, Symbol)>, Vec<String>) {
    fn nested(e: &Expr, own_dir: &str, chosen: bool, accepted: &dyn Fn(&str) -> bool, out: &mut Vec<(String, Symbol)>, refused: &mut Vec<(String, Symbol)>) {
        let mut chosen = chosen;
        if let ExprNode::Send { recv: None, method, args, block, .. } = &*e.node
            && matches!(method.as_str(), "form_with" | "form_for")
            && own_builder(args)
        {
            chosen = true;
            // The partial it hands that builder itself is no other's to share.
            if let Some(ExprNode::Lambda { params, body, .. }) = block.as_ref().map(|b| &*b.node)
                && let Some(param) = params.first()
            {
                let mut on = Vec::new();
                handed(body, param, own_dir, &mut on);
                refused.extend(on);
            }
        }
        if let ExprNode::Send { recv: Some(_), method, args, block: Some(block), .. } = &*e.node
            && method.as_str() == "fields_for"
            && let ExprNode::Lambda { params, body, .. } = &*block.node
            && let Some(param) = params.first()
        {
            // No record behind it: Rails' nested builder holds nil, which only its object answers for.
            let recordless = match args.as_slice() {
                [name, ..] if args.len() == 1 || matches!(&*args[1].node, ExprNode::Hash { kwargs: true, .. }) => match &*name.node {
                    ExprNode::Lit { value: Literal::Sym { value } } => !accepted(value.as_str()),
                    _ => true,
                },
                // Rails' nested attributes answer for a nil one themselves; any other may be nil when it runs.
                [name, given, ..] => {
                    let nested = matches!(&*name.node, ExprNode::Lit { value: Literal::Sym { value } } if accepted(value.as_str()));
                    let built = matches!(&*given.node, ExprNode::Send { recv: Some(_), method, .. } if matches!(method.as_str(), "new" | "build"));
                    matches!(&*given.node, ExprNode::Lit { value: Literal::Nil }) || !(nested || built)
                }
                _ => true,
            };
            if chosen || recordless {
                let mut on = Vec::new();
                handed(body, param, own_dir, &mut on);
                refused.extend(on);
            } else {
                handed(body, param, own_dir, out);
            }
        }
        e.node.for_each_child(&mut |c| nested(c, own_dir, chosen, accepted, out, refused));
    }
    fn handed(e: &Expr, param: &Symbol, own_dir: &str, out: &mut Vec<(String, Symbol)>) {
        if matches!(&*e.node, ExprNode::Lambda { params, .. } if params.contains(param)) {
            return;
        }
        if let Some((path, locals)) = render_call(e)
            && let Some(local) = locals.iter().find_map(|(k, v)| match &*k.node {
                ExprNode::Lit { value: Literal::Sym { value } } if reads(v, param) => Some(value.clone()),
                _ => None,
            })
        {
            out.push((partial_name(path, own_dir), local));
        }
        e.node.for_each_child(&mut |c| handed(c, param, own_dir, out));
    }
    /// Whether all `e` does with the builder `name` is what the lowering writes out.
    fn followed(e: &Expr, name: &Symbol, renders_ok: &dyn Fn(&str, &Symbol) -> bool) -> bool {
        if reads(e, name) || asks_local_assigns(e, name) {
            return false;
        }
        if matches!(&*e.node, ExprNode::Lambda { params, .. } if params.contains(name)) {
            return true;
        }
        if let Some((path, locals)) = render_call(e) {
            return locals.iter().all(|(k, v)| match &*k.node {
                ExprNode::Lit { value: Literal::Sym { value } } if reads(v, name) => renders_ok(path, value),
                _ => followed(v, name, renders_ok),
            });
        }
        let mut ok = true;
        if let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &*e.node
            && reads(recv, name)
        {
            let known = matches!(method.as_str(), "object" | "object_name" | "index") || crate::lower::classify_form_builder_method(method.as_str()).is_some();
            return known && args.iter().chain(block).all(|c| followed(c, name, renders_ok));
        }
        e.node.for_each_child(&mut |c| ok &= followed(c, name, renders_ok));
        ok
    }
    let dir_of = |name: &str| name.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
    /// The partials a form with the stock builder hands that builder itself.
    fn top(e: &Expr, own_dir: &str, out: &mut Vec<(String, Symbol)>) {
        if let Some((param, body)) = builder_block(e)
            && matches!(&*e.node, ExprNode::Send { recv: None, args, .. } if !own_builder(args))
        {
            handed(body, param, own_dir, out);
        }
        e.node.for_each_child(&mut |c| top(c, own_dir, out));
    }
    /// Whether every render of `target` here hands it a builder in `known`, whose names can go along.
    fn sourced(e: &Expr, known: &[Symbol], own_dir: &str, target: &(String, Symbol)) -> bool {
        if let Some((path, locals)) = render_call(e)
            && partial_name(path, own_dir) == target.0
            && locals.iter().any(|(k, v)| {
                matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if *value == target.1) && !known.iter().any(|name| reads(v, name))
            })
        {
            return false;
        }
        if let Some((param, body)) = builder_block(e)
            && let ExprNode::Send { recv, args, .. } = &*e.node
        {
            let mut inner = known.to_vec();
            inner.push(param.clone());
            return recv.iter().chain(args).all(|c| sourced(c, known, own_dir, target)) && sourced(body, &inner, own_dir, target);
        }
        let shadowed: Vec<Symbol>;
        let known = match &*e.node {
            ExprNode::Lambda { params, .. } => {
                shadowed = known.iter().filter(|name| !params.contains(name)).cloned().collect();
                &shadowed
            }
            _ => known,
        };
        let mut ok = true;
        e.node.for_each_child(&mut |c| ok = ok && sourced(c, known, own_dir, target));
        ok
    }
    let mut found = Vec::new();
    let mut refused = Vec::new();
    let mut tops = Vec::new();
    let associations = crate::lower::view::nested_attribute_associations(app);
    let accepted = |name: &str| associations.keys().any(|(_, assoc)| assoc == name);
    for view in &app.views {
        nested(&view.body, &dir_of(view.name.as_str()), false, &accepted, &mut found, &mut refused);
        top(&view.body, &dir_of(view.name.as_str()), &mut tops);
    }
    if found.is_empty() {
        return (found, refused.into_iter().map(|(name, _)| name).collect());
    }
    let hands_on = |(name, local): &(String, Symbol)| {
        let mut on = Vec::new();
        for view in app.views.iter().filter(|v| v.name.as_str() == name) {
            handed(&view.body, local, &dir_of(name), &mut on);
        }
        on
    };
    let close = |list: &mut Vec<(String, Symbol)>| {
        let mut at = 0;
        while at < list.len() {
            for next in hands_on(&list[at]) {
                if !list.contains(&next) {
                    list.push(next);
                }
            }
            at += 1;
        }
    };
    close(&mut found);
    close(&mut tops);
    // A form's own partial that hands its builder on to one of these has to hand the names on with it.
    while let Some(at) = tops.iter().position(|t| !found.contains(t) && hands_on(t).iter().any(|on| found.contains(on))) {
        found.push(tops.swap_remove(at));
    }
    found.sort();
    found.dedup();
    let every: Vec<String> = found.iter().chain(&refused).map(|(name, _)| name.clone()).collect();
    // Not one handed under two names: it is bound under one.
    let several: Vec<String> = found.windows(2).filter(|w| w[0].0 == w[1].0).map(|w| w[0].0.clone()).collect();
    found.retain(|(name, _)| !several.contains(name) && !refused.iter().any(|(refused, _)| refused == name) && app.views.iter().any(|v| v.name.as_str() == *name));
    loop {
        let kept: Vec<(String, Symbol)> = found
            .iter()
            .filter(|(name, local)| {
                let dir = dir_of(name);
                let target = (name.clone(), local.clone());
                // Nor one some render cannot hand the names to: a partial not kept here holds the object alone.
                app.views.iter().all(|v| {
                    let known: Vec<Symbol> = found.iter().filter(|(n, _)| v.name.as_str() == n).map(|(_, l)| l.clone()).collect();
                    sourced(&v.body, &known, &dir_of(v.name.as_str()), &target)
                }) && app.views.iter().filter(|v| v.name.as_str() == *name).all(|v| {
                    // Nor one whose `locals:` declare a default that asks the builder: the builder is no parameter by then.
                    let defaults = v.strict_locals.iter().flatten().filter_map(|p| p.default.as_ref());
                    defaults.into_iter().all(|d| !mentions(d, local))
                        && followed(&v.body, local, &|path, as_local| found.contains(&(partial_name(path, &dir), as_local.clone())))
                })
            })
            .cloned()
            .collect();
        if kept.len() == found.len() {
            let object_only = every.into_iter().filter(|name| !kept.iter().any(|(kept, _)| kept == name)).collect();
            return (kept, object_only);
        }
        found = kept;
    }
}

fn scopes(e: &mut Expr, scope: &Scope<'_>, found: &mut Vec<(String, Symbol)>) {
    if let ExprNode::Send { recv: None, method, args, block: Some(block), .. } = &mut *e.node
        && matches!(method.as_str(), "form_with" | "form_for")
        && let ExprNode::Lambda { params, extra_params, body, .. } = &mut *block.node
        && extra_params.is_empty()
        && let Some(param) = params.first().cloned()
    {
        let model = args.iter().find_map(|a| match &*a.node {
            ExprNode::Hash { entries, .. } => entries.iter().find_map(|(k, v)| {
                // Not the Array itself: `model: [:mod, @story]` names the record `@story` behind a route namespace.
                let record = match &*v.node {
                    ExprNode::Array { elements, .. } => elements.last()?,
                    _ => v,
                };
                matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "model").then(|| simple_ref(record)).flatten()
            }),
            _ => None,
        });
        renders(body, &param, model.as_deref(), scope, false, found);
    }
    if let ExprNode::Send { recv: Some(_), method, block: Some(block), .. } = &mut *e.node
        && method.as_str() == "fields_for"
        && let ExprNode::Lambda { params, extra_params, body, .. } = &mut *block.node
        && extra_params.is_empty()
        && let Some(param) = params.first().cloned()
    {
        renders(body, &param, None, scope, true, found);
    }
    e.node.for_each_child_mut(&mut |c| scopes(c, scope, found));
}

fn simple_ref(e: &Expr) -> Option<String> {
    match &*e.node {
        ExprNode::Ivar { name } => Some(format!("@{}", name.as_str())),
        ExprNode::Var { name, .. } => Some(name.as_str().to_string()),
        ExprNode::Send { recv: None, method, args, block: None, .. } if args.is_empty() => Some(method.as_str().to_string()),
        _ => None,
    }
}

/// `nested`: a `fields_for`'s builder, or one a partial forwards, whose render gains its locals only where they are followed.
fn renders(e: &mut Expr, param: &Symbol, model: Option<&str>, scope: &Scope<'_>, nested: bool, found: &mut Vec<(String, Symbol)>) {
    // Not inside a block that binds the same name: its `f` is not the builder.
    if let ExprNode::Lambda { params, .. } = &*e.node
        && params.contains(param)
    {
        return;
    }
    e.node.for_each_child_mut(&mut |c| renders(c, param, model, scope, nested, found));
    let ExprNode::Send { recv: None, method, args, .. } = &mut *e.node else { return };
    if method.as_str() != "render" {
        return;
    }
    let is_param = |v: &Expr| reads(v, param);
    let (path, locals) = match args.as_mut_slice() {
        [first, ..] if matches!(&*first.node, ExprNode::Hash { kwargs: true, .. }) => {
            let ExprNode::Hash { entries, .. } = &mut *first.node else { return };
            let path = entries.iter().find_map(|(k, v)| match (&*k.node, &*v.node) {
                (ExprNode::Lit { value: Literal::Sym { value: key } }, ExprNode::Lit { value: Literal::Str { value } }) if matches!(key.as_str(), "partial" | "layout") => Some(value.clone()),
                _ => None,
            });
            let Some((_, v)) = entries.iter_mut().find(|(k, _)| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "locals")) else { return };
            let ExprNode::Hash { entries, .. } = &mut *v.node else { return };
            (path, entries)
        }
        [path, locals] => {
            let ExprNode::Lit { value: Literal::Str { value: path } } = &*path.node else { return };
            let path = Some(path.clone());
            let ExprNode::Hash { entries, kwargs: true } = &mut *locals.node else { return };
            (path, entries)
        }
        _ => return,
    };
    let Some(form_local) = locals.iter().find_map(|(k, v)| match &*k.node {
        ExprNode::Lit { value: Literal::Sym { value } } if is_param(v) => Some(value.clone()),
        _ => None,
    }) else {
        return;
    };
    // Not when a local is already the record (the form's `model:` or `f.object`): the binding reads that one.
    let is_record = |v: &Expr| {
        model.is_some_and(|m| simple_ref(v).as_deref() == Some(m))
            || matches!(&*v.node, ExprNode::Send { recv: Some(r), method, .. } if method.as_str() == "object" && is_param(r))
    };
    let has_record = locals.iter().any(|(_, v)| is_record(v));
    let with_names = path.as_ref().is_some_and(|p| scope.named.contains(&(partial_name(p, scope.own_dir), form_local.clone())));
    if nested && !with_names || path.as_ref().is_some_and(|p| scope.object_only.contains(&partial_name(p, scope.own_dir))) {
        return;
    }
    let span = Span::synthetic();
    let mut hand = |local: String, method: &str| {
        let local = Symbol::from(local);
        if locals.iter().any(|(k, _)| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if *value == local)) {
            return;
        }
        if let Some(path) = &path {
            found.push((path.clone(), local.clone()));
        }
        let key = Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: local } });
        let read = Expr::new(span, ExprNode::Var { id: crate::ident::VarId(0), name: param.clone() });
        let value = Expr::new(span, ExprNode::Send { recv: Some(read), method: Symbol::from(method), args: Vec::new(), block: None, parenthesized: false });
        locals.push((key, value));
    };
    if !has_record {
        hand(format!("__{}_object", form_local.as_str()), "object");
    }
    if with_names {
        hand(format!("__{}_name", form_local.as_str()), "object_name");
        if path.as_ref().is_some_and(|p| scope.indexed.contains(&partial_name(p, scope.own_dir))) {
            hand(format!("__{}_index", form_local.as_str()), "index");
        }
    }
}
