//! `|id, *|` and `|id,|` take the first of the Array a block is given: the
//! unnamed rest was dropped, so the block took the Array itself. What is no
//! Array is the parameter's as it is, and `&lambda { |row, *| … }` takes
//! nothing apart. The script runs unchanged on Ruby 3.4, the page's test on
//! Rails 8.1.

use super::emit_and_run;

const PAGE: &str = r##"class Page
  def self.firsts(rows) = rows.map { |id, *| id }
  def self.heads(rows) = rows.map { |id,| id }
  def self.wholes(rows) = rows.map { |row| row }
  def self.named(rows) = rows.to_h { |id, *names| [ id, names ] }
  def self.each_first(rows)
    firsts = []
    rows.each { |id, *| firsts << id }
    firsts
  end

  def self.by_lambda(rows) = rows.map(&lambda { |row, *| row })
  def self.by_arrow(rows) = rows.map(&->(row, *) { row })
  def self.by_proc(rows) = rows.map(&proc { |id, *| id })

  define_method(:leaf, &->(row, *) { row })
  define_method(:sheet, &lambda { |row, *| row })
end
"##;

const SCRIPT: &str = r##"def check(label, ok)
  raise "#{label} differs from Ruby" unless ok
end
rows = [ [ 1, "a", "b" ], [ 2, "c", "d" ] ]
check("|id, *|", Page.firsts(rows) == [ 1, 2 ])
check("|id, *| of a Hash", Page.firsts({ k: 1 }) == [ :k ])
check("|id, *| of no Array", Page.firsts([ 3, 4 ]) == [ 3, 4 ])
check("|id, *| in each", Page.each_first(rows) == [ 1, 2 ])
check("|id,|", Page.heads(rows) == [ 1, 2 ])
check("|row|", Page.wholes(rows) == rows)
check("|id, *names|", Page.named(rows) == { 1 => [ "a", "b" ], 2 => [ "c", "d" ] })
check("&lambda { |row, *| }", Page.by_lambda(rows) == rows)
check("&->(row, *) { }", Page.by_arrow(rows) == rows)
check("&proc { |id, *| }", Page.by_proc(rows) == [ 1, 2 ])
check("define_method(&->(row, *) { })", [ Page.new.leaf(1, 2), Page.new.leaf([ 3, 4 ]) ] == [ 1, [ 3, 4 ] ])
check("define_method(&lambda { |row, *| })", [ Page.new.sheet(1, 2), Page.new.sheet([ 3, 4 ]) ] == [ 1, [ 3, 4 ] ])
puts "unnamed rest passed"
"##;

#[test]
fn an_unnamed_rest_takes_the_first_of_the_array() {
    let run = emit_and_run::empty_app().write("app/models/page.rb", PAGE).run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("unnamed rest passed"), "{}", run.stdout);
}

/// Jbuilder hands each element to the block as `map` does: a row is taken
/// apart, a record is not.
#[test]
fn a_jbuilder_list_takes_the_first_of_each_row() {
    const FILE: &str = "test/controllers/trips_controller_test.rb";
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/trips\", to: \"trips#index\", defaults: { format: :json }\n  get \"/trips/stops\", to: \"trips#stops\", defaults: { format: :json }\n",
        )
        .write(
            "app/controllers/trips_controller.rb",
            r##"class TripsController < ApplicationController
  before_action { @stops = [ [ "Ghent", 4 ], [ "Lille", 9 ] ] }

  def index
    @articles = Article.order(:id).limit(2)
  end

  def stops
  end
end
"##,
        )
        .write(
            "app/views/trips/index.json.jbuilder",
            r##"json.stops @stops do |town, *|
  json.town town
end
json.towns(@stops) { |town,| json.name town }
json.waits @stops do |town, *others|
  json.town town
  json.wait others.first
end
json.articles @articles do |article, *|
  json.title article.title
end
json.rows(@stops, &->(row, *) { json.row row })
"##,
        )
        .write(
            "app/views/trips/stops.json.jbuilder",
            r##"json.array! @stops do |town, *|
  json.town town
end
"##,
        )
        .write(
            FILE,
            r##"require "test_helper"

class TripsControllerTest < ActionDispatch::IntegrationTest
  test "a row gives its first, a record itself" do
    get "/trips"
    assert_response :success
    answer = JSON.parse(response.body)
    assert_equal [ { "town" => "Ghent" }, { "town" => "Lille" } ], answer["stops"]
    assert_equal [ { "name" => "Ghent" }, { "name" => "Lille" } ], answer["towns"]
    assert_equal [ { "town" => "Ghent", "wait" => 4 }, { "town" => "Lille", "wait" => 9 } ], answer["waits"]
    assert_equal Article.order(:id).limit(2).map { |article| { "title" => article.title } }, answer["articles"]
    assert_equal [ { "row" => [ "Ghent", 4 ] }, { "row" => [ "Lille", 9 ] } ], answer["rows"]
  end

  test "the whole answer is the list" do
    get "/trips/stops"
    assert_equal [ { "town" => "Ghent" }, { "town" => "Lille" } ], JSON.parse(response.body)
  end
end
"##,
        )
        .run_test(FILE)
        .assert_passes();
}

/// A lambda is handed the row whole and nothing beside it (`tail` is empty). The block written for it would take the
/// row apart, so a rest with a name stays refused there.
#[test]
fn a_lambda_with_a_named_rest_is_refused_in_a_jbuilder_list() {
    let (emitted, _) = emit_and_run::real_blog()
        .write("app/views/articles/rows.json.jbuilder", "json.array! @articles, &->(row, *tail) { json.row row.title; json.tail tail }\n")
        .write("app/views/articles/keyed.json.jbuilder", "json.rows(@articles, &lambda { |row, *tail| json.row row.title })\n")
        .emit(roundhouse::project::BuildTarget::Ruby);
    for view in ["rows", "keyed"] {
        let source = std::fs::read_to_string(emitted.join(format!("app/views/articles/{view}_json.rb"))).unwrap();
        assert!(source.contains("jbuilder call with unrecognised arguments not supported"), "{view}:\n{source}");
        assert!(!source.contains(".map"), "{view}:\n{source}");
    }
}
