use super::{emit_and_run, string_remove};

#[test]
fn string_remove_takes_a_regexp_in_emitted_ruby() {
    let run = emit_and_run::real_blog()
        .write("app/models/string_remove_probe.rb", string_remove::SOURCE)
        .run_ruby(string_remove::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("String remove emitted contract passed"));
}

#[test]
fn a_strict_target_refuses_string_remove_with_a_regexp() {
    let (_tree, errors) = emit_and_run::real_blog()
        .write("app/models/string_remove_probe.rb", string_remove::SOURCE)
        .emit(roundhouse::build_target::BuildTarget::Typescript);
    let refused = errors.iter().filter(|e| e.contains("String#remove with a Regexp not supported (strict targets)")).count();
    assert_eq!(refused, 3, "each Regexp call, not the String one, is refused:\n{}", errors.join("\n"));
}
