//! `with_index` chained onto a blockless Hash method (#2573). Answers are CRuby 4.0.9's.

use super::emit_and_run;

const GADGET: &str = r##"module Gadget
  KINDS = { "a" => 1, "b" => 2 }
  ORDER = KINDS.transform_values.with_index { |_v, i| i }
  FROM = KINDS.transform_values.with_index(5) { |v, i| v * i }
  NAMES = KINDS.transform_keys.with_index { |k, i| "#{k}#{i}" }
  HEAD = KINDS.select.with_index { |(_k, _v), i| i == 0 }

  def self.first(k) = ORDER.fetch(k, 0)
  def self.from(k) = FROM.fetch(k, 0) + 1
  def self.names = NAMES.keys.map(&:upcase)
  def self.head = HEAD.size
  def self.early = KINDS.transform_values.with_index { |v, i| next 9 if i == 0; v }
end
"##;

pub const SCRIPT: &str = r#"
got = [Gadget.first("b"), Gadget.first("z"), Gadget.from("b"), Gadget.names, Gadget.head, Gadget.early]
want = [1, 0, 13, ["A0", "B1"], 1, { "a" => 9, "b" => 2 }]
raise "with_index: #{got.inspect}" unless got == want
puts "hash with_index passed"
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/gadget.rb", GADGET)
}
