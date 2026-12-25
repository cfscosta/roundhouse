//! The Spinel twin of `tests/emit_and_run/params_splat_lists.rs`.

use super::params_splat_lists_app::{app, SCRIPT};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn splatted_key_lists_and_merge_blocks_on_a_permit_answer_as_rails_natively() {
    let run = app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("params splat lists passed"), "{}", run.stdout);
}
