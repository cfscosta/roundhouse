use super::data_attribute_app::{app, script};

#[test]
fn data_values_and_blocks_are_written_as_rails_writes_them() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("data attributes passed"), "{}", run.stdout);
}
