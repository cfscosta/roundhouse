//! `constructor_extend_forwardable`'s program run on Spinel.

#[path = "support/scratch.rs"]
mod scratch;
#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

include!("constructor_extend_forwardable/shared.rs");

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_class_extending_forwardable_binds_keywords_on_spinel() {
    let run = app("extend Forwardable").run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("forwardable constructor passed"), "{}", run.stdout);
}

