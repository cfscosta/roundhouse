use super::form_choice_fields_app::{app, script};

#[test]
fn a_choice_field_names_and_marks_what_it_sends_as_rails_does() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("form choices passed"), "{}", run.stdout);
}
