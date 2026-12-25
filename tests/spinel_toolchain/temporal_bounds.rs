use super::temporal_bounds_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_string_bound_is_written_in_the_fields_format_natively() {
    app().run_spinel_with_db(&script()).assert_passes();
}
