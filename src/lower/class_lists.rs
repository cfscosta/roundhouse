//! A tag helper's `class:` Array → the String Rails' `build_tag_values` renders, for the targets outside the ruby
//! family, whose runtime can't walk an Array of unknown pieces.
//!
//! `["btn", x, active: on]` → `"btn#{" #{x}".rstrip}#{on ? " active" : ""}"`. Each piece carries its own leading
//! space, so a blank one leaves nothing, and each is read once. An Array of literals, or one led by a literal, is
//! left to `simplify_class_array`. A piece whose text the types don't settle is refused.

use crate::app::App;
use crate::build_target::BuildTarget;
use crate::diagnostic::Diagnostic;
use crate::expr::{BlockStyle, Expr, ExprNode, InterpPart, Literal};
use crate::ident::{Symbol, VarId};
use crate::span::Span;
use crate::ty::Ty;

pub(super) fn apply(app: &mut App, target: BuildTarget) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if !matches!(
        target,
        BuildTarget::Crystal
            | BuildTarget::Elixir
            | BuildTarget::Go
            | BuildTarget::Kotlin
            | BuildTarget::Python
            | BuildTarget::Rust
            | BuildTarget::Swift
            | BuildTarget::CSharp
            | BuildTarget::Typescript
            | BuildTarget::TypescriptWorker
    ) {
        return diags;
    }
    super::for_each_hook_body(app, &mut |body| rewrite(body, target, &mut diags));
    for view in &mut app.views {
        rewrite(&mut view.body, target, &mut diags);
    }
    diags
}

fn rewrite(e: &mut Expr, target: BuildTarget, diags: &mut Vec<Diagnostic>) {
    e.node.for_each_child_mut(&mut |c| rewrite(c, target, diags));
    let ExprNode::Send { recv, method, args, .. } = &mut *e.node else { return };
    if !renders_a_tag(recv.as_ref(), method.as_str()) {
        return;
    }
    for arg in args {
        rewrite_options(arg, target, diags);
    }
}

fn rewrite_options(options: &mut Expr, target: BuildTarget, diags: &mut Vec<Diagnostic>) {
    let ExprNode::Hash { entries, .. } = &mut *options.node else { return };
    for (key, value) in entries {
        match literal_text(key).as_deref() {
            Some("html" | "form") => rewrite_options(value, target, diags),
            Some("class" | "form_class") if needs_rewrite(value) => match whole(value) {
                Some(text) => *value = text,
                None => diags.push(Diagnostic::unsupported(
                    value.span,
                    Some(Symbol::from(target.as_str())),
                    "class_array",
                    "a `class:` Array holding a value, or a Hash key, that is not known to be text",
                )),
            },
            _ => {}
        }
    }
}

fn renders_a_tag(recv: Option<&Expr>, method: &str) -> bool {
    match recv.map(|r| &*r.node) {
        None => {
            matches!(
                method,
                "content_tag" | "tag" | "link_to" | "link_to_if" | "link_to_unless" | "link_to_unless_current" | "button_to"
                    | "mail_to" | "form_with" | "form_for" | "form_tag" | "image_tag" | "turbo_frame_tag"
            ) || method.strip_suffix("_tag").is_some_and(|field| crate::lower::view::classify_form_builder_method(field).is_some())
        }
        // `tag.div class: [...]`
        Some(ExprNode::Send { recv: None, method: tag, args, .. }) if tag.as_str() == "tag" && args.is_empty() => true,
        // `f.text_field :title, class: [...]`
        Some(ExprNode::Var { .. } | ExprNode::Send { recv: None, .. }) => {
            crate::lower::view::classify_form_builder_method(method).is_some()
        }
        _ => false,
    }
}

fn needs_rewrite(value: &Expr) -> bool {
    match &*value.node {
        ExprNode::Array { .. } => {
            let simplified = super::view_to_library::simplify_class_array(value);
            matches!(&*simplified.node, ExprNode::Send { method, .. } if method.as_str() == "class_names")
        }
        ExprNode::If { then_branch, else_branch, .. } => needs_rewrite(then_branch) || needs_rewrite(else_branch),
        _ => value.ty.as_ref().is_some_and(holds_array),
    }
}

fn holds_array(ty: &Ty) -> bool {
    match ty {
        Ty::Array { .. } => true,
        Ty::Union { variants } => variants.iter().any(holds_array),
        _ => false,
    }
}

fn whole(value: &Expr) -> Option<Expr> {
    match &*value.node {
        ExprNode::Array { .. } => {
            let mut parts = Vec::new();
            pieces(value, &mut parts)?;
            Some(assemble(parts))
        }
        ExprNode::If { cond, then_branch, else_branch } => {
            // Not only an arm that needs it: the other one, a literal Array, would be a list beside this one's text.
            let arm = |e: &Expr| if needs_rewrite(e) || matches!(&*e.node, ExprNode::Array { .. }) { whole(e) } else { Some(e.clone()) };
            let (then_branch, else_branch) = (arm(then_branch)?, arm(else_branch)?);
            let is_text = |e: &Expr| e.ty == Some(Ty::Str) || matches!(&*e.node, ExprNode::StringInterp { .. } | ExprNode::Lit { value: Literal::Str { .. } });
            let text = is_text(&then_branch) && is_text(&else_branch);
            let chosen = typed(
                value.span,
                ExprNode::If { cond: cond.clone(), then_branch, else_branch },
                value.ty.clone().filter(|t| !holds_array(t)).unwrap_or(Ty::Str),
            );
            // Not the bare conditional: Go has none that is an expression, but in an interpolation's part.
            Some(if text { typed(value.span, ExprNode::StringInterp { parts: vec![InterpPart::Expr { expr: chosen }] }, Ty::Str) } else { chosen })
        }
        // Not a nilable Array: Rails writes no attribute for nil, and `""` for an empty one.
        _ if matches!(value.ty, Some(Ty::Array { .. })) => Some(assemble(vec![InterpPart::Expr { expr: joined(value)? }])),
        _ => None,
    }
}

/// The parts of the class text, each token led by a space.
fn pieces(e: &Expr, out: &mut Vec<InterpPart>) -> Option<()> {
    match &*e.node {
        ExprNode::Array { elements, .. } => elements.iter().try_for_each(|x| pieces(x, out)),
        ExprNode::Lit { value: Literal::Nil | Literal::Bool { value: false } } => Some(()),
        ExprNode::Hash { entries, .. } => entries.iter().try_for_each(|(key, on)| {
            let token = match literal_text(key) {
                Some(text) if text.trim().is_empty() => return Some(()),
                Some(text) => str_lit(format!(" {text}")),
                None => spaced(key)?,
            };
            match &*on.node {
                ExprNode::Lit { value: Literal::Nil | Literal::Bool { value: false } } => {}
                _ => out.push(InterpPart::Expr { expr: when(on, token, str_lit(String::new())) }),
            }
            Some(())
        }),
        _ => {
            match literal_text(e) {
                Some(text) if text.trim().is_empty() => {}
                Some(text) => out.push(InterpPart::Text { value: format!(" {text}") }),
                None => out.push(InterpPart::Expr { expr: spaced(e)? }),
            }
            Some(())
        }
    }
}

/// `e` as `" text"`, or `""` when it is blank, nil or false.
fn spaced(e: &Expr) -> Option<Expr> {
    match &*e.node {
        ExprNode::Lit { value: Literal::Nil | Literal::Bool { value: false } } => Some(str_lit(String::new())),
        ExprNode::If { cond, then_branch, else_branch } => Some(when(cond, spaced(then_branch)?, spaced(else_branch)?)),
        // `on && "active"`
        ExprNode::BoolOp { op: crate::expr::BoolOpKind::And, left, right, .. } => {
            Some(when(left, spaced(right)?, str_lit(String::new())))
        }
        ExprNode::StringInterp { .. } => Some(spaced_text(e.clone())),
        _ => match literal_text(e) {
            Some(text) if text.trim().is_empty() => Some(str_lit(String::new())),
            Some(text) => Some(str_lit(format!(" {text}"))),
            None if matches!(e.ty, Some(Ty::Array { .. })) => joined(e),
            None if e.ty.as_ref().is_some_and(is_text) => {
                let text = if matches!(e.ty, Some(Ty::Str)) { e.clone() } else { send(e.clone(), "to_s", Vec::new(), None, Ty::Str) };
                Some(spaced_text(text))
            }
            None => None,
        },
    }
}

/// An Array of texts → every element spaced as [`spaced`] does.
fn joined(list: &Expr) -> Option<Expr> {
    let Some(Ty::Array { elem }) = &list.ty else { return None };
    if !is_text(elem) {
        return None;
    }
    let name = Symbol::from("class_piece");
    let piece = typed(list.span, ExprNode::Var { id: VarId(0), name: name.clone() }, (**elem).clone());
    let block = Expr::new(
        list.span,
        ExprNode::Lambda {
            params: vec![name],
            rest_param: None,
            extra_params: Vec::new(),
            block_param: None,
            block_locals: Vec::new(),
            body: spaced(&piece)?,
            block_style: BlockStyle::Brace,
        },
    );
    let texts = send(list.clone(), "map", Vec::new(), Some(block), Ty::Array { elem: std::sync::Arc::new(Ty::Str) });
    Some(send(texts, "join", vec![str_lit(String::new())], None, Ty::Str))
}

fn assemble(mut parts: Vec<InterpPart>) -> Expr {
    let literal_first = match parts.first_mut() {
        Some(InterpPart::Text { value }) => {
            value.remove(0);
            true
        }
        _ => false,
    };
    let text = typed(Span::synthetic(), ExprNode::StringInterp { parts }, Ty::Str);
    if literal_first { text } else { send(text, "lstrip", Vec::new(), None, Ty::Str) }
}

/// Not a test of the text and then the text: a call among the pieces would run twice.
fn spaced_text(text: Expr) -> Expr {
    let parts = vec![InterpPart::Text { value: " ".to_string() }, InterpPart::Expr { expr: text }];
    send(typed(Span::synthetic(), ExprNode::StringInterp { parts }, Ty::Str), "rstrip", Vec::new(), None, Ty::Str)
}

fn is_text(ty: &Ty) -> bool {
    match ty {
        Ty::Str | Ty::Sym | Ty::Int | Ty::Float => true,
        Ty::Union { variants } => variants.iter().all(|v| matches!(v, Ty::Nil) || is_text(v)),
        _ => false,
    }
}

fn literal_text(e: &Expr) -> Option<String> {
    match &*e.node {
        ExprNode::Lit { value: Literal::Str { value } } => Some(value.clone()),
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value.as_str().to_string()),
        ExprNode::Lit { value: Literal::Int { value } } => Some(value.to_string()),
        _ => None,
    }
}

fn typed(span: Span, node: ExprNode, ty: Ty) -> Expr {
    let mut e = Expr::new(span, node);
    e.ty = Some(ty);
    e
}

fn str_lit(value: String) -> Expr {
    typed(Span::synthetic(), ExprNode::Lit { value: Literal::Str { value } }, Ty::Str)
}

fn when(cond: &Expr, then_branch: Expr, else_branch: Expr) -> Expr {
    typed(cond.span, ExprNode::If { cond: cond.clone(), then_branch, else_branch }, Ty::Str)
}

fn send(recv: Expr, method: &str, args: Vec<Expr>, block: Option<Expr>, ty: Ty) -> Expr {
    let parenthesized = !args.is_empty();
    typed(recv.span, ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block, parenthesized }, ty)
}
