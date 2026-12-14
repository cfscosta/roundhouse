//! The Spinel lane of `emit_and_run::form_field_reader`.

use super::form_field_reader_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_field_named_after_a_reader_renders_its_value_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
