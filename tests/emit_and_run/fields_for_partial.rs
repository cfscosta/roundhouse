//! The Ruby half of `support/fields_for_partial_app.rs`.

use super::fields_for_partial_app::{app, script};

#[test]
fn a_nested_builder_handed_to_a_partial_renders_as_rails() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("fields_for partial passed"), "{}", run.stdout);
}

/// What only Rails' object answers keeps the object on Ruby, and the report elsewhere.
#[test]
fn a_partial_that_asks_the_builder_more_is_still_handed_the_object() {
    for asked in ["fields.public_send(:text_field, :commenter)", "local_assigns[:fields].public_send(:text_field, :commenter)"] {
        keeps_the_object(asked);
    }
}

fn keeps_the_object(asked: &str) {
    let app = || app().write("app/views/articles/_comment_more.html.erb", &format!("<%= {asked} %><%= note %>\n"));
    let (tree, errors) = app().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("handed to a partial")), "{errors:#?}");
    let view = std::fs::read_to_string(tree.join("app/views/articles/_form.rb")).expect("the form view");
    assert!(!view.contains("__cf_name"), "{view}");
}

/// A `fields_for` no record stands behind, and a declared local whose default asks the builder: Rails' object answers both.
#[test]
fn a_builder_without_a_record_or_asked_by_a_default_is_still_handed_as_the_object() {
    for (form, partial, want) in [
        ("<%= form_with(model: article) do |form| %><%= form.fields_for :filters do |cf| %><%= render \"articles/one\", cf: cf %><% end %><% end %>\n", "<%= cf.text_field :term %>\n", "name=\"article[filters][term]\""),
        ("<%= form_with(model: article) do |form| %><%= form.fields_for :comments, article do |cf| %><%= render \"articles/one\", cf: cf %><% end %><% end %>\n", "<%# locals: (cf:, name: cf.object_name) -%>\n<%= cf.text_field :title %><i><%= name %></i>\n", "<i>article[comments"),
    ] {
        let run = super::emit_and_run::real_blog()
            .edit("app/models/article.rb", "  has_many :comments, dependent: :destroy\n", "  has_many :comments, dependent: :destroy\n  accepts_nested_attributes_for :comments\n")
            .write("app/views/articles/_form.html.erb", form)
            .write("app/views/articles/_one.html.erb", partial)
            .run_ruby(&format!("io = +\"\"\nViews::Articles.form_into(io, Article.new(title: \"T\", body: \"B\"), nil, nil)\nraise io unless io.include?({want:?})\n"));
        run.assert_passes();
    }
}
