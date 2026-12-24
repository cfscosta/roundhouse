use crate::app::App;
use crate::det::{HashMap, HashSet};
use crate::dialect::{Model, View};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{Symbol, TyVar};
use crate::lower::jbuilder_to_library::jbuilder_partial_sites;
use crate::ty::Ty;

use super::body::union_of;
use super::parallel;
use super::render::is_partial_view_name;

pub(super) type Locals = HashMap<Symbol, HashMap<Symbol, Ty>>;

// Bounded: a partial rendering itself can grow a local's type without end (`Array[Array[…]]`).
const ROUNDS: usize = 16;

struct Site {
    locals: Vec<(Symbol, Ty)>,
    binds_any_name: bool,
}

pub(super) struct OutsideSites(HashMap<Symbol, Vec<Site>>);

pub(super) fn outside_sites(app: &App, rendered: &Locals) -> OutsideSites {
    let mut out: HashMap<Symbol, Vec<Site>> = HashMap::default();
    let text: HashSet<&Symbol> = app.views.iter().filter(|v| !v.jbuilder).map(|v| &v.name).collect();
    let partials: Vec<&Symbol> =
        app.views.iter().filter(|v| v.jbuilder && is_partial_view_name(&v.name)).map(|v| &v.name).collect();
    if partials.is_empty() {
        return OutsideSites(out);
    }
    for name in &partials {
        // Not where an ERB partial has the name too: a template's `render` picks that one.
        if let Some(locals) = rendered.get(*name).filter(|_| !text.contains(name)) {
            let locals = locals.iter().map(|(k, ty)| (k.clone(), ty.clone())).collect();
            out.entry((*name).clone()).or_default().push(Site { locals, binds_any_name: false });
        }
    }
    crate::lower::for_each_hook_body_ref(app, &mut |body| {
        visit_partial_options(body, &mut |path, options| {
            let named = |name: &Symbol| {
                let (dir, base) = name.as_str().rsplit_once('/').unwrap_or(("", name.as_str()));
                match path.rsplit_once('/') {
                    Some((d, b)) => d == dir && base.strip_prefix('_') == Some(b),
                    None => base.strip_prefix('_') == Some(path),
                }
            };
            for name in partials.iter().filter(|name| named(name)) {
                if text.contains(*name) && !option(options, "formats").is_some_and(may_name_json) {
                    continue;
                }
                let locals = match option(options, "locals") {
                    None => Some(Vec::new()),
                    Some(locals) => literal_locals(locals),
                };
                let binds_any_name = locals.is_none() || ["collection", "object", "as"].iter().any(|k| option(options, k).is_some());
                out.entry((*name).clone()).or_default().push(Site { locals: locals.unwrap_or_default(), binds_any_name });
            }
        });
    });
    OutsideSites(out)
}

fn visit_partial_options(e: &Expr, f: &mut impl FnMut(&str, &[(Expr, Expr)])) {
    if let ExprNode::Send { method, args, .. } = &*e.node
        && (method.as_str().starts_with("render") || method.as_str().starts_with("broadcast_"))
    {
        for arg in args {
            if let ExprNode::Hash { entries, .. } = &*arg.node
                && let Some(ExprNode::Lit { value: Literal::Str { value } }) = option(entries, "partial").map(|v| &*v.node)
            {
                f(value, entries);
            }
        }
    }
    e.node.for_each_child(&mut |c| visit_partial_options(c, f));
}

fn may_name_json(formats: &Expr) -> bool {
    match &*formats.node {
        ExprNode::Array { elements, .. } => elements.iter().any(may_name_json),
        ExprNode::Lit { value: Literal::Sym { value } } => value.as_str() == "json",
        ExprNode::Lit { value: Literal::Str { value } } => value == "json",
        _ => true,
    }
}

fn option<'a>(entries: &'a [(Expr, Expr)], key: &str) -> Option<&'a Expr> {
    entries.iter().find(|(k, _)| symbol_key(k).is_some_and(|s| s.as_str() == key)).map(|(_, v)| v)
}

fn symbol_key(key: &Expr) -> Option<&Symbol> {
    match &*key.node {
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value),
        _ => None,
    }
}

fn literal_locals(e: &Expr) -> Option<Vec<(Symbol, Ty)>> {
    let ExprNode::Hash { entries, .. } = &*e.node else { return None };
    entries.iter().map(|(k, v)| Some((symbol_key(k)?.clone(), v.ty.clone().unwrap_or(Ty::Untyped)))).collect()
}

pub(super) fn settle(
    views: &mut [View],
    models: &[Model],
    outside: &OutsideSites,
    untyped: &[Option<Expr>],
    retype: &(impl Fn(&mut View, &Locals) + Sync),
) {
    let mut seeds = Locals::default();
    let mut unknown: HashSet<(Symbol, Symbol)> = HashSet::default();
    // A missing type does not count at first: a nested render's local has none until its renderer is typed.
    let mut settled = false;
    for round in 0.. {
        let (mut next, untypable) = joined(views, models, outside);
        if settled {
            unknown.extend(untypable);
        }
        forget(&mut next, &unknown);
        let changed: Vec<(Symbol, Symbol)> = next
            .iter()
            .flat_map(|(partial, locals)| locals.iter().map(move |(name, ty)| (partial, name, ty)))
            .filter(|(partial, name, ty)| seeds.get(*partial).and_then(|l| l.get(*name)) != Some(*ty))
            .map(|(partial, name, _)| (partial.clone(), name.clone()))
            .collect();
        if changed.is_empty() {
            if settled {
                return;
            }
            settled = true;
            continue;
        }
        if round >= ROUNDS {
            unknown.extend(changed.iter().cloned());
            forget(&mut next, &unknown);
            settled = true;
        }
        let partials: HashSet<Symbol> = changed.into_iter().map(|(partial, _)| partial).collect();
        let mut work: Vec<(&mut View, &Expr)> = views
            .iter_mut()
            .zip(untyped)
            .filter(|(view, _)| view.jbuilder && partials.contains(&view.name))
            .filter_map(|(view, body)| Some((view, body.as_ref()?)))
            .collect();
        parallel::map(&mut work, |(view, body)| {
            view.body = body.clone();
            retype(view, &next)
        });
        seeds = next;
    }
}

// Not `Untyped`: `with_indifferent_access` on that is lowered even where the app defines the method.
fn no_type() -> Ty {
    Ty::Var { var: TyVar(0) }
}

fn forget(locals: &mut Locals, unknown: &HashSet<(Symbol, Symbol)>) {
    for (partial, name) in unknown {
        if let Some(ty) = locals.get_mut(partial).and_then(|l| l.get_mut(name)) {
            *ty = no_type();
        }
    }
}

fn joined(views: &[View], models: &[Model], outside: &OutsideSites) -> (Locals, Vec<(Symbol, Symbol)>) {
    let mut sites: HashMap<Symbol, Vec<Site>> = HashMap::default();
    for site in jbuilder_partial_sites(views, models).into_iter().flat_map(|(_, sites)| sites) {
        if let Some(partial) = site.target {
            sites.entry(partial).or_default().push(Site { locals: site.locals, binds_any_name: site.binds_any_name });
        }
    }
    let mut out = Locals::default();
    let mut unknown = Vec::new();
    for (partial, inside) in &sites {
        let all: Vec<&Site> = inside.iter().chain(outside.0.get(partial).into_iter().flatten()).collect();
        let entry = out.entry(partial.clone()).or_default();
        for name in all.iter().flat_map(|site| site.locals.iter().map(|(name, _)| name)) {
            if entry.contains_key(name) {
                continue;
            }
            let mut ty: Option<Ty> = None;
            for site in &all {
                let passed = match site.locals.iter().rev().find(|(n, _)| n == name) {
                    Some((_, passed)) => passed.clone(),
                    None if site.binds_any_name => Ty::Untyped,
                    // Not left out of the union: the lowered partial takes nil for it.
                    None => Ty::Nil,
                };
                // Not skipped as `render` does: the other callers' type would be wrong for this one.
                if passed.is_unknown() {
                    unknown.push((partial.clone(), name.clone()));
                } else {
                    ty = Some(match ty {
                        Some(known) => union_of(known, passed),
                        None => passed,
                    });
                }
            }
            entry.insert(name.clone(), ty.unwrap_or_else(no_type));
        }
    }
    (out, unknown)
}
