//! Validation options computed from constants and Durations (#2734). Answers are ActiveRecord 8.1.4's for the same models.

use super::emit_and_run;

const SCHEMA: &str = "ActiveRecord::Schema.define do\n  create_table \"widgets\", force: :cascade do |t|\n    t.string \"phase\"\n    t.string \"label\"\n    t.string \"kind\"\n    t.string \"face\"\n    t.string \"stage\"\n    t.string \"shout\"\n    t.integer \"elapsed_ms\"\n    t.integer \"window\"\n    t.integer \"pause\"\n  end\nend\n";

const WIDGET: &str = r#"class Widget < ApplicationRecord
  PHASES = %i[lobby scoring reveal].freeze
  LABELS = { draft: "Draft", live: "Live" }.freeze
  TRANSITIONS = { draft: "draft", live: "live" }.freeze
  KINDS = TRANSITIONS.keys
  STAGES = TRANSITIONS.keys.map(&:to_s).freeze
  NUMBERS = [1, 2, 3].freeze
  UNSURE = "unsure".freeze
  FACES = [*NUMBERS.map(&:to_s), UNSURE].freeze
  SHOUTS = STAGES.map(&:upcase).freeze
  WINDOW = 1.day

  validates :phase, inclusion: { in: PHASES.map(&:to_s) }
  validates :label, inclusion: { in: LABELS.values }
  validates :kind, inclusion: { in: KINDS }
  validates :face, inclusion: { in: FACES }
  validates :stage, exclusion: { in: STAGES }
  validates :shout, inclusion: { in: SHOUTS }
  validates :elapsed_ms, numericality: { less_than_or_equal_to: 1.day.in_milliseconds }
  validates :window, numericality: { in: 1.hour..WINDOW }
  validates :pause, comparison: { less_than: WINDOW.in_milliseconds }
end
"#;

pub const SCRIPT: &str = r#"
def problems(phase, label, kind, face, stage, shout, elapsed, window, pause)
  w = Widget.new
  w.phase = phase
  w.label = label
  w.kind = kind
  w.face = face
  w.stage = stage
  w.shout = shout
  w.elapsed_ms = elapsed
  w.window = window
  w.pause = pause
  w.valid?
  w.errors.to_a
end
listed = "is not included in the list"
got = problems("lobby", "Live", "draft", "3", "other", "LIVE", 86_400_000, 3600, 86_399_999)
raise "accepted: #{got.inspect}" unless got == ["Kind #{listed}"]
got = problems("Lobby", "live", "x", "4", "live", "live", 86_400_001, 86_401, 86_400_000)
want = ["Phase #{listed}", "Label #{listed}", "Kind #{listed}", "Face #{listed}", "Stage is reserved", "Shout #{listed}",
  "Elapsed ms must be less than or equal to 86400000", "Window must be in 3600..86400", "Pause must be less than 86400000"]
raise "refused: #{got.inspect}" unless got == want
puts "computed options passed"
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/widget.rb", WIDGET)
}
