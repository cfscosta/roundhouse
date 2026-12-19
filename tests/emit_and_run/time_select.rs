//! The Ruby half of `support/time_select_app.rs`.

use super::time_select_app::{app, script};

#[test]
fn a_time_select_renders_as_rails_does() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("time_select passed"), "{}", run.stdout);
}

/// An option Rails reads at render that the lowering does not model is an error, not dropped markup.
#[test]
fn a_time_select_option_it_does_not_model_is_reported() {
    let (_, errors) = super::emit_and_run::real_blog()
        .edit("db/schema.rb", "    t.string \"title\"\n", "    t.string \"title\"\n    t.time \"starts_at\"\n")
        .write("app/views/articles/_form.html.erb", "<%= form_with(model: article) do |form| %><%= form.time_select :starts_at, minute_step: 15 %><% end %>\n")
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("form.time_select") && e.contains("minute_step")), "{errors:#?}");
}
