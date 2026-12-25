//! The Ruby half of `support/find_or_create_scopes_app.rs`.

use super::find_or_create_scopes_app::{app, script};

#[test]
fn a_find_or_create_left_to_the_runtime_answers_as_rails() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("find-or-create scopes passed"), "{}", run.stdout);
}

/// The strict targets keep the report the runtime's answer took off the Ruby family.
#[test]
fn a_strict_target_still_reports_one() {
    let (_tree, errors) = app().emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("find-or-create")), "{errors:#?}");
}
