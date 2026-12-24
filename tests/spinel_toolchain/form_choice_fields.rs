use super::form_choice_fields_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_choice_field_names_and_marks_what_it_sends_as_rails_does_natively() {
    let run = app().run_spinel_with_db(&script());
    run.assert_passes();
    assert!(run.stdout.contains("form choices passed"), "{}", run.stdout);
}
