//! What a has_many answers in the states its list can be in. The values
//! are ActiveRecord 8.1.4's answers to the same models. The list is read
//! in the app's own methods, where `books.order(…)` is rewritten to a query
//! on the owner's key: a call in the test's script asks the association's
//! proxy instead.

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##)
        .write("app/models/listing.rb", r##"module Listing
  extend ActiveSupport::Concern

  def opening(count)
    books.first(count).map(&:title)
  end

  def closing(count)
    books.last(count).map(&:title)
  end

  def shelve(title)
    books.build(title: title)
  end

  def stock(title)
    books.create!(title: title)
  end

  def take_in(book)
    books << book
  end
end
"##)
        .write("app/models/shelf.rb", r##"class Shelf < ApplicationRecord
  include Listing
  has_many :books

  def titles
    books.order(:title).map(&:title)
  end

  def long_titles
    books.where("pages >= 0").map(&:title)
  end

  def book_ids_now
    books.ids
  end

  def ensure_title(title)
    books.find_or_create_by(title: title)
  end

  def insist_on(title)
    books.create_or_find_by(title: title)
  end

  def add_long(title)
    books.where("pages >= 0").create(title: title)
  end

  def long_count_by_id
    Book.where(id: books.where("pages >= 0").select(:id)).count
  end

  def count_off_the_key
    books.unscope(where: :shelf_id).count
  end

  def long_list
    books.where("pages >= 0")
  end

  def insist_on_or_fail(title)
    books.create_or_find_by!(title: title)
  end

  def add_long_or_fail(title)
    books.where("pages >= 0").create!(title: title)
  end

  def first_titled(title)
    books.where(title: title).first_or_create!
  end

  def rename_all
    books.update_all(title: "renamed")
  end

  def rename_long
    books.where("pages >= 0").update_all(title: "renamed")
  end

  def drop_long
    books.where("pages >= 0").delete_all
  end

  def drop(title)
    books.delete_by(title: title)
  end

  def discard(title)
    books.destroy_by(title: title).length
  end

  def pages_from(start)
    books.sum(start) { |book| book.pages }
  end

  def titles_joined
    books.sum("") { |book| book.title }
  end

  def limited(limit, count)
    books.limit(limit).first(count).map(&:title)
  end

  def one_of(limit)
    book = books.limit(limit).first
    book.nil? ? "none" : book.title
  end

  def taken_of(limit)
    book = books.limit(limit).take
    book.nil? ? "none" : book.title
  end

  def found_of(limit)
    book = books.limit(limit).find_by(pages: 0..9)
    [book.nil? ? "none" : book.title, books.limit(limit).find_by!(pages: 2..9).title, Book.limit(limit).find_by!(title: "a").title]
  end
end
"##)
        .write("app/models/crate.rb", r##"class Crate < ApplicationRecord
  include Listing
  has_many :books
end
"##)
        .write("app/models/tray.rb", r##"class Tray < ApplicationRecord
  has_many :tags
  has_many :labels, class_name: "Tag", foreign_key: "tags.tray_id"

  def self.made_once
    create!(label: "made once")
  end

  def names
    tags.order(:name).map(&:name)
  end

  def label_names
    labels.order(:name).map(&:name)
  end

  def rename_all
    tags.update_all(name: "renamed")
  end
end
"##)
        .write("app/models/page.rb", r##"class Page < ApplicationRecord
  belongs_to :parent, class_name: "Page", optional: true
  has_many :children, class_name: "Page", foreign_key: :parent

  def child_titles
    children.order(:title).map(&:title)
  end
end
"##)
        .write("app/models/book.rb", r##"class Book < ApplicationRecord
  belongs_to :shelf, optional: true
  belongs_to :crate, optional: true
end
"##)
        .write("app/models/tag.rb", "class Tag < ApplicationRecord\n  def self.add(name)\n    create!(name: name)\n  end\nend\n")
        .write("app/models/probe.rb", r##"module Probe
  def self.orphans
    [Book, Tag, Shelf, Crate, Tray].each(&:delete_all)
    Book.create!(title: "orphan", pages: 5)
    Book.create!(title: "of a crate", pages: 6, crate: Crate.create!(label: "c"))
    Tag.create!(name: "loose")
  end

  def self.reads_of_unsaved
    shelf = Shelf.new
    [shelf.titles, shelf.long_titles, Tray.new.names]
  end

  def self.writes_of_unsaved
    shelf = Shelf.new
    [shelf.rename_all, shelf.rename_long, shelf.drop_long, shelf.drop("orphan"), shelf.discard("orphan"), Tray.new.rename_all]
  end

  def self.rows
    [Book.order(:id).map(&:title), Tag.order(:id).map(&:name)]
  end

  def self.subqueries_of_unsaved
    shelf = Shelf.new
    [shelf.long_count_by_id, shelf.count_off_the_key]
  end

  # `add` is a class method of Tag, called through the list of a record the call itself makes.
  def self.added_to_a_tray_made_there
    Tray.made_once.tags.add("added")
    [Tray.where(label: "made once").count, Tag.where(name: "added").where.not(tray_id: nil).count]
  end

  # `foreign_key: :parent` names the association on the other side, and its column is `parent_id`; "tags.tray_id" names the table too.
  def self.keys_written_otherwise
    root = Page.create!(title: "root")
    Page.create!(title: "leaf", parent: root)
    tray = Tray.create!(label: "labelled")
    Tag.create!(name: "on it", tray_id: tray.id)
    [root.child_titles, Page.new.child_titles, tray.label_names]
  end

  # A record given an id is not saved, and its list is that id's; the rows with no key are still asked for as such.
  def self.keys_that_do_find
    kept = Shelf.create!(label: "kept")
    Book.create!(title: "kept", pages: 7, shelf: kept)
    [Shelf.new(id: kept.id).titles, Book.where(shelf_id: nil).order(:id).map(&:title), kept.rename_all]
  end

  def self.three
    [Book, Tag, Shelf, Crate, Tray].each(&:delete_all)
    shelf = Shelf.create!(label: "three")
    [["a", 1], ["b", 2], ["c", 4]].each { |title, pages| Book.create!(title: title, pages: pages, shelf: shelf) }
    Shelf.find(shelf.id)
  end

  def self.sums(shelf)
    [shelf.pages_from(0), shelf.pages_from(10), shelf.titles_joined]
  end

  def self.limits(shelf)
    loaded = Book.order(:id).limit(3)
    loaded.load
    [shelf.limited(1, 2), shelf.limited(3, 2), shelf.limited(0, 2), Book.order(:id).limit(1).first(2).map(&:title),
      loaded.first(2).map(&:title), loaded.first(5).map(&:title), loaded.map(&:title)]
  end

  def self.below_one(shelf)
    loaded = Book.order(:id)
    loaded.load
    [shelf.limited(-1, 2), shelf.limited(2, -1), shelf.limited(0, 2), shelf.limited(2, 0), Book.order(:id).first(-1).map(&:title),
      Book.order(:id).limit(-1).first(2).map(&:title), loaded.first(-1).map(&:title)]
  end

  def self.openings_below_one(owner)
    got = [owner.opening(-1), owner.opening(0)]
    owner.shelve("x")
    got + [owner.opening(-1), owner.opening(0)]
  end

  def self.counted(owner)
    [owner.opening(1), owner.opening(2), owner.opening(9), owner.closing(1), owner.closing(2), owner.closing(9)]
  end

  def self.built_on(owner)
    owner.shelve("x")
    owner.shelve("y")
    counted(owner)
  end

  def self.crate_of_one
    crate = Crate.create!(label: "one")
    Book.create!(title: "only", pages: 1, crate: crate)
    Crate.find(crate.id)
  end

  # The owner is not saved in either, but has an id: one is given it, the other is destroyed.
  def self.owners_with_an_id
    crate = crate_of_one
    given = Crate.new(id: crate.id)
    crate.destroy
    [given.opening(2), given.closing(2), crate.opening(2), crate.closing(2)]
  end

  def self.built_on_a_given_id
    given = Crate.new(id: crate_of_one.id)
    given.shelve("x")
    [given.opening(9), given.closing(9)]
  end

  def self.created_on(owner)
    owner.stock("made")
    counted(owner)
  end

  def self.saved_on_unsaved
    crate = Crate.new
    crate.take_in(Book.create!(title: "saved", pages: 1))
    crate.shelve("x")
    counted(crate)
  end

  def self.newest_opening
    Shelf.order(:id).last.books.first(2).map(&:title)
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "shelves", force: :cascade do |t|
    t.string "label"
  end
  create_table "crates", force: :cascade do |t|
    t.string "label"
  end
  create_table "trays", force: :cascade do |t|
    t.string "label"
  end
  create_table "books", force: :cascade do |t|
    t.string "title"
    t.integer "pages"
    t.integer "shelf_id"
    t.integer "crate_id"
  end
  create_table "pages", force: :cascade do |t|
    t.string "title"
    t.integer "parent_id"
  end
  create_table "tags", force: :cascade do |t|
    t.string "name"
    t.integer "tray_id"
  end
end
"##)
}

const CREATES: &str = r##"Probe.orphans
shelf = nil
forms = {
  "create!" => -> { shelf.add_long_or_fail("written") },
  "find_or_create_by!" => -> { shelf.long_list.find_or_create_by!(title: "written") },
  "create_or_find_by!" => -> { shelf.insist_on_or_fail("written") },
  "first_or_create!" => -> { shelf.first_titled("written") },
}
[Shelf.new, Shelf.new(id: 77)].each do |owner|
  shelf = owner
  wrote = forms.reject do |_, form|
    form.call
    false
  rescue ActiveRecord::RecordNotSaved
    true
  end
  raise "#{wrote.keys.inspect} not refused with the id #{owner.id.inspect}, Rails refuses all" unless wrote.empty?
end
raise "rows #{Probe.rows.inspect}, Rails as they were" unless Probe.rows == [["orphan", "of a crate"], ["loose"]]
Book.none.create!(title: "of none")
Book.where(id: []).create!(title: "of no id")
Book.where(title: "merged").merge(shelf.long_list).create!
got = Book.order(:id).last(3).map(&:title)
raise "created #{got.inspect}, Rails [\"of none\", \"of no id\", \"merged\"]" unless got == ["of none", "of no id", "merged"]
puts "probe passed"
"##;

/// Every form that creates is refused on that list, and no other empty relation is: `none`, an empty `IN`, one it was
/// merged in. `first_or_create!` is the Ruby overlay's alone.
#[test]
fn nothing_is_created_through_the_list_of_an_unsaved_owner() {
    let run = app().run_ruby(CREATES);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

const UNSAVED: &str = r##"Probe.orphans
got = nil
log = Db.capture_sql { got = Probe.reads_of_unsaved }
raise "reads #{got.inspect}, Rails [[], [], []]" unless got == [[], [], []]
raise "an unsaved owner's list asks #{log.inspect}, Rails nothing" unless log.empty?
got = Shelf.new.book_ids_now
raise "ids #{got.inspect}, Rails []" unless got == []
got = Probe.writes_of_unsaved
raise "writes #{got.inspect}, Rails [0, 0, 0, 0, 0, 0]" unless got == [0, 0, 0, 0, 0, 0]
got = Probe.subqueries_of_unsaved
raise "subqueries #{got.inspect}, Rails [0, 0]" unless got == [0, 0]
refused = 0
begin
  Shelf.new.ensure_title("written")
rescue ActiveRecord::RecordNotSaved
  refused += 1
end
begin
  Shelf.new.insist_on("written")
rescue ActiveRecord::RecordNotSaved
  refused += 1
end
begin
  Shelf.new.add_long("written")
rescue ActiveRecord::RecordNotSaved
  refused += 1
end
begin
  Shelf.new.add_long_or_fail("written")
rescue ActiveRecord::RecordNotSaved
  refused += 1
end
raise "#{refused} creates of 4 refused, Rails 4" unless refused == 4
got = Probe.rows
raise "rows #{got.inspect}, Rails as they were" unless got == [["orphan", "of a crate"], ["loose"]]
got = Probe.keys_that_do_find
raise "keys #{got.inspect}, Rails [[\"kept\"], [\"orphan\", \"of a crate\"], 1]" unless got == [["kept"], ["orphan", "of a crate"], 1]
got = Probe.keys_written_otherwise
raise "keys written otherwise #{got.inspect}, Rails [[\"leaf\"], [], [\"on it\"]]" unless got == [["leaf"], [], ["on it"]]
got = Probe.added_to_a_tray_made_there
raise "trays and tags #{got.inspect}, Rails [1, 1]" unless got == [1, 1]
puts "probe passed"
"##;

/// The rows whose key is NULL belong to nobody, and an owner with no id is nobody's name: the reads found them, and the
/// writes changed and deleted them. Nothing is created there either: Rails raises.
#[test]
fn the_list_of_an_unsaved_owner_finds_no_rows_and_changes_none() {
    let run = app().run_ruby(UNSAVED);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn the_list_of_an_unsaved_owner_finds_no_rows_and_changes_none_on_spinel() {
    let run = app().run_spinel_with_db(UNSAVED);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

/// What `sum` is given beside a block is where it starts, a String too.
#[test]
fn a_sum_with_a_block_starts_from_its_argument() {
    app()
        .run_ruby(
            r##"got = Probe.sums(Probe.three)
raise "sums #{got.inspect}, Rails [7, 17, \"abc\"]" unless got == [7, 17, "abc"]
"##,
        )
        .assert_passes();
}

const LIMITS: &str = r##"shelf = Probe.three
got = Probe.limits(shelf)
want = [["a"], ["a", "b"], [], ["a"], ["a", "b"], ["a", "b", "c"], ["a", "b", "c"]]
raise "limits #{got.inspect}, Rails #{want.inspect}" unless got == want
log = Db.capture_sql { shelf.limited(3, 2) }
raise "first(2) of limit(3) reads more than two rows: #{log.inspect}" unless log.length == 1 && log[0].include?("LIMIT 2")
puts "probe passed"
"##;

/// The smaller of the two limits counts, and is asked of the table; a loaded relation answers from its rows.
#[test]
fn first_n_keeps_within_the_relations_own_limit() {
    let run = app().run_ruby(LIMITS);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn first_n_keeps_within_the_relations_own_limit_on_spinel() {
    let run = app().run_spinel_with_db(LIMITS);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

const BELOW_ONE: &str = r##"shelf = Probe.three
got = nil
log = Db.capture_sql { got = Probe.below_one(shelf) }
raise "a count or a limit below one: #{got.inspect}, Rails [] each time" unless got == [[]] * 7
raise "it asks for more than the relation loaded first: #{log.inspect}" unless log.length == 1
got = [shelf.one_of(-1), shelf.one_of(0), shelf.one_of(1), shelf.taken_of(0)]
raise "the first of limit(-1), limit(0), limit(1), a take: #{got.inspect}, Rails none, none, a, a" unless got == ["none", "none", "a", "a"]
got = [shelf.found_of(0), shelf.found_of(-1)]
raise "a find_by, as a take: #{got.inspect}, Rails [a, b, a] each time" unless got == [["a", "b", "a"]] * 2
got = [Probe.openings_below_one(shelf), Probe.openings_below_one(Shelf.new)]
raise "a has_many's, then with a record built: #{got.inspect}, Rails [] each time" unless got == [[[], [], [], []], [[], [], [], []]]
puts "probe passed"
"##;

/// The same count asked of the association's proxy, which the Ruby target alone has.
const PROXY_BELOW_ONE: &str = r##"got = [shelf.books.first(-1), shelf.books.first(0), shelf.books.first(1).map(&:title)]
raise "a proxy's first: #{got.inspect}, Rails [[], [], [a]]" unless got == [[], [], ["a"]]
"##;

/// `LIMIT -1` is every row to SQLite: a count or a limit below one asks for none.
#[test]
fn a_count_or_a_limit_below_one_answers_no_record() {
    let run = app().run_ruby(&format!("{BELOW_ONE}{PROXY_BELOW_ONE}"));
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_count_or_a_limit_below_one_answers_no_record_on_spinel() {
    let run = app().run_spinel_with_db(BELOW_ONE);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

const BUILT: &str = r##"shelf = Probe.three
got = nil
log = Db.capture_sql { got = shelf.opening(2) }
raise "nothing built: #{got.inspect}, #{log.inspect}" unless got == ["a", "b"] && log.length == 1 && log[0].include?("LIMIT 2")
log = Db.capture_sql { got = Probe.newest_opening }
raise "an owner that is a call: #{got.inspect}, #{log.inspect}" unless got == ["a", "b"] && log.length == 2
got = Probe.built_on(shelf)
want = [["a"], ["a", "b"], ["a", "b", "c", "x", "y"], ["y"], ["x", "y"], ["a", "b", "c", "x", "y"]]
raise "three and two built: #{got.inspect}, Rails #{want.inspect}" unless got == want
got = Probe.built_on(Probe.crate_of_one)
want = [["only"], ["only", "x"], ["only", "x", "y"], ["y"], ["x", "y"], ["only", "x", "y"]]
raise "one and two built: #{got.inspect}, Rails #{want.inspect}" unless got == want
got = Probe.built_on(Crate.new)
want = [["x"], ["x", "y"], ["x", "y"], ["y"], ["x", "y"], ["x", "y"]]
raise "an unsaved owner's: #{got.inspect}, Rails #{want.inspect}" unless got == want
got = Probe.owners_with_an_id
raise "a new owner given an id, a destroyed one: #{got.inspect}, Rails four times [\"only\"]" unless got == [["only"], ["only"], ["only"], ["only"]]
got = Probe.built_on_a_given_id
raise "one built on a new owner given an id: #{got.inspect}, Rails twice [\"only\", \"x\"]" unless got == [["only", "x"], ["only", "x"]]
got = Probe.created_on(Probe.crate_of_one)
want = [["only"], ["only", "made"], ["only", "made"], ["made"], ["only", "made"], ["only", "made"]]
raise "a record created on the list: #{got.inspect}, Rails #{want.inspect}" unless got == want
got = Probe.saved_on_unsaved
want = [["saved"], ["saved", "x"], ["saved", "x"], ["x"], ["saved", "x"], ["saved", "x"]]
raise "a saved record on an unsaved owner: #{got.inspect}, Rails #{want.inspect}" unless got == want
puts "probe passed"
"##;

/// The rows first, then the records built, `n` in all; with none built, the query is the counted one it was.
#[test]
fn first_n_and_last_n_count_the_records_built_on_the_list() {
    let run = app().run_ruby(BUILT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn first_n_and_last_n_count_the_records_built_on_the_list_on_spinel() {
    let run = app().run_spinel_with_db(BUILT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}
