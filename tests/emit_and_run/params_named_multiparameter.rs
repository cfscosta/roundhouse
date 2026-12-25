use super::emit_and_run;
use super::params_named_multiparameter_app::{SCRIPT, SERVER, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_permitted_multiparameter_key_keeps_its_name_in_the_hash() {
    app().run_ruby(&format!("require File.expand_path(\"app/controllers/gizmos_controller\", Dir.pwd)\n{SCRIPT}{SERVER}")).assert_passes();
}

#[test]
fn a_named_part_of_a_models_attribute_is_refused() {
    let (_, errors) = emit_and_run::real_blog()
        .edit("db/schema.rb", "    t.string \"title\"\n", "    t.string \"title\"\n    t.date \"published_on\"\n")
        .edit("app/controllers/articles_controller.rb", "[ :title, :body ]", "[ :title, :body, :\"published_on(1i)\" ]")
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("published_on(1i)") && e.contains("permit `:published_on`")), "{errors:?}");
}
