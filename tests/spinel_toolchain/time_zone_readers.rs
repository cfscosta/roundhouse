use super::time_zone_readers_app::{app, SCRIPT};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_zones_today_is_a_date_and_its_times_have_its_name_natively() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("zone readers passed"), "{}", run.stdout);
}
