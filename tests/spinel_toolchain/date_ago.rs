//! The native half of `support/date_ago_app.rs`.

use super::date_ago_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn ago_and_since_answer_as_rails_natively() {
    let run = app().run_spinel_with_db(&script());
    run.assert_passes();
    assert!(run.stdout.contains("ago and since passed"), "{}", run.stdout);
}
