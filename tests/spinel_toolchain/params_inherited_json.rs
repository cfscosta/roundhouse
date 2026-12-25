//! The Spinel twin of `tests/emit_and_run/params_inherited_json.rs`.

use super::params_inherited_json_app::{app, SCRIPT};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_inherited_permit_helper_of_any_name_answers_its_json_natively() {
    let run = app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("inherited params json passed"), "{}", run.stdout);
}
