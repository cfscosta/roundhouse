use super::temporal_fields_app::{app, script};

#[test]
fn a_date_or_time_field_writes_its_values_as_rails_does() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("temporal fields passed"), "{}", run.stdout);
}
