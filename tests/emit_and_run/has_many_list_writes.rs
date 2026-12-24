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
        .write("app/models/making.rb", r##"module Making
  extend ActiveSupport::Concern

  def make(form)
    case form
    when "create" then books.create(title: "x")
    when "create!" then books.create!(title: "x")
    when "where" then books.where(pages: 1).create!(title: "x")
    when "find_or_create_by" then books.find_or_create_by(title: "x")
    else books.create_or_find_by(title: "x")
    end
  end
end
"##)
        .write("app/models/shelf.rb", r##"class Shelf < ApplicationRecord
  include Making
  has_many :books
end
"##)
        .write("app/models/crate.rb", r##"class Crate < ApplicationRecord
  include Making
  has_many :books, primary_key: :code, foreign_key: :crate_code
end
"##)
        .write("app/models/book.rb", r##"class Book < ApplicationRecord
  belongs_to :shelf, optional: true
end
"##)
        .write("app/models/article.rb", r##"class Article < ApplicationRecord
  has_many :taggings
  has_many :tags, through: :taggings

  def make(form)
    case form
    when "create" then tags.create(name: "x")
    when "create!" then tags.create!(name: "x")
    when "where" then tags.where(pages: 1).create!(name: "x")
    when "find_or_create_by" then tags.find_or_create_by(name: "x")
    else tags.create_or_find_by(name: "x")
    end
  end
end
"##)
        .write("app/models/tagging.rb", r##"class Tagging < ApplicationRecord
  belongs_to :article
  belongs_to :tag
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
  FORMS = ["create", "create!", "where", "find_or_create_by", "create_or_find_by"]

  def self.clean
    [Book, Tagging, Tag, Shelf, Crate, Article, Tray].each(&:delete_all)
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

  # How many of the forms the owner's list refuses, and how many rows they leave.
  def self.refusals(owner)
    refused = 0
    FORMS.each do |form|
      begin
        owner.make(form)
      rescue ActiveRecord::RecordNotSaved
        refused += 1
      end
    end
    got = [refused, Book.count + Tag.count]
    clean
    got
  end

  def self.destroyed(owner)
    owner.destroy
    owner
  end

  def self.on_unsaved_owners
    got = [refusals(Shelf.new), refusals(Shelf.new(id: 77)), refusals(destroyed(Shelf.create!))]
    got += [refusals(Crate.new), refusals(Crate.new(code: "k")), refusals(destroyed(Crate.create!(code: "k")))]
    got + [refusals(Article.new), refusals(Article.new(id: 77)), refusals(destroyed(Article.create!))]
  end

  def self.on_saved_owners
    [refusals(Shelf.create!), refusals(Crate.create!(code: "k"))]
  end

  def self.fresh
    Shelf.new
  end

  def self.kept
    Shelf.create!
  end

  # Under a `rescue` modifier the record is still the value, and an owner that is not there is still rescued.
  def self.under_a_rescue
    made = kept.books.create!(title: "x") rescue nil
    missing = Shelf.find(0).books.create!(title: "x") rescue nil
    refused = fresh.books.create!(title: "x") rescue nil
    got = [made.nil? ? "nothing" : made.title, missing.nil?, refused.nil?, Book.count]
    clean
    got
  end

  # Saved after its list was read; and a call's list written while another's record is being made.
  def self.saved_in_time
    shelf = Shelf.new(id: 77)
    list = shelf.books.where(pages: 1)
    shelf.save!
    got = [list.create!(title: "x").shelf_id]
    outer = kept.books.create!(title: kept.books.create!(title: "inner").title + " one")
    got += [outer.title, Book.find_by(title: "inner").shelf_id - outer.shelf_id]
    clean
    got
  end

  # An owner that is a call, and a through list kept in a local.
  def self.on_other_owners
    refused = 0
    begin
      fresh.books.create!(title: "x")
    rescue ActiveRecord::RecordNotSaved
      refused += 1
    end
    begin
      fresh.books.where(pages: 1).create!(title: "x")
    rescue ActiveRecord::RecordNotSaved
      refused += 1
    end
    article = Article.new
    list = article.tags
    begin
      list.create!(name: "x")
    rescue ActiveRecord::RecordNotSaved
      refused += 1
    end
    got = [refused, Book.count + Tag.count]
    clean
    got
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "trays", force: :cascade do |t|
    t.string "label"
  end
  create_table "shelves", force: :cascade do |t|
    t.string "label"
  end
  create_table "crates", force: :cascade do |t|
    t.string "code"
  end
  create_table "articles", force: :cascade do |t|
    t.string "name"
  end
  create_table "books", force: :cascade do |t|
    t.string "title"
    t.integer "pages"
    t.integer "shelf_id"
    t.string "crate_code"
  end
  create_table "taggings", force: :cascade do |t|
    t.integer "article_id"
    t.integer "tag_id"
  end
  create_table "tags", force: :cascade do |t|
    t.string "name"
    t.integer "pages"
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

const REFUSED: &str = r##"Probe.clean
got = Probe.on_unsaved_owners
raise "new, given an id, destroyed: #{got.inspect}, Rails [5, 0] each time" unless got == [[5, 0]] * 9
got = Probe.on_other_owners
raise "a call's, a local's: #{got.inspect}, Rails [3, 0]" unless got == [3, 0]
got = Probe.under_a_rescue
raise "under a rescue: #{got.inspect}, Rails [x, true, true, 1]" unless got == ["x", true, true, 1]
got = Probe.saved_in_time
raise "saved once read, one in another: #{got.inspect}, Rails [77, inner one, 1]" unless got == [77, "inner one", 1]
got = Probe.on_saved_owners
raise "saved: #{got.inspect}, Rails [0, 4] each time" unless got == [[0, 4]] * 2
puts "probe passed"
"##;

/// The lists of owners of more than one class, which the Ruby target alone answers with the association's proxy.
const PROXY_REFUSED: &str = r##"def add_to(owner)
  owner.books.where(pages: 1).create!(title: "x")
  "written"
rescue ActiveRecord::RecordNotSaved
  "refused"
end
got = [Shelf.new(id: 77), Crate.new(code: "k"), Shelf.create!, Crate.create!(code: "k")].map { |owner| add_to(owner) }
raise "a proxy's: #{got.inspect}, Rails refused, refused, written, written" unless got == ["refused", "refused", "written", "written"]
"##;

/// Rails creates through the list of a saved owner alone: a new one may have an id or a key, and a destroyed one has both.
#[test]
fn nothing_is_created_through_the_list_of_an_owner_that_is_not_saved() {
    let run = app().run_ruby(&format!("{REFUSED}{PROXY_REFUSED}"));
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn nothing_is_created_through_the_list_of_an_owner_that_is_not_saved_on_spinel() {
    let run = app().run_spinel_with_db(REFUSED);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}
