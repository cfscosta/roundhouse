//! A model with `accepts_nested_attributes_for` read its list again on every save, so a record it had just created
//! already held an empty one, and a child made after that was not in it. Rails reads nothing the save was not given:
//! the answers below are Rails 8.1.4's for the same script.

use super::emit_and_run;

const SCHEMA: &str = "ActiveRecord::Schema.define do\n  create_table(:owners) { |t| t.string :name }\n  create_table(:things) { |t| t.string :name; t.integer :views, default: 0; t.integer :owner_id }\nend\n";

const OWNER: &str = r##"class Owner < ApplicationRecord
  has_many :things
  accepts_nested_attributes_for :things, allow_destroy: true
end
"##;

const PROBE: &str = r##"class ListProbe
  def self.show(owner) = owner.things.map { |t| "#{t.name}:#{t.views}" }.join(",")
  def self.stored = Owner.find(Owner.create!(name: "x").id)

  def self.created
    owner = Owner.create!(name: "x")
    Thing.create!(owner: owner, name: "1")
    show(owner)
  end

  def self.updated
    owner = stored
    Thing.create!(owner: owner, name: "1")
    owner.update!(name: "y")
    Thing.create!(owner: owner, name: "2")
    show(owner)
  end

  def self.given
    owner = Owner.create!(name: "x", things_attributes: [{ name: "a" }])
    first = show(owner)
    owner.update!(things_attributes: [{ name: "b" }])
    first + " " + show(owner)
  end

  def self.changed
    owner = stored
    Thing.create!(owner: owner, name: "1", views: 3)
    owner.update!(things_attributes: [{ id: owner.things.first.id, views: 5 }, { name: "new" }])
    show(owner)
  end

  def self.removed
    owner = stored
    Thing.create!(owner: owner, name: "1")
    Thing.create!(owner: owner, name: "2")
    owner.update!(things_attributes: [{ id: owner.things.first.id, _destroy: "1" }])
    show(owner)
  end
end
"##;

const SCRIPT: &str = "out = [ListProbe.created, ListProbe.updated, ListProbe.given, ListProbe.changed, ListProbe.removed].join(\" | \")\n";
const EXPECTED: &str = "1:0 | 1:0,2:0 | a:0 a:0,b:0 | 1:5,new:0 | 2:0";

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/owner.rb", OWNER)
        .write("app/models/thing.rb", "class Thing < ApplicationRecord\n  belongs_to :owner\nend\n")
        .write("lib/list_probe.rb", PROBE)
}

#[test]
fn a_save_given_no_children_leaves_the_list_as_it_was() {
    app().run_ruby(&format!("{SCRIPT}raise out unless out == {EXPECTED:?}\n")).assert_passes();
}
