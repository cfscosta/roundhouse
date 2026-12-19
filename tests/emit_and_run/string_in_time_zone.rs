//! The Ruby half of `support/string_in_time_zone_app.rs`, and the strict targets' report.

use super::string_in_time_zone_app::{SCRIPT, app};

#[test]
fn string_in_time_zone_parses_in_the_apps_zone() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("in_time_zone passed"), "{}", run.stdout);
}

#[test]
fn string_in_time_zone_is_reported_where_no_runtime_parses_in_the_zone() {
    let (_, errors) = app().emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("String#in_time_zone")), "{errors:#?}");
}
