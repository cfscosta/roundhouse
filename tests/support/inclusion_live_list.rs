//! Another owner's list with no fixed copy: `ConfigOperation` dispatches with a guarded `send`, and `Registry` appends to
//! its own. Answers are Rails 8.1.4.1's, which holds the same object, so a mode added later is in the set.

use super::emit_and_run;

const COLUMNS: &str = "create_table \"articles\", force: :cascade do |t|\n    t.string \"kind\"\n    t.string \"mode\"\n    t.string \"shade\"\n    t.string \"phase\"\n    t.string \"stage\"\n    t.string \"topic\"";

const MODEL: &str = r#"class Article < ApplicationRecord
  has_many :comments, dependent: :destroy
  validates :kind, inclusion: { in: ConfigOperation::KINDS }
  validates :mode, inclusion: { in: Registry::MODES }
  validates :shade, exclusion: { in: Registry::MODES }

  enum :phase, { open: "O", closed: "C" }
  enum :stage, { draft: "D", live: "L" }
  validates :phase, inclusion: { in: Registry::PHASES }, allow_nil: true
  validates :stage, exclusion: { in: -> { %w[live] } }
  validates :topic, inclusion: { in: Topics::ALL }, allow_nil: true

  def self.dispatch(kind) = ConfigOperation.run(kind, "x")
  def self.allow(mode) = Registry.add(mode)
  def self.open_phase(phase) = Registry.add_phase(phase)
"#;

const CONFIG_OPERATION: &str = r#"module ConfigOperation
  KINDS = %w[tool form].freeze

  def self.run(kind, payload)
    raise ArgumentError, "unknown: #{kind}" unless KINDS.include?(kind)

    send(kind, payload)
  end

  def self.tool(payload) = "tool #{payload}"
  def self.form(payload) = "form #{payload}"
end
"#;

const REGISTRY: &str = "class Registry\n  NAME = \"registry\"\nend\n\nclass Registry\n  MODES = %w[open]\n  PHASES = %w[open]\n\n  def self.add_phase(phase)\n    PHASES << phase\n  end\n\n  def self.add(mode)\n    MODES << mode\n  end\nend\n";

// Read after the models: only a helper changes `Topics::ALL`.
const TOPICS_HELPER: &str = "module TopicsHelper\n  def self.allow_topic(topic)\n    Topics::ALL << topic\n  end\nend\n";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", COLUMNS)
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n", MODEL)
        .write("app/models/config_operation.rb", CONFIG_OPERATION)
        .write("app/models/registry.rb", REGISTRY)
        .write("app/models/topics.rb", "module Topics\n  ALL = %w[news]\nend\n")
        .write("app/helpers/topics_helper.rb", TOPICS_HELPER)
}

pub const SCRIPT: &str = r##"
def errors_for(kind, mode, shade)
  article = Article.new(title: "Live", body: "A body long enough to validate.", kind: kind, mode: mode, shade: shade)
  article.valid?
  article.errors.to_a
end
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
check("dispatch", Article.dispatch("tool"), "tool x")
check("in both sets", errors_for("tool", "open", "late"), [])
check("in neither", errors_for("other", "late", "open"), ["Kind is not included in the list", "Mode is not included in the list", "Shade is reserved"])
Article.allow("late")
check("after the set grew", errors_for("form", "late", "late"), ["Shade is reserved"])
def enum_errors(phase, stage)
  article = Article.new(title: "Live", body: "A body long enough to validate.", kind: "tool", mode: "open", phase: phase, stage: stage)
  article.valid?
  article.errors.to_a
end
check("enum labels", enum_errors("open", "draft"), [])
check("enum labels not in the sets", enum_errors("closed", "live"), ["Phase is not included in the list", "Stage is reserved"])
Article.open_phase("closed")
check("after the labels grew", enum_errors("closed", "draft"), [])
check("topic not in the list", Article.new(title: "Live", body: "A body long enough to validate.", kind: "tool", mode: "open", topic: "blog").valid?, false)
TopicsHelper.allow_topic("blog")
check("after a helper added it", Article.new(title: "Live", body: "A body long enough to validate.", kind: "tool", mode: "open", topic: "blog").valid?, true)
puts "live in: passed"
"##;
