//! `#{` in single quotes is text: the answers are CRuby 4.0.9's and Rails 8.1.4's on the same source.

use super::emit_and_run;

const SHELF: &str = r##"class Shelf
  def self.sample = { '#{2+2}': 9 }
  def self.marks = { '#$0': 1, '#@x': 2, "live#{1 + 1}": 3, '#{outer}': { '#{inner}': [{ '#{leaf}': 4 }] } }
  def self.options(**given) = given
  def self.keywords = options('#{2+2}': 1, plain: 2)

  def self.plain(name)
    held = { '#{name}': 1, '#{name}' => 2 }
    [held[:'#{name}'], held['#{name}'], held.dig(:'#{name}'), held.keys.map { |key| key.is_a?(Symbol) }]
  end

  def self.indifferent(name)
    bag = { 'meta' => { '#{name}': name, title: "t" }.with_indifferent_access }
    [bag.dig('meta', :'#{name}'), bag['meta'][:'#{name}'], bag.dig('meta', '#{name}'), bag.dig('meta', :title)]
  end

  def self.outer_or_inner(outer)
    bag = outer ? { meta: { leaf: 1 } }.with_indifferent_access : { meta: { leaf: 2 }.with_indifferent_access }
    bag.dig(:meta, :leaf)
  end

  def self.hash_or_list(hash)
    bag = { 'meta' => hash ? { leaf: 1 }.with_indifferent_access : [{ leaf: 2 }] }
    hash ? bag.dig('meta', :leaf) : bag.dig('meta', 0, :leaf)
  end
end
"##;

pub const ASSERTIONS: &str = r##"raise Shelf.sample.inspect unless Shelf.sample.keys.first.to_s == '#{2+2}'
marks = Shelf.marks
raise marks.inspect unless marks.keys.map(&:to_s) == ['#$0', '#@x', 'live2', '#{outer}']
raise marks.inspect unless marks[:'#{outer}'][:'#{inner}'].first[:'#{leaf}'] == 4
raise Shelf.keywords.inspect unless Shelf.keywords[:'#{2+2}'] == 1
raise Shelf.plain("n").inspect unless Shelf.plain("n") == [1, 2, 1, [true, false]]
raise Shelf.indifferent("Ada").inspect unless Shelf.indifferent("Ada") == ["Ada", "Ada", "Ada", "t"]
raise "outer or inner" unless [Shelf.outer_or_inner(true), Shelf.outer_or_inner(false)] == [1, 2]
raise "hash or list" unless [Shelf.hash_or_list(true), Shelf.hash_or_list(false)] == [1, 2]
puts "literal hash labels passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/shelf.rb", SHELF)
}
