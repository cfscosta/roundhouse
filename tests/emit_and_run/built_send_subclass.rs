use super::built_send_subclass_app::{app, SCRIPT};

#[test]
fn a_parents_module_sends_the_names_of_its_subclasses_columns() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("built send subclass passed"), "{}", run.stdout);
}

#[test]
fn a_value_sent_the_same_name_is_sent_the_arms() {
    let (emitted, errors) = app().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let text = std::fs::read_to_string(emitted.join("app/models/copies_article.rb")).expect("the module");
    assert!(["article.body", "article.send(:body)", "article.__send__(:body)"].iter().any(|read| text.contains(&format!("self.body = {read}"))) && !text.contains("send(name)"), "{text}");
}
