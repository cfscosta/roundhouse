//! The Ruby half of `support/relation_extremes_app.rs`.

use super::relation_extremes_app::{SCRIPT, app};

#[test]
fn an_extreme_behind_a_scope_answers_as_rails_does() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("relation extremes passed"), "{}", run.stdout);
}
