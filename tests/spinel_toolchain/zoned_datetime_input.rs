//! The Spinel lane of `emit_and_run::zoned_datetime_input`.

use super::zoned_datetime_input_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_string_given_to_a_datetime_column_is_read_in_time_zone_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
