//! Calls inside positional and keyword defaults contribute evidence just
//! like calls inside a method body, including a jump to a private sibling.
use roundhouse::{App, ClassId, Ty, analyze::Analyzer, ingest::ingest_app_from_tree};

const SERVICE: &str = r#"
module CustomEval
  def class_eval
    yield
  end
end

class Labels
  def from_extension(value = Article.class_eval { headline(1) }, other: Article.headline(:known))
    value
  end

  def headline(n)
    n
  end

  def from_string(value = "".instance_exec { annotate(1) })
    value
  end

  def annotate(n)
    n
  end

  def self.make(value = new.instance_eval { mark(1) }, other: mark(:known))
    value
  end

  def mark(n)
    n
  end

  def self.mark(n)
    n
  end

  def heading(value = Formatter.class_eval { heading_for(:top) })
    heading_for(1)
  end

  def heading_for(n)
    n
  end

  def preview(value = Formatter.new.instance_eval { decorate("draft") })
    decorate(1)
  end

  def decorate(n)
    n + 1
  end

  def render(id, value = label(id), fallback: label("unknown"))
    value
  end

  def example
    render(3)
  end

  def pick(value = tag(1))
    value
  end

  def tag(name)
    name
  end

  def self.pick(value = tag(:known))
    value
  end

  def self.tag(name)
    name
  end

  private
  def label(raw = nil)
    raw
  end
end
"#;

const MODEL: &str = r#"
class Article < ApplicationRecord
  extend CustomEval
  @title = 7

  def self.headline(n)
    n
  end

  def self.caption(value = consume(@title))
    value
  end

  def self.consume(n)
    n
  end

  def label
    42
  end

  def before_label(value = label, label = "fallback")
    label
  end

  def before_keyword(value: label, label: "fallback")
    label
  end

  def preview(value: Formatter.new.instance_exec { decorate("title") })
    decorate(2)
  end

  def decorate(n)
    n + 1
  end

  def example
    summary("draft")
  end

  def summary(title, value = format_value(title))
    value
  end

  def self.first_page(page: number(1))
    page
  end

  def self.number(n)
    n
  end

  private
  def format_value(value)
    value
  end
end
"#;

fn analyzed() -> App {
    let source = [
        (
            "config/routes.rb",
            "Rails.application.routes.draw do\nend\n",
        ),
        (
            "db/schema.rb",
            "ActiveRecord::Schema.define do\n  create_table :articles do |t|\n    t.string :title\n  end\nend\n",
        ),
        (
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\nend\n",
        ),
        ("app/models/article.rb", MODEL),
        ("app/services/labels.rb", SERVICE),
        ("app/services/string.rb", r#"
class String
  def instance_exec
    yield
  end

  def preview
    "".instance_eval { tag(1) }
  end

  def tag(n)
    n
  end
end
"#),
        ("app/services/formatter.rb", r#"
class Formatter
  def decorate(text)
    text
  end

  def self.heading_for(key)
    key
  end
end
"#),
        ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n"),
        ("app/controllers/articles_controller.rb", r#"
class ArticlesController < ApplicationController
  def self.example
    summary("draft")
  end

  def self.summary(title, label = format_title(title), fallback: caption(title))
    label
  end

  def self.format_title(text)
    text
  end

  def self.caption(text)
    text
  end
end
"#),
    ];
    let mut app = ingest_app_from_tree(
        source
            .into_iter()
            .map(|(p, s)| (p.into(), s.as_bytes().to_vec()))
            .collect(),
    )
    .unwrap();
    app.pins_unresolved_params = true;
    Analyzer::new(&app).analyze(&mut app);
    app
}

fn param<'a>(app: &'a App, owner: &str, name: &str) -> &'a Ty {
    &app.inferred_method_params[&(ClassId(owner.into()), name.into())][0]
}

#[test]
fn ordinary_defaults_combine_forwarded_and_literal_evidence() {
    let app = analyzed();
    let t = param(&app, "Labels", "label");
    assert!(
        matches!(t, Ty::Union { variants } if variants.len() == 2 && variants.contains(&Ty::Int) && variants.contains(&Ty::Str)),
        "{t:?}"
    );
}

fn assert_label_helpers(name: &str) {
    use roundhouse::dialect::MethodReceiver;

    let app = analyzed();
    let labels = app.library_classes.iter().find(|c| c.name.0.as_str() == "Labels").unwrap();
    // The public parameter map collapses both sides. Each identity
    // method's body exposes the parameter type inferred for that side.
    for (side, expected) in [(MethodReceiver::Instance, Ty::Int), (MethodReceiver::Class, Ty::Sym)] {
        let helper = labels.methods.iter().find(|m| m.receiver == side && m.name.as_str() == name).unwrap();
        assert_eq!(helper.body.ty, Some(expected), "{side:?} {name}");
    }
}

#[test]
fn same_named_default_calls_keep_their_receiver_side() {
    assert_label_helpers("tag");
}

#[test]
fn new_in_a_class_default_rebinds_to_an_instance() {
    assert_label_helpers("mark");
}

#[test]
fn model_defaults_contribute_on_both_sides_of_self() {
    let app = analyzed();
    assert_eq!(param(&app, "Article", "format_value"), &Ty::Str);
    assert_eq!(param(&app, "Article", "number"), &Ty::Int);
}

#[test]
fn defaults_respect_rebound_self() {
    let app = analyzed();
    assert_eq!(param(&app, "Labels", "decorate"), &Ty::Int);
    assert_eq!(param(&app, "Article", "decorate"), &Ty::Int);
    assert_eq!(param(&app, "Formatter", "decorate"), &Ty::Str);
    assert_eq!(param(&app, "Labels", "heading_for"), &Ty::Int);
    assert_eq!(param(&app, "Formatter", "heading_for"), &Ty::Sym);
}

#[test]
fn controller_class_defaults_forward_earlier_arguments() {
    let app = analyzed();
    assert_eq!(param(&app, "ArticlesController", "summary"), &Ty::Str);
    assert_eq!(param(&app, "ArticlesController", "format_title"), &Ty::Str);
    assert_eq!(param(&app, "ArticlesController", "caption"), &Ty::Str);
}

#[test]
fn defaults_do_not_see_later_parameters() {
    let app = analyzed();
    for name in ["before_label", "before_keyword"] {
        let method = app.models.iter().flat_map(|m| m.methods()).find(|m| m.name.as_str() == name).unwrap();
        assert_eq!(method.params[0].default.as_ref().unwrap().ty, Some(Ty::Int), "{name}");
        assert_eq!(method.body.ty, Some(Ty::Str), "{name}");
    }
}

#[test]
fn instance_eval_on_a_string_contributes_to_the_reopened_class() {
    let app = analyzed();
    assert_eq!(param(&app, "String", "tag"), &Ty::Int);
}

#[test]
fn model_defaults_use_class_ivars_instead_of_columns() {
    assert_eq!(param(&analyzed(), "Article", "consume"), &Ty::Int);
}

#[test]
fn eval_overridden_on_a_builtin_keeps_lexical_self() {
    assert_eq!(param(&analyzed(), "Labels", "annotate"), &Ty::Int);
}

#[test]
fn eval_overridden_by_an_extension_keeps_lexical_self() {
    let app = analyzed();
    assert_eq!(param(&app, "Article", "headline"), &Ty::Sym);
    assert_eq!(param(&app, "Labels", "headline"), &Ty::Int);
}
