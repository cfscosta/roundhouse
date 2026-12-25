//! The native half of `support/find_or_create_scopes_app.rs`.

use super::find_or_create_scopes_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_find_or_create_left_to_the_runtime_answers_as_rails_natively() {
    let run = app().run_spinel_with_db(&script());
    run.assert_passes();
    assert!(run.stdout.contains("find-or-create scopes passed"), "{}", run.stdout);
}
