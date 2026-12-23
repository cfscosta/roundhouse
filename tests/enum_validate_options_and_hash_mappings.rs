//! `enum` `validate: { allow_nil: true }` / `{ allow_blank: true }` on String
//! mappings and constant-derived Hash `.keys` / `.values` / `.values.flatten`
//! enum mappings.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "jobs", force: :cascade do |t|
    t.string "kind", null: false
    t.string "stage"
    t.string "grade"
    t.string "note_tag"
    t.string "reason"
    t.string "category", null: false
    t.string "channel", null: false
  end
end
"#;

const JOB: &str = r#"class Job < ApplicationRecord
  class AuthError < StandardError; end
  class RateError < StandardError; end

  DEFAULTS = {
    "import" => { retries: 3 },
    "export" => { retries: 1 }
  }.freeze
  KINDS = DEFAULTS.keys.freeze

  CATEGORIES = {
    "alpha" => { weight: 1 },
    "beta" => { weight: 2 }
  }.freeze

  CHANNELS = {
    "mail" => %w[inbox digest],
    "chat" => %w[direct thread]
  }.freeze

  REASONS = {
    AuthError => "refused",
    RateError => "throttled"
  }.freeze

  enum :kind, KINDS.index_with(&:itself), validate: true
  enum :category, CATEGORIES.keys.index_with(&:itself), validate: true
  enum :channel, CHANNELS.values.flatten.index_by(&:itself), prefix: true, validate: true
  enum :reason, REASONS.values.index_by(&:itself), prefix: :failed_by, validate: { allow_nil: true }
  enum :stage, { draft: "draft", live: "live" }, validate: { allow_nil: true }
  enum :grade, { high: "H", low: "L" }, validate: { allow_nil: true }
  enum :note_tag, { urgent: "U", normal: "N" }, validate: { allow_blank: true }

  def default_retries
    DEFAULTS.fetch(kind)[:retries]
  end

  def category_weight
    CATEGORIES.fetch(category)[:weight]
  end

  def reason_for(err)
    REASONS.fetch(err.class)
  end

  def channel_group(group)
    CHANNELS.fetch(group)
  end
end
"#;

#[test]
fn enum_hash_derived_mappings_and_validate_allow_nil_allow_blank_run() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/job.rb", JOB)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .run_ruby(
            r#"
# All 4 Hash-derived enum mappings generate full enum surface (plural, predicates, scopes)
raise "kinds" unless Job.kinds == { "import" => "import", "export" => "export" }
raise "categories" unless Job.categories == { "alpha" => "alpha", "beta" => "beta" }
raise "channels" unless Job.channels == { "inbox" => "inbox", "digest" => "digest", "direct" => "direct", "thread" => "thread" }
raise "reasons" unless Job.reasons == { "refused" => "refused", "throttled" => "throttled" }

# Valid record with nil optional allow_nil / allow_blank enums
j = Job.create!(kind: :import, category: :alpha, channel: :inbox)
raise "expected valid" unless j.valid? && j.import? && j.channel_inbox? && j.stage.nil? && j.grade.nil? && j.reason.nil?
raise "default_retries" unless j.default_retries == 3

# allow_nil: true accepts nil and "" (coerced to nil on nullable enum), rejects unknown and whitespace
j.stage = nil
raise "stage nil should be valid" unless j.valid?
j.stage = ""
raise "stage empty should be valid" unless j.valid?
j.stage = "live"
raise "stage live should be valid" unless j.valid? && j.live?
j.stage = "bogus"
raise "stage bogus must be invalid" if j.valid?
j.stage = "   "
raise "stage whitespace must be invalid with allow_nil" if j.valid?
j.stage = nil

# Non-identity mapping `{ high: "H", low: "L" }` with allow_nil: true must STILL reject unknown "bogus"
j.grade = :high
raise "grade high valid" unless j.valid? && j.grade == "high"
j.grade = nil
raise "grade nil valid" unless j.valid?
j.grade = "bogus"
raise "non-identity grade bogus must be invalid" if j.valid?
j.grade = nil

# allow_blank: true accepts nil, "", and whitespace, still rejects unknown "bogus"
j.note_tag = "   "
raise "note_tag blank should be valid with allow_blank" unless j.valid?
j.note_tag = :urgent
raise "note_tag urgent valid" unless j.valid? && j.note_tag == "urgent"
j.note_tag = "bogus"
raise "note_tag bogus must be invalid even with allow_blank" if j.valid?
j.note_tag = nil

# reason (derived from REASONS.values) with allow_nil: true
j.reason = :refused
raise "reason refused valid" unless j.valid? && j.failed_by_refused?
j.reason = "bogus"
raise "reason bogus must be invalid" if j.valid?

puts "ok"
"#,
        )
        .assert_passes();
}

#[test]
fn enum_validate_options_refuse_unsupported_keys_and_integer_allow_nil() {
    use std::collections::HashMap;
    use std::path::PathBuf;

    let tree = |model_src: &str| -> HashMap<PathBuf, Vec<u8>> {
        HashMap::from([
            (PathBuf::from("db/schema.rb"), SCHEMA.as_bytes().to_vec()),
            (
                PathBuf::from("app/models/application_record.rb"),
                b"class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n".to_vec(),
            ),
            (PathBuf::from("app/models/job.rb"), model_src.as_bytes().to_vec()),
        ])
    };

    // Integer enum with allow_nil: true stays unmodeled (not added to enum_validated)
    let int_app = roundhouse::ingest::ingest_app_from_tree(tree(
        "class Job < ApplicationRecord\n  enum :stage, { a: 0, b: 1 }, validate: { allow_nil: true }\nend\n",
    ))
    .expect("ingests with warning");
    let job = int_app.models.iter().find(|m| m.name.0.as_str() == "Job").unwrap();
    assert!(!job.enum_validated.iter().any(|c| c.as_str() == "stage"));

    // Unsupported option key (`if:`) stays unmodeled
    let if_app = roundhouse::ingest::ingest_app_from_tree(tree(
        "class Job < ApplicationRecord\n  enum :stage, { a: 'a', b: 'b' }, validate: { if: :active? }\n  def active? = true\nend\n",
    ))
    .expect("ingests with warning");
    let job = if_app.models.iter().find(|m| m.name.0.as_str() == "Job").unwrap();
    assert!(!job.enum_validated.iter().any(|c| c.as_str() == "stage"));
}
