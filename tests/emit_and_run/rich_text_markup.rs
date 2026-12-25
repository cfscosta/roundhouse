//! `support/rich_text_markup_app.rs` on the Ruby target.

use super::rich_text_markup_app::{TEST, app};

#[test]
fn a_rich_text_value_renders_as_markup_and_other_text_is_escaped() {
    app().run_test(TEST).assert_passes();
}

/// CRuby's `to_s` is marked at run time, so only the emitted Spinel view shows whether the escape was decided here.
#[test]
fn only_the_rich_text_value_loses_its_escape_in_the_spinel_view() {
    let (tree, errors) = app().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
    let view = std::fs::read_to_string(tree.join("app/views/events/show.rb")).expect("show view");
    for raw in ["io << event.description.to_s\n", "io << held.to_s\n"] {
        assert!(view.contains(raw), "{raw} missing:\n{view}");
    }
    for escaped in ["event.title.to_s", "event.description.to_plain_text.to_s", "event.description.to_html.to_s", "held.title.to_s"] {
        assert!(view.contains(&format!("html_escape({escaped})")), "{escaped} is written raw:\n{view}");
    }
}
