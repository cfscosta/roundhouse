//! The native half of `support/fields_for_partial_app.rs`.

use super::fields_for_partial_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_nested_builder_handed_to_a_partial_renders_as_rails_natively() {
    let run = app().run_spinel_with_db(&script());
    run.assert_passes();
    assert!(run.stdout.contains("fields_for partial passed"), "{}", run.stdout);
}
