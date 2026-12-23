use super::core_ext_calls_app::{app, SCRIPT};

#[test]
fn array_string_hash_and_integer_core_ext_answer_as_rails_does() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("core ext calls passed"), "{}", run.stdout);
}
