//! A partial whose form takes its record list from a local, `form_with model: model`, rendered with literal lists
//! (`render "settings/form", model: [:admin, @company]`), becomes one copy per shape of list its renders pass:
//!
//! ```erb
//! <%# settings/_form__rlist0, from `model: [:admin, @company]` %>
//! <%= form_with model: [:admin, model__1] do |f| %> …
//! ```
//!
//! Rails reads the scope Symbols and the record from the list at request time (`polymorphic_path`); the form
//! lowering reads them from a literal list, so each copy writes the list's Symbols in place and receives its other
//! elements as locals (`model__1`), which each render now passes. Renders whose lists have the same Symbols at the
//! same positions share a copy.
//!
//! Left as written, and reported by `analyze::diagnostics` as a form record list: a partial some render passes the
//! local as anything but a literal list, or does not pass it.

use crate::App;
use crate::dialect::{Param, View};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;

/// One element of a list as a copy writes it: the Symbol itself, or a local the render passes, named as the
/// render's element is (`@company` → `company`), which is how the form lowering reads its model.
#[derive(Clone, PartialEq)]
enum Slot {
    Sym(Symbol),
    Named(Symbol),
}
type Shape = Vec<Slot>;

pub(super) fn specialize(app: &mut App) {
    let partials: crate::det::HashMap<String, usize> = app
        .views
        .iter()
        .enumerate()
        .filter(|(_, v)| v.name.as_str().rsplit('/').next().is_some_and(|leaf| leaf.starts_with('_')))
        .map(|(i, v)| (v.name.as_str().to_string(), i))
        .collect();
    // (partial, local) → the shape of every render's list, or None once a render passes anything else.
    let mut targets: Vec<(String, Symbol)> = Vec::new();
    for (name, &i) in &partials {
        let mut locals = Vec::new();
        form_list_locals(&app.views[i].body, &mut locals);
        for local in locals {
            if !targets.iter().any(|(n, l)| n == name && *l == local) {
                targets.push((name.clone(), local));
            }
        }
    }
    targets.sort_by(|a, b| a.0.cmp(&b.0));
    for (partial, local) in targets {
        let mut shapes: Vec<Shape> = Vec::new();
        let mut ok = true;
        for view in &app.views {
            let dir = view.name.as_str().rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
            renders(&view.body, &dir, &partial, &local, &mut |list| match list {
                Some(shape) => {
                    if !shapes.contains(&shape) {
                        shapes.push(shape);
                    }
                }
                None => ok = false,
            });
        }
        if !ok || shapes.is_empty() {
            continue;
        }
        let Some(&original) = partials.get(&partial) else { continue };
        let mut copies = Vec::new();
        for (k, shape) in shapes.iter().enumerate() {
            let mut copy: View = app.views[original].clone();
            copy.name = Symbol::from(format!("{partial}__rlist{k}"));
            substitute(&mut copy.body, &local, shape);
            if let Some(locals) = &mut copy.strict_locals
                && let Some(at) = locals.iter().position(|p| p.name == local)
            {
                locals.remove(at);
                for slot in shape.iter().rev() {
                    if let Slot::Named(name) = slot
                        && !locals.iter().any(|p| &p.name == name)
                    {
                        locals.insert(at, Param::keyword(name.clone(), None));
                    }
                }
            }
            copies.push(copy);
        }
        for view in &mut app.views {
            let dir = view.name.as_str().rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
            redirect(&mut view.body, &dir, &partial, &local, &shapes);
        }
        app.yield_originals.insert(app.views[original].name.clone());
        app.views.extend(copies);
    }
}

/// The locals a `form_with model: x` / `form_for x` reads its record from.
fn form_list_locals(e: &Expr, out: &mut Vec<Symbol>) {
    if let ExprNode::Send { recv: None, method, args, .. } = &*e.node
        && matches!(method.as_str(), "form_with" | "form_for")
    {
        let model = if method.as_str() == "form_with" {
            args.iter().find_map(|a| match &*a.node {
                ExprNode::Hash { entries, .. } => entries
                    .iter()
                    .find_map(|(k, v)| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "model").then_some(v)),
                _ => None,
            })
        } else {
            args.first()
        };
        if let Some(name) = model.and_then(local_read) {
            out.push(name);
        }
    }
    e.node.for_each_child(&mut |c| form_list_locals(c, out));
}

/// `model` read as a partial local: a bare call, or a variable.
fn local_read(e: &Expr) -> Option<Symbol> {
    match &*e.node {
        ExprNode::Var { name, .. } => Some(name.clone()),
        ExprNode::Send { recv: None, method, args, block: None, .. } if args.is_empty() => Some(method.clone()),
        _ => None,
    }
}

/// The partial a `render` names (`dir/_base`), and its locals Hash entries.
fn render_target<'a>(args: &'a [Expr], dir: &str) -> Option<(String, &'a [(Expr, Expr)])> {
    let str_lit = |e: &Expr| match &*e.node {
        ExprNode::Lit { value: Literal::Str { value } } => Some(value.clone()),
        _ => None,
    };
    let (name, entries) = match args {
        [first, locals] if str_lit(first).is_some() => match &*locals.node {
            ExprNode::Hash { entries, .. } => (str_lit(first)?, entries.as_slice()),
            _ => return None,
        },
        _ => return None,
    };
    let (pdir, base) = name.rsplit_once('/').map(|(d, b)| (d.to_string(), b.to_string())).unwrap_or((dir.to_string(), name.clone()));
    Some((format!("{pdir}/_{base}"), entries))
}

fn local_entry<'a>(entries: &'a [(Expr, Expr)], local: &Symbol) -> Option<&'a Expr> {
    entries
        .iter()
        .find_map(|(k, v)| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value == local).then_some(v))
}

/// A literal list's shape, when each element is a Symbol or a named read (`@company`, `company`, `current_company`).
fn shape_of(list: &Expr) -> Option<Shape> {
    let ExprNode::Array { elements, .. } = &*list.node else { return None };
    elements
        .iter()
        .map(|e| match &*e.node {
            ExprNode::Lit { value: Literal::Sym { value } } => Some(Slot::Sym(value.clone())),
            ExprNode::Ivar { name } => Some(Slot::Named(Symbol::from(name.as_str().trim_start_matches('@')))),
            _ => local_read(e).map(Slot::Named),
        })
        .collect()
}

/// Each render of `partial` reports the shape of the list it passes `local`, or None for anything else.
fn renders(e: &Expr, dir: &str, partial: &str, local: &Symbol, seen: &mut dyn FnMut(Option<Shape>)) {
    if let ExprNode::Send { recv: None, method, args, .. } = &*e.node
        && method.as_str() == "render"
        && let Some((target, entries)) = render_target(args, dir)
        && target == partial
    {
        // Not when the render already passes a local of an element's name with another value.
        let list = local_entry(entries, local);
        let shape = list.and_then(shape_of).filter(|shape| {
            let ExprNode::Array { elements, .. } = &*list.expect("a list").node else { return false };
            shape.iter().zip(elements).all(|(slot, element)| match slot {
                Slot::Named(name) => local_entry(entries, name).is_none_or(|v| v.node == element.node),
                Slot::Sym(_) => true,
            })
        });
        seen(shape);
    }
    e.node.for_each_child(&mut |c| renders(c, dir, partial, local, seen));
}

/// Each render of `partial` renders the copy for its list's shape, passing the list's other elements.
fn redirect(e: &mut Expr, dir: &str, partial: &str, local: &Symbol, shapes: &[Shape]) {
    e.node.for_each_child_mut(&mut |c| redirect(c, dir, partial, local, shapes));
    let ExprNode::Send { recv: None, method, args, .. } = &mut *e.node else { return };
    if method.as_str() != "render" {
        return;
    }
    let Some((target, entries)) = render_target(args, dir) else { return };
    if target != partial {
        return;
    }
    let Some(list) = local_entry(entries, local).cloned() else { return };
    let (Some(shape), ExprNode::Array { elements, .. }) = (shape_of(&list), &*list.node) else { return };
    let Some(k) = shapes.iter().position(|s| *s == shape) else { return };
    let elements = elements.clone();
    let [path, locals] = args.as_mut_slice() else { return };
    if let ExprNode::Lit { value: Literal::Str { value } } = &mut *path.node {
        *value = format!("{value}__rlist{k}");
    }
    let ExprNode::Hash { entries, .. } = &mut *locals.node else { return };
    entries.retain(|(k, _)| !matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value == local));
    for (slot, element) in shape.iter().zip(elements) {
        if let Slot::Named(name) = slot
            && local_entry(entries, name).is_none()
        {
            let key = Expr::new(element.span, ExprNode::Lit { value: Literal::Sym { value: name.clone() } });
            entries.push((key, element));
        }
    }
}

/// `local` read as a list becomes the literal list of its shape: the Symbols in place, the rest as locals.
fn substitute(e: &mut Expr, local: &Symbol, shape: &Shape) {
    // Not inside a block that binds the same name.
    if let ExprNode::Lambda { params, .. } = &*e.node
        && params.contains(local)
    {
        return;
    }
    if local_read(e).as_ref() == Some(local) {
        let span = e.span;
        let read = |slot: &Slot| match slot {
            Slot::Sym(sym) => Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: sym.clone() } }),
            Slot::Named(name) => Expr::new(span, ExprNode::Send {
                recv: None,
                method: name.clone(),
                args: vec![],
                block: None,
                parenthesized: false,
            }),
        };
        // `model: [@article]` is Rails' `model: @article`.
        *e = match shape.as_slice() {
            [only @ Slot::Named(_)] => read(only),
            _ => Expr::new(span, ExprNode::Array { elements: shape.iter().map(read).collect(), style: crate::expr::ArrayStyle::Brackets }),
        };
        return;
    }
    e.node.for_each_child_mut(&mut |c| substitute(c, local, shape));
}
