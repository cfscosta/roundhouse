use super::emit_and_run;
use super::temporal_bounds_app::{app, render, script};
use roundhouse::project::BuildTarget;

#[test]
fn a_string_bound_is_written_in_the_fields_format() {
    app().run_ruby(&script()).assert_passes();
}

// Not in the shared script: only CRuby has `DateTime.parse`.
#[test]
fn a_bound_in_words_is_read_as_rails_reads_it_on_ruby() {
    let want = "[4]<input max=\"2026-01-05T00:00:00\" value=\"2026-11-01T09:30:15\" type=\"datetime-local\" name=\"entry[at_time]\" id=\"entry_at_time\" />\n";
    app().run_ruby(&render("\"Jan 5 2026\"", want)).assert_passes();
}

#[test]
fn a_bound_with_no_lowering_is_refused() {
    let errors = |field: &str, target: BuildTarget| {
        emit_and_run::real_blog()
            .edit("app/views/articles/_form.html.erb", "    <%= form.label :body %>\n", &format!("    <%= {field} %>\n    <%= form.label :body %>\n"))
            .emit(target)
            .1
    };
    let words = errors("form.datetime_local_field :created_at, min: \"Jan 5 2026\"", BuildTarget::Ruby);
    assert!(words.iter().any(|e| e.contains("`min:`")), "{words:?}");
    let number = errors("form.datetime_local_field :created_at, max: article.id", BuildTarget::Ruby);
    assert!(number.iter().any(|e| e.contains("`max:`")), "{number:?}");
    let elsewhere = errors("form.date_field :title, min: article.title", BuildTarget::Typescript);
    assert!(elsewhere.iter().any(|e| e.contains("form.date_field")), "{elsewhere:?}");
}
