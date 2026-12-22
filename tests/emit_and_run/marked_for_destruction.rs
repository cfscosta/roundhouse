//! `mark_for_destruction`: the owner's save destroys a marked child of an autosaving association, without
//! validating it. The answers are ActiveRecord 8.1.4.1's.

use super::emit_and_run;

const PROBE: &str = r##"module Probe
  def self.check(label, got, want)
    raise "#{label}: #{got.inspect}, Rails #{want.inspect}" unless got == want
  end

  def self.kit
    kit = Kit.create!(name: "radio")
    3.times { |i| Part.create!(kit_id: kit.id, code: "p#{i}") }
    2.times { |i| Label.create!(kit_id: kit.id, text: "l#{i}") }
    Kit.find(kit.id)
  end

  def self.run
    k = kit
    check("unmarked", k.parts.map { |part| part.marked_for_destruction? }, [false, false, false])
    k.parts.each { |part| part.mark_for_destruction if part.code == "p1" }
    k.parts.each { |part| part.code = "" if part.marked_for_destruction? }
    check("marked alone destroys nothing", Part.where(kit_id: k.id).count, 3)
    check("unmarked ones", k.parts.reject(&:marked_for_destruction?).map(&:code), ["p0", "p2"])
    check("a marked one is not validated", k.valid?, true)
    check("save", k.save, true)
    check("destroyed", Part.where(kit_id: k.id).order(:id).pluck(:code), ["p0", "p2"])
    check("gone from the collection", k.parts.map(&:code), ["p0", "p2"])

    built = k.parts.build(code: "new")
    built.mark_for_destruction
    check("save beside a built one", k.save, true)
    check("the built one is not saved", [built.new_record?, Part.where(kit_id: k.id).count, k.parts.size], [true, 2, 2])

    k = kit
    k.parts_attributes = [{ id: k.parts.first.id, _destroy: "1" }]
    check("_destroy marks", k.parts.map { |part| part.marked_for_destruction? }, [true, false, false])
    k.save!
    check("_destroy destroys once", [Part.where(kit_id: k.id).count, Part.gone.count("p0")], [2, 1])

    k = kit
    k.labels.each { |label| label.mark_for_destruction }
    k.labels.build(text: "built").mark_for_destruction
    check("no autosave", [k.save, Label.where(kit_id: k.id).count], [true, 3])

    part = Part.first
    part.mark_for_destruction
    check("reload takes the mark off", part.reload.marked_for_destruction?, false)

    k = kit
    k.create_box!(size: 3)
    k = Kit.find(k.id)
    k.box.mark_for_destruction
    k.save!
    check("has_one", [k.box.destroyed?, Box.where(kit_id: k.id).count], [true, 0])

    seal = Seal.create!(kit: kit)
    seal = Seal.find(seal.id)
    kit_id = seal.kit_id
    seal.kit.mark_for_destruction
    seal.save!
    check("belongs_to", [seal.kit_id, Kit.exists?(kit_id)], [nil, false])
  end
end
"##;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/kit.rb", "class Kit < ApplicationRecord\n  has_many :parts\n  has_many :labels\n  has_one :box, autosave: true\n  accepts_nested_attributes_for :parts, allow_destroy: true\nend\n")
        .write("app/models/part.rb", "class Part < ApplicationRecord\n  GONE = []\n  belongs_to :kit\n  validates :code, presence: true\n  after_destroy { GONE << (code_was || code) }\n\n  def self.gone\n    GONE\n  end\nend\n")
        .write("app/models/label.rb", "class Label < ApplicationRecord\n  belongs_to :kit\nend\n")
        .write("app/models/box.rb", "class Box < ApplicationRecord\n  belongs_to :kit\nend\n")
        .write("app/models/seal.rb", "class Seal < ApplicationRecord\n  belongs_to :kit, autosave: true, optional: true\nend\n")
        .write("app/models/probe.rb", PROBE)
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema.define do\n  create_table \"kits\", force: :cascade do |t|\n    t.string \"name\"\n  end\n  create_table \"parts\", force: :cascade do |t|\n    t.integer \"kit_id\"\n    t.string \"code\"\n  end\n  create_table \"labels\", force: :cascade do |t|\n    t.integer \"kit_id\"\n    t.string \"text\"\n  end\n  create_table \"boxes\", force: :cascade do |t|\n    t.integer \"kit_id\"\n    t.integer \"size\"\n  end\n  create_table \"seals\", force: :cascade do |t|\n    t.integer \"kit_id\"\n  end\nend\n",
        )
}

const SCRIPT: &str = "Probe.run\nputs \"probe passed\"\n";

#[test]
fn an_owner_destroys_the_children_marked() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn an_owner_destroys_the_children_marked_on_spinel() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
fn a_strict_target_reports_the_mark() {
    let (_, errors) = app().emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("ActiveRecord::Base#mark_for_destruction")), "{errors:#?}");
}
