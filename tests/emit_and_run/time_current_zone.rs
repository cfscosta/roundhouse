use super::time_current_zone_app::{TEST, app};

#[test]
fn time_current_reads_in_the_apps_zone() {
    app().run_test(TEST).assert_passes();
}
