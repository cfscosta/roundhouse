use super::model_markup_app::{app, script};

#[test]
fn html_a_model_marks_shows_as_rails_shows_it() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("model markup passed"), "{}", run.stdout);
}
