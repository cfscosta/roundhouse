//! `Kaminari.paginate_array(list)`: a page of a loaded Array, over `runtime/gems/kaminari`, on the Ruby family and Spinel.
//!
//! Not modeled, so reported: `max_paginates_per`, and the Array methods that write (`<<`, `concat`). `max_per_page`
//! and `max_pages` are not read on an Array. `is_a?(Array)` is false, where the gem's class is one.

use crate::App;
use crate::expr::{Expr, ExprNode};
use crate::span::Span;
use crate::ty::Ty;

pub(crate) const ARRAY: &str = "Kaminari::PaginatableArray";

pub(crate) fn locked(app: &App) -> bool {
    app.gem_lock
        .as_ref()
        .is_some_and(|lock| lock.has("kaminari") || lock.has("kaminari-core"))
}

pub(crate) fn called(app: &App) -> bool {
    fn names(e: &Expr) -> bool {
        let mut found = matches!(&*e.node, ExprNode::Const { path } if path.iter().find(|p| !p.as_str().is_empty()).is_some_and(|p| p.as_str() == "Kaminari"));
        e.node.for_each_child(&mut |c| found = found || names(c));
        found
    }
    let mut found = false;
    if locked(app) {
        super::for_each_emit_body_ref(app, &mut |body| found = found || names(body));
    }
    found
}

/// Kaminari's readers of a model's limits, and the relation methods `runtime/gems/kaminari/relation.rb` adds.
const CLASS_METHODS: [&str; 3] = ["default_per_page", "max_per_page", "max_pages"];
const RELATION_METHODS: [&str; 4] = ["padding", "without_count", "max_paginates_per", "current_per_page"];

fn is_limited_call(app: &App, e: &Expr) -> bool {
    let ExprNode::Send { recv, method, args, .. } = &*e.node else { return false };
    // Within the model itself; another class's method of the name carries the file for nothing.
    let Some(recv) = recv else { return args.is_empty() && CLASS_METHODS.contains(&method.as_str()) };
    match &recv.ty {
        // `per(n, max_per_page: most)`.
        Some(Ty::Relation { .. }) if method.as_str() == "per" => args.len() == 2,
        Some(Ty::Relation { .. }) => RELATION_METHODS.contains(&method.as_str()),
        Some(Ty::Class { id, .. }) => {
            matches!(&*recv.node, ExprNode::Const { .. } | ExprNode::SelfRef)
                && CLASS_METHODS.contains(&method.as_str())
                && app.models.iter().any(|m| m.name == *id)
        }
        _ => false,
    }
}

/// Every place that needs the gem's own relation methods: a model's declaration, or a call of one.
pub(crate) fn limited(app: &App) -> Vec<Span> {
    fn walk(app: &App, e: &Expr, out: &mut Vec<Span>) {
        // `rescue Kaminari::ZeroPerPageOperation`: the shared relation raises its parent.
        let named = matches!(&*e.node, ExprNode::Const { path } if path.last().is_some_and(|p| p.as_str() == "ZeroPerPageOperation"));
        if named || is_limited_call(app, e) {
            out.push(e.span);
        }
        e.node.for_each_child(&mut |c| walk(app, c, out));
    }
    if !locked(app) {
        return Vec::new();
    }
    let mut out = app.kaminari_limits.declared.clone();
    super::for_each_emit_body_ref(app, &mut |body| walk(app, body, &mut out));
    out
}

pub(crate) fn limits(app: &App) -> bool {
    locked(app) && (!app.kaminari_limits.is_empty() || !limited(app).is_empty())
}

/// The initializer's limits, as the runtime's defaults for a model that declares none.
pub(crate) fn configured(app: &App) -> String {
    let limits = &app.kaminari_limits;
    let mut text = String::new();
    for (name, value) in [("max_per_page", &limits.max_per_page), ("max_pages", &limits.max_pages)] {
        if let Some(n) = value {
            text.push_str(&format!("    def self.{name}\n      {n}\n    end\n"));
        }
    }
    if text.is_empty() { text } else { format!("\nmodule ActiveRecord\n  class Base\n{text}  end\nend\n") }
}
