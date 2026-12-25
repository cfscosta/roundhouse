//! A nil `time_tag` text (#1692) and an html-safe `truncate` (#1854), native.

use super::time_tag_text_app::{missing_text_app, missing_text_script, MISSING_TEXT, MISSING_TEXT_PAGE};
use super::truncate_html_safe_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_time_tag_text_missing_at_render_is_the_localized_time() {
    missing_text_app(MISSING_TEXT).run_spinel(&missing_text_script(MISSING_TEXT_PAGE)).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_uncut_html_safe_value_stays_markup() {
    app().run_spinel(&script()).assert_passes();
}
