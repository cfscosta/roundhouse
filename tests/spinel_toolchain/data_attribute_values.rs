use super::data_attribute_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn data_values_and_blocks_are_written_as_rails_writes_them_natively() {
    let run = app().run_spinel_with_db(&script());
    run.assert_passes();
    assert!(run.stdout.contains("data attributes passed"), "{}", run.stdout);
}
