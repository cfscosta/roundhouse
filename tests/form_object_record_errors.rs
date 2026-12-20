//! A form object over records it holds in `attr_accessor`s: it delegates
//! to them, and collects their errors into its own with `errors.import`.
//! The shape is mei's `PostForm`.
#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "topics", force: :cascade do |t|
    t.string "title"
  end
  create_table "posts", force: :cascade do |t|
    t.string "content"
    t.integer "topic_id"
  end
end
"#;

const FORM: &str = r#"class PostForm
  include ActiveModel::Model

  attr_accessor :topic, :post
  delegate :title, :shout, to: :topic
  delegate :content, to: :post

  def valid?
    validity = true
    errors.clear
    [post, topic].each do |object|
      if !object.valid?
        validity = false
        object.errors.each do |error|
          errors.import(error)
        end
      end
    end
    validity
  end
end
"#;

fn app(form: &str) -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write(
            "app/models/topic.rb",
            "class Topic < ApplicationRecord\n  has_many :posts\n  validates :title, presence: true\n\n  def shout\n    \"#{title}!\"\n  end\nend\n",
        )
        .write("app/models/post.rb", "class Post < ApplicationRecord\n  validates :content, presence: true\nend\n")
        .write("app/models/post_form.rb", form)
}

#[test]
fn a_form_object_delegates_to_its_accessors_and_imports_their_errors() {
    let run = app(FORM).run_ruby(
        r#"form = PostForm.new(topic: Topic.new(title: "Hi"), post: Post.new(content: "Body"))
raise "delegated: #{[form.title, form.shout, form.content].inspect}" unless [form.title, form.shout, form.content] == ["Hi", "Hi!", "Body"]
raise "valid: #{form.errors.inspect}" unless form.valid?
form.topic = Topic.new(title: "")
form.post = Post.new(content: "")
2.times do
  raise "should be invalid" if form.valid?
  raise "messages: #{form.errors.inspect}" unless form.errors == ["Content can't be blank", "Title can't be blank"]
  attributes = form.error_details.map { |e| e.attribute }
  raise "details: #{attributes.inspect}" unless attributes == ["content", "title"]
end
form.topic = Topic.new(title: "Back")
form.post = Post.new(content: "Again")
raise "still invalid" unless form.valid? && form.errors.empty?
puts "form object passed"
"#,
    );
    run.assert_passes();
    assert!(run.stdout.contains("form object passed"));
}

/// `attr_writer` alone gives the delegate nothing to read.
#[test]
fn a_delegate_to_a_writer_only_attribute_stays_an_error() {
    let errors = app("class PostForm\n  include ActiveModel::Model\n  attr_writer :topic\n  delegate :title, to: :topic\nend\n").check_errors();
    assert!(errors.iter().any(|e| e.contains("delegate")), "{errors:?}");
}

/// The untyped object may be an instance of a class whose `errors` is a
/// record's, handed on: it has no `error_details` to iterate, so the
/// import stays refused rather than failing as it runs.
#[test]
fn an_import_stays_an_error_beside_another_class_that_answers_errors() {
    let errors = app(FORM)
        .write("app/models/wrapper.rb", "class Wrapper\n  def initialize(topic)\n    @topic = topic\n  end\n\n  def errors\n    @topic.errors\n  end\nend\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("import")), "{errors:?}");
}

/// The name rebound in the block is not what the collection yielded.
#[test]
fn an_import_of_a_rebound_name_stays_an_error() {
    let errors = app(&FORM.replace("          errors.import(error)\n", "          error = topic.wrap(error)\n          errors.import(error)\n")).check_errors();
    assert!(errors.iter().any(|e| e.contains("import")), "{errors:?}");
}

/// A tableless model's own `errors` hands on another's too, while its
/// `error_details` stay empty: iterating those would lose the errors.
#[test]
fn an_import_stays_an_error_beside_a_model_that_overrides_errors() {
    let errors = app(FORM)
        .write("app/models/draft.rb", "class Draft\n  include ActiveModel::Model\n  attr_accessor :topic\n\n  def errors\n    topic.errors\n  end\nend\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("import")), "{errors:?}");
}

/// An `errors` of Strings cannot be what `import` takes, so it is no rival.
#[test]
fn an_import_is_grounded_beside_a_class_whose_errors_are_strings() {
    let errors = app(FORM)
        .write("app/models/importer.rb", "class Importer\n  def errors\n    [\"bad row\"]\n  end\nend\n")
        .check_errors();
    assert!(errors.is_empty(), "{errors:?}");
}
