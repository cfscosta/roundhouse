//! The Spinel lane of `emit_and_run::enum_input_type`.

use super::enum_input_type_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_enum_write_keeps_its_input_s_type_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
