//! An optional block parameter the yield supplies (#2556). Answers are CRuby 4.0.9's.

use super::emit_and_run;

const GADGETS: &str = r#"module Gadgets
  def self.supplied(v) = v
  def self.maybe(v) = v
  def self.valued(v) = v
  def self.indexed(v) = v
  def self.whole(v) = v
  def self.lambda_row(v) = v
  def self.missing(v) = v

  def self.all = run({ "a" => 1 }, [%w[x y], %w[z]])

  def self.run(hash, pairs)
    out = []
    [[1, 2]].each { |first, second = ""| out << supplied(second) }
    pairs.each { |name, count = 7| out << maybe(count) }
    hash.each { |name, id = ""| out << valued(id) }
    [4].each_with_index { |x, i = ""| out << indexed(i) }
    hash.each { |pair = ""| out << whole(pair) }
    [[1, 2]].each(&->(row, extra = "none") { out << lambda_row(extra) })
    [1].each { |x, extra = "none"| out << missing(extra) }
    out
  end
end
"#;

pub const SCRIPT: &str = r#"
got = Gadgets.all
want = [2, "y", 7, 1, 0, ["a", 1], "none", "none"]
raise "optional: #{got.inspect}" unless got == want
puts "optional block params passed"
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/gadgets.rb", GADGETS)
}
