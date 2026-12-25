//! The Spinel lane of `emit_and_run::rich_text_markup`.

use super::rich_text_markup_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_rich_text_value_renders_as_markup_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
