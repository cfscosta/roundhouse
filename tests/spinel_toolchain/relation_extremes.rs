//! The native half of `support/relation_extremes_app.rs`.

use super::relation_extremes_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_extreme_behind_a_scope_answers_as_rails_does_natively() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("relation extremes passed"), "{}", run.stdout);
}
