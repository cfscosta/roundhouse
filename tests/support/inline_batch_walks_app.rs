//! `Model.where(…).find_in_batches`, `find_each` and `in_batches` written inline walk the relation (#2465). The expected
//! values are Rails 8.1.4's. The conditions are literals, the ones that fold to SQL. Shared by `emit_and_run::inline_batch_walks` (ruby) and the Spinel lane.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table :entries do |t|\n    t.string :name\n    t.integer :rank\n  end\n  create_table :notes do |t|\n    t.integer :entry_id\n  end\nend\n")
        .write("app/models/note.rb", "class Note < ApplicationRecord\n  belongs_to :entry\nend\n")
        .write(
            "app/models/entry.rb",
            r#"class Entry < ApplicationRecord
  has_many :notes

  def self.batches
    out = []
    Entry.where(name: "a").find_in_batches(batch_size: 2) { |batch| out << batch.map(&:id) }
    out
  end

  def self.no_batches
    out = []
    Entry.where(name: "z").find_in_batches { |batch| out << batch.size }
    out
  end

  def self.each_id
    out = []
    Entry.where(name: "a").order(rank: :desc).find_each { |entry| out << entry.id }
    out
  end

  def self.every_id
    out = []
    Entry.all.find_each { |entry| out << entry.id }
    out
  end

  def self.rerank
    Entry.where(name: "a").in_batches(of: 2) { |entries| entries.update_all(rank: 9) }
    Entry.where(name: "a").pluck(:rank)
  end

  def self.batch_sizes(size)
    out = []
    Entry.where(name: "a").order(rank: :desc).in_batches(of: size) { |entries| out << entries.map { |entry| entry.id } }
    out
  end

  def self.joined_sizes
    out = []
    Entry.joins(:notes).in_batches(of: 1) { |entries| out << entries.map { |entry| entry.id }.uniq }
    out
  end

  def self.unsaved_ranks
    entries = Entry.where(name: "a").load
    entries.each { |entry| entry.rank = 70 }
    out = []
    entries.in_batches(of: 2) { |batch| batch.each { |entry| out << entry.rank } }
    out
  end

  def self.no_relations
    out = []
    Entry.where(name: "z").in_batches { |entries| out << entries.count }
    out
  end

  def self.clear(name)
    Entry.where(name: name).in_batches.delete_all
  end

  def self.held
    entries = Entry.where(name: "a")
    kept = entries
    kept = kept
    entries = kept
    out = []
    kept.find_each { |entries| out << entries.id }
    out
  end

  def self.nested
    out = []
    Entry.where(name: "a").find_each do |entry|
      Entry.where(name: "a").find_in_batches(batch_size: 2) { |batch| out << [entry.id, batch.size] }
    end
    out
  end
end
"#,
        )
}

pub const SCRIPT: &str = r##"
def same!(what, got, expected)
  raise "#{what}: #{got.inspect}, not #{expected.inspect}" unless got == expected
end

a = Entry.create!(name: "a", rank: 1).id
b = Entry.create!(name: "a", rank: 3).id
c = Entry.create!(name: "a", rank: 2).id
d = Entry.create!(name: "b", rank: 0).id
same!("find_in_batches", Entry.batches, [[a, b], [c]])
same!("find_in_batches of no row", Entry.no_batches.length, 0)
same!("find_each walks by id", Entry.each_id, [a, b, c])
same!("all.find_each", Entry.every_id, [a, b, c, d])
same!("find_each through a second local", Entry.held, [a, b, c])
same!("nested", Entry.nested, [[a, 2], [a, 1], [b, 2], [b, 1], [c, 2], [c, 1]])
same!("in_batches", Entry.rerank, [9, 9, 9])
same!("in_batches keeps the condition", Entry.find(d).rank, 0)
same!("in_batches of two, by id", Entry.batch_sizes(2), [[a, b], [c]])
same!("in_batches of one", Entry.batch_sizes(1), [[a], [b], [c]])
2.times { Note.create!(entry_id: a) }
Note.create!(entry_id: c)
same!("in_batches of a join", Entry.joined_sizes, [[a], [c]])
same!("in_batches of loaded records", Entry.unsaved_ranks, [70, 70, 70])
same!("in_batches of no row", Entry.no_relations.length, 0)
Entry.clear("a")
same!("in_batches.delete_all", Entry.all.map { |entry| entry.id }, [d])
puts "inline batch walks passed"
"##;
