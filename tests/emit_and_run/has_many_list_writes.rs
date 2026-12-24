//! What writing through a has_many leaves in the tables. The values are
//! ActiveRecord 8.1.4's, for the same models. The calls are in the app's
//! own methods, where `tags.where(…)` is rewritten to a query on the
//! owner's key; a parameter's list is the association's proxy.

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##)
        .write("app/models/tray.rb", r##"class Tray < ApplicationRecord
  has_many :tags

  def self.made_once
    create!(label: "made once")
  end
end
"##)
        .write("app/models/tag.rb", r##"class Tag < ApplicationRecord
  belongs_to :tray, optional: true

  def self.add(name)
    create!(name: name)
  end

  def self.named(name)
    where(name: name)
  end
end
"##)
        .write("app/models/probe.rb", r##"module Probe
  def self.clean
    [Tag, Tray].each(&:delete_all)
  end

  # How many trays there are once the call has run, and whether the tag it made is the tray's.
  def self.one_tray(tag)
    got = [Tray.count, tag.tray_id == Tray.order(:id).last.id]
    clean
    got
  end

  def self.made_through_a_call
    got = [one_tray(Tray.made_once.tags.add("a"))]
    got << one_tray(Tray.made_once.tags.named("b").create!)
    got << one_tray(Tray.made_once.tags.where(name: "c").create)
    got << one_tray(Tray.made_once.tags.find_or_create_by(name: "d"))
    got << one_tray(Tray.made_once.tags.create!(name: "e"))
    got << one_tray(Tray.made_once.tags.build(name: "f"))
    got
  end

  def self.trays_after(answer)
    got = [answer, Tray.count]
    clean
    got
  end

  def self.read_through_a_call
    got = [trays_after(Tray.made_once.tags.order(:name).map(&:name).length)]
    got << trays_after(Tray.made_once.tags.named("b").count)
    got << trays_after(Tray.made_once.tags.where(name: "c").exists? ? 1 : 0)
    got << trays_after(Tray.made_once.tags.sum(:id))
    got << trays_after(Tray.made_once.tags.first(2).length)
    got << trays_after(Tray.made_once.tags.size)
    got
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "trays", force: :cascade do |t|
    t.string "label"
  end
  create_table "tags", force: :cascade do |t|
    t.string "name"
    t.integer "tray_id"
  end
end
"##)
}

const ONCE: &str = r##"Probe.clean
got = Probe.made_through_a_call
raise "trays made, the tag on it: #{got.inspect}, Rails [1, true] each time" unless got == [[1, true]] * 6
got = Probe.read_through_a_call
raise "rows read, trays made: #{got.inspect}, Rails [0, 1] each time" unless got == [[0, 1]] * 6
puts "probe passed"
"##;

/// An owner that is a call runs once, however many times the query names it.
#[test]
fn an_owner_that_is_a_call_runs_once() {
    let run = app().run_ruby(ONCE);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn an_owner_that_is_a_call_runs_once_on_spinel() {
    let run = app().run_spinel_with_db(ONCE);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}
