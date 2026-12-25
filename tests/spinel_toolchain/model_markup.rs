use super::model_markup_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn html_a_model_marks_shows_as_rails_shows_it_natively() {
    let run = app().run_spinel_with_db(&script());
    run.assert_passes();
    assert!(run.stdout.contains("model markup passed"), "{}", run.stdout);
}
