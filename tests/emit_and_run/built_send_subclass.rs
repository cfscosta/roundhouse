use super::built_send_subclass_app::{app, SCRIPT};

#[test]
fn a_parents_module_sends_the_names_of_its_subclasses_columns() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("built send subclass passed"), "{}", run.stdout);
}
