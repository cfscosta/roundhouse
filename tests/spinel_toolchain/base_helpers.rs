use super::base_helpers_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn helpers_reached_from_a_model_answer_as_action_view_does_natively() {
    app().run_spinel(&script()).assert_passes();
}
