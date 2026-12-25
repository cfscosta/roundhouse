//! The Ruby half of `support/grouped_collection_select_app.rs`.

use super::grouped_collection_select_app::{app, script};

#[test]
fn a_grouped_collection_select_renders_as_rails() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("grouped selects passed"), "{}", run.stdout);
}

/// What the lowering does not write is reported, not left out.
#[test]
fn a_grouped_collection_select_it_cannot_write_is_refused() {
    for args in [
        "Article.all, :comments, :title, :commenter",
        "{ \"G\" => [[\"A\", \"ann\"]] }, :last, :first, :last, :first",
        "Article.all, group_of(article), :title, :commenter, :body",
        "Article.all, :comments, :title, :commenter, :body, { disabled: \"bo\" }",
        "Article.all, :comments, :title, :commenter, :body, {}, { multiple: true }",
        "Article.all, :comments, :title, :commenter, :body, { selected: ->(comment) { comment.id == 1 } }",
        "Article.all, :comments, :title, :commenter, :body, { include_blank: :any }",
    ] {
        let (_tree, errors) = app()
            .write(
                "app/views/articles/_form.html.erb",
                &format!("<%= form_with(model: article) do |form| %><%= form.grouped_collection_select :title, {args} %><% end %>\n"),
            )
            .emit(roundhouse::project::BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("form.grouped_collection_select")), "{args}: {errors:#?}");
    }
}
