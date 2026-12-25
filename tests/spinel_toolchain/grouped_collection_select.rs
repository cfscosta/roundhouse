//! The native half of `support/grouped_collection_select_app.rs`.

use super::grouped_collection_select_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_grouped_collection_select_renders_as_rails_natively() {
    let run = app().run_spinel_with_db(&script());
    run.assert_passes();
    assert!(run.stdout.contains("grouped selects passed"), "{}", run.stdout);
}
