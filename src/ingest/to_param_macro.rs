//! Rails 7.2's class-level `to_param :title`, expanded into the instance
//! `to_param` it defines, as if the model had written it:
//!
//! ```ruby
//! def to_param
//!   key = id.to_s
//!   return key if key.empty?
//!   param = self.title.to_s.parameterize.truncate(20, separator: "-", omission: "")
//!   param.empty? ? key : "#{key}-#{param}"
//! end
//! ```
//!
//! Rails (activerecord/lib/active_record/integration.rb) answers
//! `"#{default}-#{param}"` where `param` is the value squished,
//! parameterized and truncated to 20 at a `-`, and `default` (the id)
//! when the value is blank or parameterizes to nothing. The squish is
//! left out: `parameterize` already turns every run of whitespace into
//! one separator and trims the ends. `"-"` is Rails' `/-/` separator for
//! the `rindex` it is used in. An unsaved record answers `""` where Rails
//! answers nil, as the synthesized default `to_param` does.
//!
//! Only a literal Symbol argument naming a method is expanded; any other
//! form stays in the body and is reported as unmodelled.

use crate::dialect::ModelBodyItem;
use crate::expr::{Expr, ExprNode, Literal};
use crate::span::Span;

use super::is_ident;

fn source(reader: &str) -> String {
    format!(
        "class ToParamSynth < ApplicationRecord\n\
         \x20 def to_param\n\
         \x20   key = id.to_s\n\
         \x20   return key if key.empty?\n\
         \x20   param = self.{reader}.to_s.parameterize.truncate(20, separator: \"-\", omission: \"\")\n\
         \x20   param.empty? ? key : \"#{{key}}-#{{param}}\"\n\
         \x20 end\n\
         end\n"
    )
}

/// The macro's reader, for `to_param :reader` written in a model's body.
fn reader(expr: &Expr) -> Option<&str> {
    let ExprNode::Send { recv: None, method, args, block: None, .. } = &*expr.node else { return None };
    let [arg] = args.as_slice() else { return None };
    let ExprNode::Lit { value: Literal::Sym { value } } = &*arg.node else { return None };
    let name = value.as_str();
    (method.as_str() == "to_param" && is_ident(name.strip_suffix('?').unwrap_or(name))).then_some(name)
}

fn respan(e: &mut Expr, span: Span) {
    e.span = span;
    e.node.for_each_child_mut(&mut |c| respan(c, span));
}

pub(crate) fn expand_to_param_macros(app: &mut crate::App) {
    let schema = &app.schema;
    for model in &mut app.models {
        for item in &mut model.body {
            let ModelBodyItem::Unknown { expr, leading_comments, leading_blank_line } = item else { continue };
            let Some(reader) = reader(expr) else { continue };
            let span = expr.span;
            let src = source(reader);
            let (parsed, diags) = super::prism::scope(|| {
                super::model::ingest_model(src.as_bytes(), "<to_param>", schema, &Default::default())
            });
            assert!(diags.is_empty(), "the `to_param` template ingests cleanly: {diags:?}");
            let synth = parsed.ok().flatten().expect("the `to_param` template is a model");
            let mut method = synth.methods().next().expect("the template defines `to_param`").clone();
            respan(&mut method.body, span);
            method.name_span = span;
            method.enclosing_class = Some(model.name.0.clone());
            *item = ModelBodyItem::Method { method, leading_comments: std::mem::take(leading_comments), leading_blank_line: *leading_blank_line };
        }
    }
}
