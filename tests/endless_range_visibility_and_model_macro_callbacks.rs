//! Endless range constants followed by bare visibility markers (`CONST = 400..\n\nprivate`)
//! and concern macros combining `define_method` with model declarations (e.g. `before_save`)
//! and unshadowed top-level app constants.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "articles", force: :cascade do |t|
    t.string "title", null: false
    t.string "search_key", default: "", null: false
  end
end
"#;

const NORMALIZER_RB: &str = r#"module TextNormalizer
  def self.searchable(text)
    text.to_s.strip.downcase
  end
end
"#;

const SEARCHABLE_CONCERN_RB: &str = r#"module SearchableKey
  extend ActiveSupport::Concern

  class_methods do
    def search_key_from(attribute)
      define_method(:refresh_search_key) { self.search_key = TextNormalizer.searchable(public_send(attribute)) }
      before_save :refresh_search_key
    end
  end
end
"#;

const ARTICLE_RB: &str = r#"class Article < ApplicationRecord
  include SearchableKey
  search_key_from :title
end
"#;

const RANGE_VISIBILITY_CONCERN_RB: &str = r#"module StatusRangeGuard
  extend ActiveSupport::Concern

  FAILURE_STATUSES = 400..

  private

  def failure_status?(code)
    FAILURE_STATUSES.cover?(code)
  end
end
"#;

const CHECKER_RB: &str = r#"class StatusChecker
  include StatusRangeGuard

  def failed?(code)
    failure_status?(code)
  end
end
"#;

#[test]
fn endless_range_before_bare_private_and_macro_with_callback_run() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/text_normalizer.rb", NORMALIZER_RB)
        .write("app/models/concerns/searchable_key.rb", SEARCHABLE_CONCERN_RB)
        .write("app/models/article.rb", ARTICLE_RB)
        .write("app/controllers/concerns/status_range_guard.rb", RANGE_VISIBILITY_CONCERN_RB)
        .write("app/models/status_checker.rb", CHECKER_RB)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .run_ruby(
            r#"
article = Article.create!(title: "  Hello World  ")
raise "search_key=#{article.search_key.inspect}" unless article.search_key == "hello world"
article.update!(title: "  Updated Title ")
raise "updated search_key=#{article.search_key.inspect}" unless article.search_key == "updated title"

raise "range" unless StatusRangeGuard::FAILURE_STATUSES == (400..)
checker = StatusChecker.new
raise "failed?(500)" unless checker.failed?(500) == true
raise "failed?(200)" unless checker.failed?(200) == false
raise "failure_status? must be private" if checker.respond_to?(:failure_status?)
puts "ok"
"#,
        )
        .assert_passes();
}

#[test]
fn macro_declines_when_app_constant_is_shadowed_on_includer() {
    let mut tree: std::collections::HashMap<std::path::PathBuf, Vec<u8>> = [
        ("db/schema.rb", SCHEMA),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n"),
        ("app/models/text_normalizer.rb", NORMALIZER_RB),
        ("app/models/concerns/searchable_key.rb", SEARCHABLE_CONCERN_RB),
        (
            "app/models/article.rb",
            "class Article < ApplicationRecord\n  TextNormalizer = :shadow\n  include SearchableKey\n  search_key_from :title\nend\n",
        ),
        ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
    ]
    .into_iter()
    .map(|(p, s)| (std::path::PathBuf::from(p), s.as_bytes().to_vec()))
    .collect();
    let _ = &mut tree;
    let err = roundhouse::ingest::ingest_app_from_tree(tree).unwrap_err();
    assert!(
        err.to_string().contains("search_key_from"),
        "expected shadowed constant to decline macro expansion, got: {err}"
    );
}
