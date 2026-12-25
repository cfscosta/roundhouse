//! `Rails.cache` goes by the options an entry is given, and files a name as Rails does. `force: true` answered the old
//! value, `namespace:` was one namespace for all, and a count written before `increment` was not counted from.
//! The expected values are Active Support 8.1.4's MemoryStore's.

use super::emit_and_run;

const MODEL: &str = r##"
  def self.cache_got
    c = Rails.cache
    [
      [c.write("i", 1), c.increment("i"), c.increment("i", 5), c.decrement("i"), c.read("i")],
      [c.write("text", "5"), c.increment("text", 2), c.read("text")],
      [c.write("nil", nil), c.exist?("nil"), c.exist?("none")],
      [c.write(["p", 1], "joined"), c.read("p/1"), c.write({ b: 2, a: 1 }, "pairs"), c.read("a=1/b=2")],
      [c.write("ns", "v", namespace: "x"), c.read("ns"), c.read("ns", namespace: "x")],
      [c.write("h", { a: [1, 2] }), c.read("h"), c.delete("h"), c.delete("h")],
      [c.write("once", 1, unless_exist: true), c.write("once", 2, unless_exist: true), c.read("once")],
      [c.write("over", "text"), c.write("over", 2), c.read("over"), c.write("over", "text"), c.read("over")],
      [c.write("m1", 1), c.write("m2", "2"), c.read_multi("m1", "m2", "m3"), c.delete_multi(["m1", "m3"])],
      [c.write("w1", 1), c.write("w2", "2"), c.delete_matched(/\Aw/) && nil, c.read("w1"), c.read("w2")],
      [c.fetch("force", force: true) { "1" }, c.fetch("force", force: true) { "2" }],
      [c.fetch("in", namespace: "a") { "1" }, c.fetch("in", namespace: "b") { "2" }],
      [c.write("both", 1), c.write("both", "2", expires_in: 0.02), c.read("both"), sleep(0.03) && nil, c.read("both")],
      [c.write("pre1", 1, namespace: "a"), c.write("pre1", 1, namespace: -> { "b" }), c.delete_matched(/^pre/, namespace: "a") && nil,
       c.read("pre1", namespace: "a"), c.read("pre1", namespace: "b")],
      [c.write("due", 1, expires_at: Time.now + 0.02), c.read("due"), sleep(0.03) && nil, c.read("due")],
      [c.write("late", 1, expires_in: 0.001), sleep(0.02) && nil, c.read("late")],
    ]
  end

  def self.cache_fetched
    c = Rails.cache
    [
      [c.fetch("name") { |name| name + "?" }, c.fetch("name") { "again" }],
      [c.fetch("skip", skip_nil: true) { nil }, c.fetch("skip") { 2 }, c.fetch("skip") { 3 }],
      [c.fetch("v", version: 1) { "a" }, c.fetch("v", version: 2) { "b" }, c.read("v", version: 1)],
      [c.fetch("short") { |_name, options| options.expires_in = 0.001; 1 }, sleep(0.02) && nil, c.read("short")],
      [c.fetch(["pair", 1]) { "1" }, c.read("pair/1"), c.fetch_multi("pair/1", "pair/2") { |name| name }],
    ]
  end
"##;

pub const SCRIPT: &str = r##"want = [
  [true, 2, 7, 6, 6], [true, 7, 7], [true, true, false], [true, "joined", true, "pairs"], [true, nil, "v"],
  [true, { a: [1, 2] }, true, false], [true, false, 1], [true, true, 2, true, "text"],
  [true, true, { "m1" => 1, "m2" => "2" }, 1], [true, true, nil, nil, nil], ["1", "2"], ["1", "2"],
  [true, true, "2", nil, nil], [true, true, nil, nil, 1], [true, 1, nil, nil], [true, nil, nil],
]
got = Article.cache_got
want.each_with_index { |value, i| raise "#{i}: want #{value.inspect}, got #{got[i].inspect}" unless got[i] == value }
puts "cache entries passed"
"##;

/// What the block answered is kept on CRuby alone; Spinel's `fetch` runs it each time.
pub const FETCHED: &str = r##"
want = [["name?", "name?"], [nil, 2, 2], ["a", "b", nil], [1, nil, nil], ["1", "1", { "pair/1" => "1", "pair/2" => "pair/2" }]]
got = Article.cache_fetched
want.each_with_index { |value, i| raise "fetch #{i}: want #{value.inspect}, got #{got[i].inspect}" unless got[i] == value }
article = Article.create!(title: "A cached record", body: "Long enough a body")
other = Article.create!(title: "Another record", body: "Long enough a body")
raise "two records" unless [Rails.cache.fetch(article) { "a" }, Rails.cache.fetch(other) { "b" }] == ["a", "b"]
raise "same version" unless Rails.cache.fetch(Article.find(article.id)) { "c" } == "a"
article.update!(updated_at: Time.now + 3600)
raise "new version" unless Rails.cache.fetch(Article.find(article.id)) { "c" } == "c"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/environments/test.rb", "config.cache_store = :null_store", "config.cache_store = :memory_store")
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord\n{MODEL}"))
}
