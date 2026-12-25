//! The Ruby lane of `support/tag_argument_order_app.rs`.

use super::emit_and_run;
use super::tag_argument_order_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_tags_content_runs_ahead_of_its_attributes() {
    app().run_test(TEST).assert_passes();
}

/// Where either side does nothing the attributes stay in place, with no local for the content.
#[test]
fn a_tag_whose_order_cannot_be_told_keeps_its_markup() {
    let (emitted, errors) = emit_and_run::real_blog()
        .edit(
            "app/views/articles/show.html.erb",
            "<h1 class=\"font-bold text-4xl\"><%= @article.title %></h1>",
            "<% css = \"k\" %><%= tag.h1(@article.title, class: css) %><%= tag.h2(\"x\", class: @article.title) %><%= tag.h3(css, id: css) %>",
        )
        .emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    let view = std::fs::read_to_string(emitted.join("app/views/articles/show.rb")).expect("read the view");
    assert!(view.contains("<h1#{") && view.contains("<h2#{") && view.contains("<h3#{"), "{view}");
    assert!(!view.contains("__tag_") && !view.contains("content_tag_html"), "{view}");
}
