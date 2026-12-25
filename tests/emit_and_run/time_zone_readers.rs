use super::time_zone_readers_app::{app, MOVED, SCRIPT};

#[test]
fn a_zones_today_is_a_date_and_its_times_have_its_name() {
    let run = app().run_ruby(&format!("{SCRIPT}{MOVED}"));
    run.assert_passes();
    assert!(run.stdout.contains("zone readers passed"), "{}", run.stdout);
}
