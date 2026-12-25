//! See `support/attribute_api_super_app.rs`.

use super::attribute_api_super_app::{SCRIPT, app};

#[test]
fn an_accessor_s_super_reaches_the_attribute() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("attribute super passed"), "{}", run.stdout);
}

/// Rails generates no accessor for an abstract class's attribute, so a `super` there raises, and here it still does.
#[test]
fn an_abstract_class_s_super_raises() {
    super::emit_and_run::real_blog()
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\n  attribute :shared, :string\n\n  def shared\n    super.to_s\n  end\nend\n",
        )
        .run_ruby("begin\n  Article.new.shared\nrescue NoMethodError => e\n  answer = e.message\nend\nraise answer.inspect unless answer.to_s.start_with?(\"super: no superclass method 'shared'\")\n")
        .assert_passes();
}
