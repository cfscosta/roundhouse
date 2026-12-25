//! `to_json` and `ActiveSupport::JSON.encode` go by the app's settings, as `render json:` did: an app on defaults before
//! 8.1 escapes U+2028 and U+2029, which end a line in older JavaScript. A Set is written as its Array, a Struct as its Hash.
//! The expected values are Active Support 8.1.4's with `escape_js_separators_in_json` on.

use super::emit_and_run;

const MODEL: &str = r##"
  def self.separators_got
    [
      { a: "x\u2028y\u2029<" }.to_json, "x\u2028y".to_json, ["x\u2028"].to_json, { "\u2028" => 1 }.to_json,
      ActiveSupport::JSON.encode({ a: "\u2028<" }), ERB::Util.json_escape("\u2028<a>&"), JSON.generate({ a: "\u2028<" }),
    ]
  end
"##;

pub const SCRIPT: &str = r##"want = [
  "{\"a\":\"x\\u2028y\\u2029\\u003c\"}", "\"x\\u2028y\"", "[\"x\\u2028\"]", "{\"\\u2028\":1}",
  "{\"a\":\"\\u2028\\u003c\"}", "\\u2028\\u003ca\\u003e\\u0026", "{\"a\":\"\u2028<\"}",
]
got = Article.separators_got
want.each_with_index { |value, i| raise "#{i}: want #{value}, got #{got[i]}" unless got[i] == value }
puts "separators passed"
"##;

/// Run on CRuby alone, whose overlay writes them.
pub const COLLECTIONS: &str = r##"
raise "set" unless Set.new([1, "<"]).to_json == "[1,\"\\u003c\"]" && { a: Set.new([1]) }.to_json == "{\"a\":[1]}"
at = Time.utc(2020, 1, 1)
raise "set of times" unless Set.new([at]).to_json == "[\"2020-01-01T00:00:00.000Z\"]" && { a: Set.new([at]) }.to_json == "{\"a\":[\"2020-01-01T00:00:00.000Z\"]}"
raise "struct of times" unless Struct.new(:a).new(at).to_json == "{\"a\":\"2020-01-01T00:00:00.000Z\"}"
raise "struct" unless Struct.new(:a, :b).new(1, "x").to_json == "{\"a\":1,\"b\":\"x\"}"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/application.rb", "config.load_defaults 8.1", "config.load_defaults 8.0")
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord\n{MODEL}"))
}
