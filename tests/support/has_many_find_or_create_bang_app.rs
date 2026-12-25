//! `find_or_create_by!(association: record)` on a has_many and in a scope body (#2768). The expected values are Rails
//! 8.1.4's. Shared by `emit_and_run::has_many_find_or_create_bang` (ruby) and the Spinel lane.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema.define do\n  create_table :rooms do |t|\n    t.string :name\n  end\n  create_table :acts do |t|\n    t.string :name\n  end\n  create_table :scores do |t|\n    t.integer :room_id\n    t.integer :act_id\n    t.integer :points\n  end\nend\n",
        )
        .write("app/models/act.rb", "class Act < ApplicationRecord\nend\n")
        .write(
            "app/models/score.rb",
            r#"class Score < ApplicationRecord
  belongs_to :room
  belongs_to :act
  validates :points, numericality: { less_than: 100 }, allow_nil: true

  def self.record(act)
    find_or_create_by!(act: act)
  end
end
"#,
        )
        .write(
            "app/models/room.rb",
            r#"class Room < ApplicationRecord
  has_many :scores
  has_many :acts, through: :scores

  def score_for(act)
    scores.find_or_create_by!(act: act)
  end

  def pointed(act, points)
    score = scores.find_or_create_by!(act: act, points: points)
    score.id
  end

  def recorded(act)
    scores.record(act)
  end
end
"#,
        )
}

pub const SCRIPT: &str = r##"
def same!(what, got, expected)
  raise "#{what}: #{got.inspect}, not #{expected.inspect}" unless got == expected
end

room = Room.create!(name: "r")
other = Room.create!(name: "o")
act = Act.create!(name: "a")
theirs = other.score_for(act)
score = room.score_for(act)
raise "found another room's row" if score.id == theirs.id
same!("persisted", score.persisted?, true)
same!("act_id", score.act_id, act.id)
same!("room_id", score.room_id, room.id)
same!("found again", room.score_for(act).id, score.id)
same!("through a class method", room.recorded(act).id, score.id)
pointed = room.pointed(act, 7)
raise "ignored a condition" if pointed == score.id
same!("both conditions", room.pointed(act, 7), pointed)
same!("rows", Score.count, 3)
begin
  room.pointed(act, 500)
  raise "an invalid record did not raise"
rescue ActiveRecord::RecordInvalid
end
begin
  Room.new(name: "n").score_for(act)
  raise "an unsaved owner did not raise"
rescue ActiveRecord::RecordNotSaved
end
same!("rows after the refusals", Score.count, 3)
puts "has_many find_or_create_by! passed"
"##;
