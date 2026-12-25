//! The Spinel lane of `emit_and_run::bigint_string`.

use super::bigint_string_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_bigint_written_as_a_string_keeps_every_digit_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
