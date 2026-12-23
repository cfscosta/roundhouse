use super::core_ext_calendar_app::{app, SCRIPT};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn calendar_text_and_number_core_ext_answer_as_rails_does_natively() {
    let run = app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("core ext calendar passed"), "{}", run.stdout);
}
