//! #2756: `as_json` and `to_json` read the permitted keys through an inherited helper of any name.
//! `tests/support/params_inherited_json_app.rs` holds the app and the script, `tests/spinel_toolchain/params_inherited_json.rs` its Spinel run.

use super::params_inherited_json_app::{app, SCRIPT};

#[test]
fn an_inherited_permit_helper_of_any_name_answers_its_json() {
    let run = app().run_ruby(&format!("require_relative \"app/controllers/probe_children_controller\"\n{SCRIPT}"));
    run.assert_passes();
    assert!(run.stdout.contains("inherited params json passed"), "{}", run.stdout);
}
