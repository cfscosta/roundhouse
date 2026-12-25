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
    for asked in ["fields.public_send(:text_field, :commenter, class: \"asked\")", "local_assigns[:fields].public_send(:text_field, :commenter, class: \"asked\")"] {
        keeps_the_object(asked);
    }
}

fn keeps_the_object(asked: &str) {
    let app = || app().write("app/views/articles/_comment_more.html.erb", &format!("<%= {asked} %><%= note %>\n"));
    let (_tree, errors) = app().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("handed to a partial")), "{errors:#?}");
    let run = app().run_ruby(
        r##"a = Article.create!(title: "T", body: "A body long enough for validation.")
Comment.create!(article_id: a.id, commenter: "ann", body: "C")
io = +""
Views::Articles.form_into(io, Article.find(a.id), nil, nil)
tag = io.scan(/<input[^>]*>/).find { |t| t.include?('class="asked"') }
raise "no asked field in\n#{io}" if tag.nil?
raise tag unless tag.include?('name="article[comments_attributes][0][commenter]"') && tag.include?('value="ann"')
"##,
    );
    run.assert_passes();
}

/// A `fields_for` no record stands behind, and a declared local whose default asks the builder: Rails' object answers both.
#[test]
fn a_builder_without_a_record_or_asked_by_a_default_is_still_handed_as_the_object() {
    for (form, partial, want) in [
        ("<%= form_with(model: article) do |form| %><%= form.fields_for :filters do |cf| %><%= render \"articles/one\", cf: cf %><% end %><% end %>\n", "<%= cf.text_field :term %>\n", "name=\"article[filters][term]\""),
        ("<% none = article.comments.first %><%= form_with(model: article) do |form| %><%= form.fields_for :filters, none do |cf| %><%= render \"articles/one\", cf: cf %><% end %><% end %>\n", "<%= cf.text_field :term %>\n", "name=\"article[filters][term]\""),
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

/// A form with a builder of its own reaches `_one` through `_outer`: both keep that builder's object, for a stock form too.
#[test]
fn a_partial_a_chosen_builder_reaches_through_another_keeps_the_object() {
    let run = super::emit_and_run::real_blog()
        .write("app/helpers/loud_form_builder.rb", "class LoudFormBuilder < ActionView::Helpers::FormBuilder\n  def text_field(name, options = {})\n    super(name, options.merge(class: \"loud\"))\n  end\nend\n")
        .write(
            "app/views/articles/_form.html.erb",
            "<%= form_with(model: article, builder: LoudFormBuilder) do |form| %><%= render \"articles/outer\", g: form %><% end %><%= form_with(model: article) do |form| %><%= form.fields_for :meta, Article.new(title: \"M\") do |cf| %><%= render \"articles/one\", cf: cf %><% end %><% end %>\n",
        )
        .write("app/views/articles/_outer.html.erb", "<%= render \"articles/one\", cf: g %>\n")
        .write("app/views/articles/_one.html.erb", "<%= cf.text_field :title %>\n")
        .run_ruby(
            r##"io = +""
Views::Articles.form_into(io, Article.new(title: "T", body: "B"), nil, nil)
['name="article[title]"', 'class="loud"', 'name="article[meta][title]"'].each { |want| raise "no #{want} in\n#{io}" unless io.include?(want) }
"##,
        );
    run.assert_passes();
}

/// A form's own partial hands its builder on to one a `fields_for` renders too: with the names, or, where that partial asks
/// for more than the names answer, both keep the object.
#[test]
fn a_partial_a_form_reaches_through_another_is_handed_what_a_nested_one_is() {
    for (outer, reported) in [
        ("<%= render \"articles/one\", cf: g %>\n", false),
        ("<%= g.public_send(:object_name) %><%= render \"articles/one\", cf: g %>\n", true),
    ] {
        let app = || {
            super::emit_and_run::real_blog()
                .write(
                    "app/views/articles/_form.html.erb",
                    "<%= form_with(model: article) do |form| %><%= render \"articles/outer\", g: form %><%= form.fields_for :meta, Article.new(title: \"M\") do |cf| %><%= render \"articles/one\", cf: cf %><% end %><% end %>\n",
                )
                .write("app/views/articles/_outer.html.erb", outer)
                .write("app/views/articles/_one.html.erb", "<%# locals: (cf:) -%>\n<%= cf.text_field :title %>\n")
        };
        let (_tree, errors) = app().emit(roundhouse::project::BuildTarget::Spinel);
        assert_eq!(errors.iter().any(|e| e.contains("handed to a partial")), reported, "{errors:#?}");
        let run = app().run_ruby(
            r##"io = +""
Views::Articles.form_into(io, Article.new(title: "T", body: "B"), nil, nil)
['name="article[title]"', 'value="T"', 'name="article[meta][title]"', 'value="M"'].each { |want| raise "no #{want} in\n#{io}" unless io.include?(want) }
"##,
        );
        run.assert_passes();
    }
}
