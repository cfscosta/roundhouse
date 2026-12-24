use super::built_send_subclass_app::{app, SCRIPT};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_parents_module_sends_the_names_of_its_subclasses_columns_on_spinel() {
    let run = app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("built send subclass passed"), "{}", run.stdout);
}
