use super::temporal_fields_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_date_or_time_field_writes_its_values_as_rails_does_natively() {
    let run = app().run_spinel_with_db(&script());
    run.assert_passes();
    assert!(run.stdout.contains("temporal fields passed"), "{}", run.stdout);
}
