//! The kt-paperclip (and paperclip) gem's `has_attached_file`, reading side.
//!
//! `has_attached_file :photo, styles: …` becomes the reader the gem defines: `photo` answers a `Paperclip::Attachment`
//! (`runtime/gems/paperclip/paperclip.rb`) over the record's `photo_*` columns, and `photo?` whether a file is there.
//! The declaration's options go into a class method the reader hands on, with the class body's own locals
//! (`image_styles = { … }`, then `styles: image_styles`) written out: the method cannot see them.
//!
//! `config.paperclip_defaults =` in `config/application.rb` and the environment files becomes a boot statement.
//!
//! Nothing here stores, processes or deletes a file, so each declaration still carries an error saying so: with it gone,
//! an app whose uploads do nothing would pass `check`.

use std::path::Path;

use crate::app::App;
use crate::dialect::{Model, ModelBodyItem};
use crate::diagnostic::Diagnostic;
use crate::expr::{Expr, ExprNode, LValue, Literal};
use crate::ident::Symbol;
use crate::vfs::Vfs;

use super::is_ident;

const GEMS: &[&str] = &["kt-paperclip", "paperclip"];
const PLACEHOLDER: &str = "__paperclip_declared_options";

pub(crate) fn locked(app: &App) -> bool {
    app.gem_lock.as_ref().is_some_and(|lock| GEMS.iter().any(|gem| lock.has(gem)))
}

/// Whether the tree ships the runtime: an app with the gem and no attachment has no use for it.
pub(crate) fn used(app: &App) -> bool {
    !app.paperclip_attachments.is_empty()
}

/// Whether `attribute` is the reader written here for a `has_attached_file`, not a column or a method of the model's own.
pub(crate) fn reads(model: &Model, attribute: &Symbol) -> bool {
    let options = format!("_{}_attachment_options", attribute.as_str());
    model.body.iter().any(|item| matches!(item, ModelBodyItem::Method { method, .. } if method.name.as_str() == options && method.receiver == crate::dialect::MethodReceiver::Class))
}

pub(crate) fn expand<V: Vfs + ?Sized>(app: &mut App, vfs: &V, dir: &Path) {
    if !locked(app) {
        return;
    }
    let schema = app.schema.clone();
    let mut declared = Vec::new();
    for model in &mut app.models {
        expand_model(model, &schema, &mut declared);
    }
    if declared.is_empty() {
        return;
    }
    app.paperclip_attachments = declared;
    let mut statements = Vec::new();
    for (path, environment) in config_files(vfs, dir) {
        let Ok(text) = vfs.read_to_string(&path) else { continue };
        let set = match defaults_in(&text) {
            Ok(Some(set)) => set,
            Ok(None) => continue,
            Err(why) => {
                app.paperclip_attachments.push(Diagnostic::unsupported(
                    crate::span::Span::synthetic(),
                    None,
                    "config.paperclip_defaults",
                    format!("the one in {} {why}", path.strip_prefix(dir).unwrap_or(&path).display()),
                ));
                continue;
            }
        };
        // Each environment file runs only in its own, after `application.rb`, whose value it replaces.
        statements.push(match &environment {
            Some(name) => format!("if Rails.env.to_s == {name:?}\n{set}\nend"),
            None => set,
        });
    }
    let mut boot = Vec::new();
    for source in statements {
        let result = super::prism::parse_silent(source.as_bytes());
        let root = result.node();
        let Some(program) = root.as_program_node() else { continue };
        boot.extend(program.statements().body().iter().filter_map(|stmt| super::ingest_expr(&stmt, "<paperclip_defaults>").ok()));
    }
    // Ahead of the initializers, which may read an attachment.
    app.boot_program.splice(0..0, boot);
}

fn expand_model(model: &mut Model, schema: &crate::schema::Schema, declared: &mut Vec<Diagnostic>) {
    let calls: Vec<(usize, String, Option<Expr>, crate::span::Span)> = model
        .body
        .iter()
        .enumerate()
        .filter_map(|(at, item)| {
            let ModelBodyItem::Unknown { expr, .. } = item else { return None };
            let ExprNode::Send { recv: None, method, args, block: None, .. } = &*expr.node else { return None };
            if method.as_str() != "has_attached_file" || args.len() > 2 {
                return None;
            }
            let ExprNode::Lit { value: Literal::Sym { value: name } } = &*args.first()?.node else { return None };
            is_ident(name.as_str()).then(|| (at, name.as_str().to_string(), args.get(1).cloned(), expr.span))
        })
        .collect();
    let mut additions: Vec<(usize, Vec<ModelBodyItem>)> = Vec::new();
    for (at, name, options, span) in calls {
        let options = match options {
            Some(options) => match with_locals_written_out(options, model, at) {
                Some(options) => options,
                // A local the options read is not one plain assignment: the declaration keeps its error as it is.
                None => continue,
            },
            None => Expr::new(span, ExprNode::Hash { entries: Vec::new(), kwargs: false }),
        };
        let source = format!(
            "class {class} < ActiveRecord::Base\n  def self._{name}_attachment_options\n    @_{name}_attachment_options ||= {PLACEHOLDER}\n  end\n\n  def {name}\n    @_{name}_attachment ||= Paperclip::Attachment.new({name:?}, self, self.class._{name}_attachment_options)\n  end\n\n  def {name}?\n    {name}.file?\n  end\nend\n",
            class = model.name.0.as_str(),
        );
        let (parsed, diagnostics) = super::prism::scope(|| super::model::ingest_model(source.as_bytes(), "<paperclip>", schema, &Default::default()));
        let Ok(Some(synthesized)) = parsed else { continue };
        if !diagnostics.is_empty() {
            continue;
        }
        let own = |method: &crate::dialect::MethodDef| {
            model.body.iter().any(|item| matches!(item, ModelBodyItem::Method { method: m, .. } if m.name == method.name && m.receiver == method.receiver))
        };
        let mut items = Vec::new();
        for mut item in synthesized.body {
            let ModelBodyItem::Method { method, .. } = &mut item else { continue };
            // The gem defines its readers in a module of their own, so the class's method is in front.
            if own(method) {
                continue;
            }
            fill(&mut method.body, &options);
            items.push(item);
        }
        additions.push((at, items));
        declared.push(Diagnostic::unsupported(
            span,
            None,
            "has_attached_file",
            format!("`{}#{name}` can be read (its URL, path and columns); storing, processing and deleting its file is not modeled", model.name.0.as_str()),
        ));
    }
    for (at, items) in additions.into_iter().rev() {
        model.body.splice(at..=at, items);
    }
}

fn fill(expr: &mut Expr, options: &Expr) {
    if matches!(&*expr.node, ExprNode::Send { recv: None, method, .. } if method.as_str() == PLACEHOLDER) {
        *expr = options.clone();
        if let ExprNode::Hash { kwargs, .. } = &mut *expr.node {
            *kwargs = false;
        }
        return;
    }
    expr.node.for_each_child_mut(&mut |child| fill(child, options));
}

/// `options` with every local of the class body it reads replaced by that local's one value, or `None` where a local has
/// no single plain assignment above the declaration.
fn with_locals_written_out(mut options: Expr, model: &Model, at: usize) -> Option<Expr> {
    /// How often the class body writes the local, in a condition or a block too.
    fn writes(expr: &Expr, name: &Symbol) -> usize {
        let mut count = usize::from(match &*expr.node {
            ExprNode::Assign { target: LValue::Var { name: n, .. }, .. } | ExprNode::OpAssign { target: LValue::Var { name: n, .. }, .. } => n == name,
            ExprNode::MultiAssign { targets, .. } => targets.iter().any(|t| matches!(t, LValue::Var { name: n, .. } if n == name)),
            _ => false,
        });
        expr.node.for_each_child(&mut |child| count += writes(child, name));
        count
    }
    fn assigned(model: &Model, at: usize, name: &Symbol) -> Option<Expr> {
        let body = || {
            model.body.iter().enumerate().filter_map(|(i, item)| match item {
                ModelBodyItem::Unknown { expr, .. } => Some((i, expr)),
                _ => None,
            })
        };
        if body().map(|(_, expr)| writes(expr, name)).sum::<usize>() != 1 {
            return None;
        }
        body().take_while(|(i, _)| *i < at).find_map(|(_, expr)| match &*expr.node {
            ExprNode::Assign { target: LValue::Var { name: n, .. }, value } if n == name => Some(value.clone()),
            _ => None,
        })
    }
    fn replace(expr: &mut Expr, model: &Model, at: usize, bound: &mut Vec<Symbol>, depth: usize) -> bool {
        if depth > 8 {
            return false;
        }
        if let ExprNode::Var { name, .. } = &*expr.node {
            if bound.contains(name) {
                return true;
            }
            let Some(value) = assigned(model, at, name) else { return false };
            *expr = value;
            return replace(expr, model, at, bound, depth + 1);
        }
        // A lambda's own parameters (`styles: ->(a) { … }`) are not the body's.
        let mut added = 0;
        if let ExprNode::Lambda { params, .. } = &*expr.node {
            for param in params {
                bound.push(param.clone());
                added += 1;
            }
        }
        let mut whole = true;
        expr.node.for_each_child_mut(&mut |child| whole &= replace(child, model, at, bound, depth));
        bound.truncate(bound.len() - added);
        whole
    }
    replace(&mut options, model, at, &mut Vec::new(), 0).then_some(options)
}

fn config_files<V: Vfs + ?Sized>(vfs: &V, dir: &Path) -> Vec<(std::path::PathBuf, Option<String>)> {
    let mut out = vec![(dir.join("config/application.rb"), None)];
    let environments = dir.join("config/environments");
    if vfs.is_dir(&environments)
        && let Ok(files) = super::app::read_rb_files(vfs, &environments)
    {
        out.extend(files.into_iter().map(|f| {
            let name = f.file_stem().map(|s| s.to_string_lossy().into_owned());
            (f, name)
        }));
    }
    out
}

/// What one file does to `config.paperclip_defaults`, as Ruby to run at boot: each assignment, inside the `if` and
/// `unless` it was written in, whose conditions are asked once. An error where that reads a local of the file's.
fn defaults_in(text: &str) -> Result<Option<String>, String> {
    use super::prism_api::PrismLocation;
    use ruby_prism::Node;
    struct Reader<'a> {
        src: &'a str,
        local: bool,
    }
    impl Reader<'_> {
        fn text(&mut self, node: &Node<'_>) -> String {
            fn reads_a_local(e: &Expr, bound: &[Symbol]) -> bool {
                if let ExprNode::Var { name, .. } = &*e.node {
                    return !bound.contains(name);
                }
                let mut bound = bound.to_vec();
                if let ExprNode::Lambda { params, .. } = &*e.node {
                    bound.extend(params.iter().cloned());
                }
                let mut found = false;
                e.node.for_each_child(&mut |c| found |= reads_a_local(c, &bound));
                found
            }
            self.local |= super::ingest_expr(node, "<paperclip_defaults>").is_ok_and(|e| reads_a_local(&e, &[]));
            let location = node.location();
            self.src[location.start_offset()..location.end_offset()].to_string()
        }
        fn statements(&mut self, stmts: Vec<Node<'_>>) -> Option<String> {
            let found: Vec<String> = stmts.into_iter().filter_map(|stmt| self.statement(stmt)).collect();
            (!found.is_empty()).then(|| found.join("\n"))
        }
        fn statement(&mut self, stmt: Node<'_>) -> Option<String> {
            let body = stmt
                .as_class_node()
                .and_then(|c| c.body())
                .or_else(|| stmt.as_module_node().and_then(|m| m.body()))
                .or_else(|| {
                    let call = stmt.as_call_node()?;
                    (super::util::constant_id_str(&call.name()) == "configure").then_some(())?;
                    call.block()?.as_block_node()?.body()
                });
            if let Some(body) = body {
                return self.statements(super::util::flatten_statements(body));
            }
            let (word, condition, arm, rest) = if let Some(cond) = stmt.as_if_node() {
                ("if", cond.predicate(), cond.statements(), cond.subsequent())
            } else if let Some(cond) = stmt.as_unless_node() {
                ("unless", cond.predicate(), cond.statements(), cond.else_clause().map(|e| e.as_node()))
            } else {
                let call = stmt.as_call_node()?;
                if super::util::constant_id_str(&call.name()) != "paperclip_defaults=" {
                    return None;
                }
                let config = call.receiver()?.as_call_node()?;
                (super::util::constant_id_str(&config.name()) == "config").then_some(())?;
                let value = call.arguments()?.arguments().iter().next()?;
                return Some(format!("Paperclip::Attachment.defaults = ({})", self.text(&value)));
            };
            let arm = arm.and_then(|a| self.statements(a.body().iter().collect()));
            let rest = rest.and_then(|rest| match rest.as_else_node() {
                Some(tail) => tail.statements().and_then(|s| self.statements(s.body().iter().collect())),
                None => self.statement(rest),
            });
            if arm.is_none() && rest.is_none() {
                return None;
            }
            let condition = self.text(&condition);
            let otherwise = rest.map(|r| format!("\nelse\n{r}")).unwrap_or_default();
            Some(format!("{word} ({condition})\n{}{otherwise}\nend", arm.unwrap_or_else(|| "nil".to_string())))
        }
    }
    let parsed = super::prism::parse_silent(text.as_bytes());
    let mut reader = Reader { src: text, local: false };
    let found = parsed.node().as_program_node().and_then(|program| reader.statements(program.statements().body().iter().collect()));
    if found.is_some() && reader.local {
        return Err("reads a local variable of the file, which a boot statement has not".to_string());
    }
    Ok(found)
}
