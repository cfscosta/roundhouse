//! #1854, over `support/truncate_html_safe_app.rs`.

use super::truncate_html_safe_app::{app, script};

#[test]
fn an_uncut_html_safe_value_stays_markup() {
    app().run_ruby(&script()).assert_passes();
}

/// A text template writes the value as it is, cut or not.
#[test]
fn a_text_template_does_not_escape_a_cut_value() {
    app()
        .write("app/views/articles/_note.text.erb", "<%= truncate(\"<b>a</b>\".html_safe, length: 5) %>|<%= truncate(\"<b>a</b>\".html_safe, length: 20) %>")
        .run_ruby("got = Views::Articles.note_text(nil)\nraise got unless got == \"<b...|<b>a</b>\"\n")
        .assert_passes();
}
