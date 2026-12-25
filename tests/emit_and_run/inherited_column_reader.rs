//! See `support/inherited_column_reader_app.rs`.

use super::inherited_column_reader_app::{SCRIPT, app};
use roundhouse::project::BuildTarget;

#[test]
fn an_inherited_method_wins_over_the_column_reader() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("inherited readers passed"), "{}", run.stdout);
}

#[test]
fn an_inherited_private_reader_is_private() {
    app()
        .run_ruby("begin\n  Widget.new(secret: \"x\").public_send(:secret)\nrescue NoMethodError => e\n  answer = e.message\nend\nraise answer.inspect unless answer.to_s.start_with?(\"private method 'secret' called\")\n")
        .assert_passes();
}

/// A target whose classes do not reach a parent's method by `super` gets the inherited body itself.
#[test]
fn a_strict_target_takes_the_inherited_body() {
    let (emitted, errors) = super::emit_and_run::real_blog()
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\n\n  def body\n    \"inherited body\"\n  end\nend\n",
        )
        .emit(BuildTarget::Go);
    assert!(errors.is_empty(), "{errors:#?}");
    let model = std::fs::read_to_string(emitted.join("app/v2/article.go")).expect("the emitted model");
    assert!(model.contains("func (self *Article) Body() string {\n\treturn \"inherited body\"\n}"), "{model}");
}
