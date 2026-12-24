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
    let app = || app().write("app/views/articles/_comment_more.html.erb", "<%= fields.public_send(:text_field, :commenter) %><%= note %>\n");
    let (tree, errors) = app().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("handed to a partial")), "{errors:#?}");
    let view = std::fs::read_to_string(tree.join("app/views/articles/_form.rb")).unwrap_or_default();
    assert!(!view.contains("__cf_name"), "{view}");
}
