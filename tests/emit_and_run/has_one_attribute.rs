//! A has_one given as an attribute (`Kit.create!(box: Box.new(size: 1))`), which was dropped with nothing reported:
//! Rails assigns it through the association's writer. The answers are ActiveRecord 8.1.4.1's.

use super::emit_and_run;

const PROBE: &str = r##"module Probe
  def self.check(label, got, want)
    raise "#{label}: #{got.inspect}, Rails #{want.inspect}" unless got == want
  end

  def self.saved(kit)
    kit = Kit.find(kit.id)
    [kit.box&.size, kit.lid&.size]
  end

  def self.run
    check("create!", saved(Kit.create!(name: "a", box: Box.new(size: 1), lid: Lid.new(size: 2))), [1, 2])

    attrs = { name: "b", box: Box.new(size: 3), lid: Lid.new(size: 4) }
    kit = Kit.new(attrs)
    check("new holds them", [kit.box.size, kit.lid.size, kit.box.new_record?, Box.count], [3, 4, true, 1])
    kit.save!
    check("saved with the owner", saved(kit), [3, 4])

    kit = Kit.new(name: "c")
    kit.assign_attributes(box: Box.new(size: 5), lid: Lid.new(size: 6))
    kit.save!
    check("assign_attributes", saved(kit), [5, 6])

    check("nil", saved(Kit.create!(name: "d", box: nil, lid: nil)), [nil, nil])

    kit = Kit.create!(name: "e")
    kit.update!(name: "f", box: Box.new(size: 7))
    check("update!", [kit.name, saved(kit)], ["f", [7, nil]])
    kit.update!(box: Box.new(size: 8))
    check("update! replaces it", [saved(kit), Box.where(size: 7).pluck(:kit_id)], [[8, nil], [nil]])

    kit = Kit.create!(name: "g", box: Box.create!(size: 9))
    check("an existing record", [saved(kit), Box.where(size: 9).count], [[9, nil], 1])
  end
end
"##;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/kit.rb", "class Kit < ApplicationRecord\n  has_one :box\n  has_one :lid, autosave: true\nend\n")
        .write("app/models/box.rb", "class Box < ApplicationRecord\n  belongs_to :kit, optional: true\nend\n")
        .write("app/models/lid.rb", "class Lid < ApplicationRecord\n  belongs_to :kit\nend\n")
        .write("app/models/probe.rb", PROBE)
        .write("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"kits\", force: :cascade do |t|\n    t.string \"name\"\n  end\n  create_table \"boxes\", force: :cascade do |t|\n    t.integer \"kit_id\"\n    t.integer \"size\"\n  end\n  create_table \"lids\", force: :cascade do |t|\n    t.integer \"kit_id\"\n    t.integer \"size\"\n  end\nend\n")
}

const SCRIPT: &str = "Probe.run\nputs \"probe passed\"\n";

#[test]
fn a_has_one_given_as_an_attribute_is_saved_with_its_owner() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_has_one_given_as_an_attribute_is_saved_on_spinel() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}
