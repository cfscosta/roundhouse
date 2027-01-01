//! Kaminari's page limits: a model's `paginates_per` / `max_paginates_per` / `max_pages`, and the initializer's
//! `config.max_per_page` / `config.max_pages`, as the class methods `runtime/gems/kaminari/relation.rb` reads.
//!
//! ```ruby
//! paginates_per 10        # def self.default_per_page; 10; end
//! max_paginates_per MOST  # def self.max_per_page; MOST || <the initializer's>; end
//! ```
//!
//! The gem keeps each in an instance variable of the class that declares it, so a subclass does not take its parent's.
//! Left as written, and so reported: a value that is neither a literal nor a constant.

use crate::App;
use crate::app::KaminariLimits;
use crate::dialect::ModelBodyItem;
use crate::expr::{Expr, ExprNode, Literal};
use crate::vfs::Vfs;

const MACROS: [(&str, &str); 3] = [("paginates_per", "default_per_page"), ("max_paginates_per", "max_per_page"), ("max_pages", "max_pages")];

/// What an initializer's `Kaminari.configure` says of the two limits, in order: `Some(None)` is a `nil` written out, and a
/// value this cannot carry is `Err`.
type Setting = (&'static str, Result<Option<String>, String>);

fn settings(source: &[u8], file: &str) -> Vec<Setting> {
    super::app::kaminari_settings(source, file)
        .into_iter()
        .filter_map(|(name, value)| {
            let name = ["max_per_page", "max_pages"].into_iter().find(|n| *n == name)?;
            let read = if value == "nil" {
                Ok(None)
            } else if let Some(n) = super::app::integer_literal(&value) {
                Ok(Some(n.to_string()))
            } else if reads_env_alone(&value) {
                Ok(Some(value))
            } else {
                Err(value)
            };
            Some((name, read))
        })
        .collect()
}

/// `ENV.fetch("MAX", 50).to_i`, `ENV["MAX"]&.to_i`, `(ENV["MAX"] || 50).to_i`: an Integer or nil, naming nothing of the initializer's.
fn reads_env_alone(value: &str) -> bool {
    fn env(node: &ruby_prism::Node<'_>) -> bool {
        if let Some(p) = node.as_parentheses_node() {
            let inner: Vec<_> = p.body().and_then(|b| b.as_statements_node()).map(|s| s.body().iter().collect()).unwrap_or_default();
            return matches!(inner.as_slice(), [one] if env(one));
        }
        if let Some(or) = node.as_or_node() {
            return env(&or.left()) && plain(&or.right());
        }
        let Some(call) = node.as_call_node() else { return false };
        let from_env = call.receiver().and_then(|r| r.as_constant_read_node()).is_some_and(|c| c.name().as_slice() == b"ENV");
        from_env
            && call.block().is_none()
            && matches!(call.name().as_slice(), b"[]" | b"fetch")
            && call.arguments().is_some_and(|a| a.arguments().iter().all(|a| plain(&a)))
    }
    fn plain(node: &ruby_prism::Node<'_>) -> bool {
        node.as_string_node().is_some() || node.as_integer_node().is_some()
    }
    let result = super::prism::parse(value.as_bytes(), "<kaminari>");
    let root = result.node();
    let Some(program) = root.as_program_node() else { return false };
    let body: Vec<_> = program.statements().body().iter().collect();
    let [node] = body.as_slice() else { return false };
    node.as_call_node().is_some_and(|call| {
        call.name().as_slice() == b"to_i" && call.arguments().is_none() && call.block().is_none() && call.receiver().is_some_and(|r| env(&r))
    })
}

/// Whether the initializer sets either limit to something this carries.
pub(super) fn configured(source: &[u8], file: &str) -> bool {
    settings(source, file).iter().any(|(_, value)| value.is_ok())
}

pub(super) fn carried(source: &[u8], file: &str) -> bool {
    settings(source, file).iter().all(|(_, value)| value.is_ok())
}

fn value(expr: &Expr) -> Option<String> {
    match &*expr.node {
        ExprNode::Lit { value: Literal::Int { value } } => Some(value.to_string()),
        ExprNode::Lit { value: Literal::Nil } => Some("nil".to_string()),
        ExprNode::Const { path } => Some(path.iter().map(|p| p.as_str()).collect::<Vec<_>>().join("::")),
        _ => None,
    }
}

/// The declaration in a class body's item: which method it sets, and to what.
fn declared(expr: &Expr) -> Option<(&'static str, String)> {
    let ExprNode::Send { recv, method, args, block: None, .. } = &*expr.node else { return None };
    if recv.as_ref().is_some_and(|r| !matches!(&*r.node, ExprNode::SelfRef)) {
        return None;
    }
    let (_, reader) = MACROS.iter().find(|(name, _)| *name == method.as_str())?;
    let [arg] = args.as_slice() else { return None };
    Some((reader, value(arg)?))
}

fn fallback(reader: &str, limits: &KaminariLimits) -> String {
    let or_nil = |text: &Option<String>| text.clone().unwrap_or("nil".to_string());
    match reader {
        "default_per_page" => "Rails.application.default_per_page".to_string(),
        "max_per_page" => or_nil(&limits.max_per_page),
        _ => or_nil(&limits.max_pages),
    }
}

pub(super) fn expand(app: &mut App, vfs: &dyn Vfs, dir: &std::path::Path) -> super::IngestResult<()> {
    if !crate::lower::kaminari::locked(app) {
        return Ok(());
    }
    let init_dir = dir.join("config/initializers");
    if vfs.is_dir(&init_dir) {
        for entry in super::app::read_rb_files(vfs, &init_dir)? {
            let Ok(bytes) = vfs.read(&entry) else { continue };
            let file = entry.display().to_string();
            for (name, value) in settings(&bytes, &file) {
                // The ledger reports a value that is not carried.
                let value = value.unwrap_or(None);
                match name {
                    "max_per_page" => app.kaminari_limits.max_per_page = value,
                    _ => app.kaminari_limits.max_pages = value,
                }
            }
        }
    }
    let mut limits = std::mem::take(&mut app.kaminari_limits);
    let mut readers: Vec<(String, &'static str, String)> = Vec::new();
    for model in &mut app.models {
        let name = model.name.0.as_str().to_string();
        let mut set: Vec<(&'static str, String)> = Vec::new();
        model.body.retain(|item| {
            let ModelBodyItem::Unknown { expr, .. } = item else { return true };
            let Some((reader, value)) = declared(expr) else { return true };
            limits.declared.push(expr.span);
            set.retain(|(known, _)| *known != reader);
            set.push((reader, value));
            false
        });
        for (reader, value) in set {
            let other = fallback(reader, &limits);
            let body = if value == "nil" {
                other
            } else if value.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
                value
            } else {
                format!("{value} || {other}")
            };
            readers.push((name.clone(), reader, body));
        }
    }
    // A reader the app writes itself answers for its class.
    let written: crate::det::HashSet<(String, String)> = app
        .models
        .iter()
        .flat_map(|m| m.body.iter().map(move |item| (m, item)))
        .filter_map(|(m, item)| match item {
            ModelBodyItem::Method { method, .. } if method.receiver == crate::dialect::MethodReceiver::Class => {
                Some((m.name.0.as_str().to_string(), method.name.as_str().to_string()))
            }
            _ => None,
        })
        .chain(app.library_classes.iter().flat_map(|lc| {
            lc.methods()
                .filter(|m| m.receiver == crate::dialect::MethodReceiver::Class)
                .map(move |m| (lc.name.0.as_str().to_string(), m.name.as_str().to_string()))
        }))
        .collect();
    let parents = app.class_parents();
    let mut reset: Vec<(String, &'static str, String)> = Vec::new();
    for class in parents.keys() {
        for (_, reader, _) in &readers {
            let own = |c: &str| readers.iter().any(|(owner, known, _)| owner == c && known == reader);
            let inherits = !own(class)
                && !written.contains(&(class.to_string(), reader.to_string()))
                && crate::app::class_ancestors(&parents, class).any(own);
            if inherits && !reset.iter().any(|(c, r, _)| c == class && r == reader) {
                reset.push((class.to_string(), reader, fallback(reader, &limits)));
            }
        }
    }
    drop(parents);
    reset.sort();
    readers.extend(reset);
    for (class, reader, body) in readers {
        let source = format!("def self.{reader}\n  {body}\nend\n");
        let Ok(mut methods) = crate::runtime_src::parse_methods(&source) else {
            super::survey::record_synthesis_failure("<kaminari>", &format!("{reader} of `{class}`"), &[]);
            continue;
        };
        for method in &mut methods {
            method.enclosing_class = Some(crate::ident::Symbol::from(class.as_str()));
        }
        if let Some(model) = app.models.iter_mut().find(|m| m.name.0.as_str() == class) {
            model.body.extend(methods.into_iter().map(|method| ModelBodyItem::Method {
                method,
                leading_comments: Vec::new(),
                leading_blank_line: true,
            }));
        } else if let Some(lc) = app.library_classes.iter_mut().find(|c| c.name.0.as_str() == class) {
            lc.add_methods(methods);
        }
    }
    app.kaminari_limits = limits;
    Ok(())
}
