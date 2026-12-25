//! The Spinel lane of `emit_and_run::numericality_read_bounds`.

use super::numericality_read_bounds_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_numericality_bound_is_read_on_the_record_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
