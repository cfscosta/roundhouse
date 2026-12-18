//! The native half of `emit_and_run::record_dup`.

use super::record_dup_app::{CALLBACK_SCRIPT, EDGES_SCRIPT, SCRIPT, STI_SCRIPT, app, callback_app, edges_app, sti_app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_records_dup_is_a_new_record_without_its_key_timestamps_or_associations_natively() {
    let run = app()
        .without_rbs("Spinel roots a splat-sent writer's element, an expression, for the handle-held `@body` the RBS seeds, and the C does not build; remove once matz/spinel#16361 is merged")
        .run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("dup passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_after_initialize_push_lands_on_the_copy_natively() {
    let run = callback_app()
        .without_rbs("Spinel roots a splat-sent writer's element, an expression, for the handle-held `@body` the RBS seeds, and the C does not build; remove once matz/spinel#16361 is merged")
        .run_spinel_with_db(CALLBACK_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("dup callback passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_dup_under_a_parent_model_clears_the_parents_association_natively() {
    let run = sti_app().run_spinel_with_db(STI_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("dup sti passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_dup_leaves_clone_peers_and_rollback_state_and_clears_the_declared_key_natively() {
    let run = edges_app()
        .without_rbs("Spinel roots a splat-sent writer's element, an expression, for the handle-held `@body` the RBS seeds, and the C does not build; remove once matz/spinel#16361 is merged")
        .run_spinel_with_db(EDGES_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("dup edges passed"), "{}", run.stdout);
}
