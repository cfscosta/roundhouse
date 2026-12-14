use super::{emit_and_run, string_remove};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn string_remove_takes_a_regexp_natively() {
    let run = emit_and_run::real_blog()
        .write("app/models/string_remove_probe.rb", string_remove::SOURCE)
        .run_spinel_slim(&["runtime/active_support_inflections", "runtime/inflector_ext"], string_remove::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("String remove emitted contract passed"));
}
