use super::built_send_subclass_app::{app, SCRIPT};

#[test]
fn a_parents_module_sends_the_names_of_its_subclasses_columns() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("built send subclass passed"), "{}", run.stdout);
}

#[test]
fn a_value_read_by_the_same_name_is_read_without_a_send() {
    let (emitted, errors) = app().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let text = std::fs::read_to_string(emitted.join("app/models/copies_article.rb")).expect("the module");
    assert!(text.contains("self.body = article.body") && !text.contains("send("), "{text}");
}
