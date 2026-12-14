//! The Spinel lane of `emit_and_run::time_current_zone`.

use super::time_current_zone_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn time_current_reads_in_the_apps_zone_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
