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
        .write("app/models/card.rb", r##"class Card < Paper
  has_many :taggings, foreign_key: :sheet_id, dependent: :destroy

  def add_named(name)
    tags.find_or_create_by(name: name)
  end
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
  has_many :taggings, autosave: true
  has_many :tags, through: :taggings
  has_many :links
  has_many :topics, through: :links

  def make(form)
    case form
    when "create" then tags.create(name: "x")
    when "create!" then tags.create!(name: "x")
    when "where" then tags.where(pages: 1).create!(name: "x")
    when "find_or_create_by" then tags.find_or_create_by(name: "x")
    else tags.create_or_find_by(name: "x")
    end
  end

  def tag_names
    tags.map(&:name)
  end

  def add_named(name)
    tags.create(name: name)
  end

  def add_named!(name)
    tags.create!(name: name)
  end

  def add_topic(title, live)
    topics.create!(title: title, live: live)
  end

  def places
    taggings.map(&:place)
  end
end
"##)
        .write("app/models/link.rb", r##"class Link < ApplicationRecord
  belongs_to :article
  belongs_to :topic
end
"##)
        .write("app/models/topic.rb", r##"class Topic < ApplicationRecord
  default_scope { where(live: true) }
end
"##)
        .write("app/models/memo.rb", r##"class Memo < Note
end
"##)
        .write("app/models/note.rb", r##"class Note < ApplicationRecord
  has_many :taggings, as: :subject
  has_many :tags, through: :taggings

  def add_named(name)
    tags.create(name: name)
  end
end
"##)
        .write("app/models/paper.rb", r##"class Paper < ApplicationRecord
  self.abstract_class = true
  has_many :taggings, foreign_key: :sheet_id
  has_many :tags, through: :taggings
end
"##)
        .write("app/models/binder.rb", r##"class Binder < ApplicationRecord
  self.abstract_class = true
  has_many :taggings, foreign_key: :sheet_id
  has_many :tags, through: :taggings
  has_many :marked, through: :taggings, source: :tag
end
"##)
        .write("app/models/page.rb", r##"class Page < Binder
  has_many :tags, foreign_key: :sheet_id

  def add_named(name)
    tags.find_or_create_by(name: name)
  end

  def add_marked(name)
    marked.create!(name: name)
  end
end
"##)
        .write("app/models/sheet.rb", r##"class Sheet < Paper
  has_many :tags, foreign_key: :sheet_id

  def add_named(name)
    tags.find_or_create_by(name: name)
  end
end
"##)
        .write("app/models/tagging.rb", r##"class Tagging < ApplicationRecord
  belongs_to :article, optional: true
  belongs_to :subject, polymorphic: true, optional: true
  belongs_to :tag
  validate :a_tag_it_takes

  def a_tag_it_takes
    errors.add(:tag, "is refused") if tag&.name == "refused"
  end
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
  validates :name, presence: true
  after_create :undo_some

  def undo_some
    raise ActiveRecord::Rollback if name == "undone"
  end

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
    [Book, Tagging, Tag, Link, Shelf, Crate, Article, Note, Sheet, Page, Card, Tray].each(&:delete_all)
    Topic.unscoped.delete_all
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

  # The article's tags before and after, both read off the same article, and the rows that are its own.
  def self.joined_by(form)
    article = Article.create!
    got = [article.tag_names, article.taggings.size]
    article.make(form)
    got += [article.tag_names, article.taggings.size, Tag.count]
    row = Tagging.find_by(article_id: article.id)
    got << (row.nil? ? "no row" : Tag.find(row.tag_id).name)
    clean
    got
  end

  def self.joined_once
    article = Article.create!
    2.times { article.make("find_or_create_by") }
    got = [Tag.count, Tagging.count]
    clean
    got
  end

  # A tag that is not valid, and a tag whose join is not.
  def self.joined_or_nothing
    article = Article.create!
    got = [article.add_named("").new_record?, Tag.count, Tagging.count]
    begin
      article.add_named!("refused")
      got << "saved"
    rescue ActiveRecord::RecordInvalid
      got << "refused"
    end
    got += [Tag.count, Tagging.count, article.add_named("undone").new_record?, Tag.count, Tagging.count]
    clean
    got
  end

  # A topic its model's default scope leaves out is the article's too.
  def self.joined_out_of_scope
    article = Article.create!
    article.add_topic("in", true)
    article.add_topic("out", false)
    got = [Topic.unscoped.count, Link.where(article_id: article.id).count]
    clean
    got
  end

  # Lists loaded before the call have the new record and its row after it, and a row changed meanwhile keeps its change.
  def self.joined_once_loaded
    id = Article.create!.id
    Article.find(id).add_named("a")
    article = Article.includes(:tags, :taggings).find(id)
    article.add_named("b")
    got = [article.tag_names, article.places]
    article = Article.includes(:taggings).find(id)
    article.taggings.first.place = "kept"
    article.add_named("c")
    got << article.places
    article.save!
    got << Tagging.order(:id).map(&:place)
    clean
    got
  end

  def self.joined_to(note)
    note.add_named("x")
    row = Tagging.order(:id).last
    got = row.nil? ? ["no row"] : [row.subject_type, row.subject_id == note.id, row.article_id.nil?, Note.find(note.id).tags.count]
    clean
    got
  end

  # A list its class declares again is not the joined one its parent declares. Another list of the parent's is still
  # joined, and so is a list whose `through:` alone is declared again.
  def self.declared_again
    sheet = Sheet.create!
    sheet.add_named("x")
    got = [Tagging.count, Tag.where(sheet_id: sheet.id).count]
    clean
    page = Page.create!
    page.add_named("x")
    page.add_marked("y")
    got << Tagging.where(sheet_id: page.id).count
    clean
    card = Card.create!
    card.add_named("x")
    got << Tagging.where(sheet_id: card.id).count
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
  create_table "notes", force: :cascade do |t|
    t.string "label"
    t.string "type"
  end
  create_table "cards", force: :cascade do |t|
    t.string "label"
  end
  create_table "pages", force: :cascade do |t|
    t.string "label"
  end
  create_table "sheets", force: :cascade do |t|
    t.string "label"
  end
  create_table "links", force: :cascade do |t|
    t.integer "article_id"
    t.integer "topic_id"
  end
  create_table "topics", force: :cascade do |t|
    t.string "title"
    t.boolean "live", default: true
  end
  create_table "books", force: :cascade do |t|
    t.string "title"
    t.integer "pages"
    t.integer "shelf_id"
    t.string "crate_code"
  end
  create_table "taggings", force: :cascade do |t|
    t.integer "article_id"
    t.string "subject_type"
    t.integer "subject_id"
    t.integer "tag_id"
    t.integer "sheet_id"
    t.string "place", default: "none"
  end
  create_table "tags", force: :cascade do |t|
    t.string "name"
    t.integer "pages"
    t.integer "tray_id"
    t.integer "sheet_id"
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

const JOINED: &str = r##"Probe.clean
Probe::FORMS.each do |form|
  got = Probe.joined_by(form)
  raise "#{form}: #{got.inspect}, Rails [[], 0, [x], 1, 1, x]" unless got == [[], 0, ["x"], 1, 1, "x"]
end
got = Probe.joined_once
raise "found the second time: #{got.inspect}, Rails [1, 1]" unless got == [1, 1]
got = Probe.joined_or_nothing
raise "a tag or a join not valid, a tag undone: #{got.inspect}, Rails [true, 0, 0, refused, 0, 0, true, 0, 0]" unless got == [true, 0, 0, "refused", 0, 0, true, 0, 0]
got = Probe.joined_out_of_scope
raise "out of the default scope: #{got.inspect}, Rails [2, 2]" unless got == [2, 2]
got = Probe.joined_once_loaded
raise "loaded before: #{got.inspect}, Rails [[a, b], [none, none], [kept, none, none], [kept, none, none]]" unless got == [["a", "b"], ["none", "none"], ["kept", "none", "none"], ["kept", "none", "none"]]
got = [Probe.joined_to(Note.create!), Probe.joined_to(Memo.create!)]
raise "a polymorphic join: #{got.inspect}, Rails [Note, true, true, 1] twice" unless got == [["Note", true, true, 1]] * 2
got = Probe.declared_again
raise "declared again: #{got.inspect}, Rails [0, 1, 1, 1]" unless got == [0, 1, 1, 1]
puts "probe passed"
"##;

/// `first_or_create`, which the Ruby target alone has.
const PROXY_JOINED: &str = r##"article = Article.create!
2.times { article.tags.where(name: "x").first_or_create }
got = [Tag.count, Tagging.where(article_id: article.id).count]
raise "first_or_create, twice: #{got.inspect}, Rails [1, 1]" unless got == [1, 1]
"##;

/// A record created through a has_many `through:` is its owner's by the join's row: both are saved, or neither is.
#[test]
fn a_record_created_through_a_join_is_saved_with_its_row() {
    let run = app().run_ruby(&format!("{JOINED}{PROXY_JOINED}"));
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_record_created_through_a_join_is_saved_with_its_row_on_spinel() {
    let run = app().run_spinel_with_db(JOINED);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}
