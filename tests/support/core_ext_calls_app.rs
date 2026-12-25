//! ActiveSupport's Array, String, Hash and Integer methods that `check` passed and no tree defined.

use super::emit_and_run;

const MODEL: &str = r##"
  def self.core_ext_got
    list = [1, 2, 3, 4, 5]
    blocks = []
    list.in_groups_of(2) { |group| blocks << group }
    list.in_groups(2, false) { |group| blocks << group }
    words = %w[pear fig apple]
    numbers = [1, 2, 3, 4]
    odd = numbers.extract! { |n| n.odd? }
    options = { a: 1, b: 2, c: 3 }
    omitted = options.slice!(:a, :c)
    [
      list.from(3), list.from(9), list.from(-2), list.to(1), list.to(-2), list.to(-9),
      list.in_groups_of(2), list.in_groups_of(3, 0), list.in_groups_of(2, false),
      list.in_groups(3), list.in_groups(3, 0), list.in_groups(3, false), blocks,
      list.split(3), list.split { |n| n.even? }, [1, nil, 2].split, list.split(1),
      list.second_to_last, list.third_to_last, list.forty_two, [1].second_to_last,
      words.minimum(:length), words.maximum(:length), words.in_order_of(:length, [5, 3]),
      words.in_order_of(:length, [5], filter: false).first, odd, numbers,
      "hello".at(1), "hello".at(-9), "hello".at(1..2), "hello".from(2), "hello".from(-2), "hello".from(9),
      "hello".to(1), "hello".to(-2), "hello".to(-9),
      options, omitted, 10.multiple_of?(5), 10.multiple_of?(3), 0.multiple_of?(0), 1.multiple_of?(0),
    ]
  end

  def self.core_ext_group_size_error
    [1].in_groups_of(0)
  rescue ArgumentError => e
    e.message
  end

  def self.core_ext_scope_extremes
    [where("title <> 'c'").minimum(:title), where("title <> 'c'").maximum(:title)]
  end

  def self.core_ext_record_groups
    rows = order(:title)
    [
      rows.in_groups_of(2, false).map { |group| group.map(&:title) },
      where("title <> 'c'").order(:title).in_groups(2).map { |group| group.map(&:title) },
      rows.split { |article| article.title == "b" }.map { |group| group.map(&:title) },
    ]
  end

  def self.core_ext_edges
    changed = [1, 2, 3]
    split = changed.split { |n| changed.clear if n == 1; n == 2 }
    partial = [1, 2, 3]
    begin
      partial.extract! { |n| raise ArgumentError, "stop" if n == 2; n == 1 }
    rescue ArgumentError
      partial << 9
    end
    options = Hash.new(7)
    options[:a] = 1
    options[:b] = 2
    options.slice!(:b, :a)
    flat = [1, 2, 3].in_groups_of(2) { |group| group }
    [split, partial, options.keys, options[:missing], flat, { "a" => 1 }.map { |pair| pair.second_to_last }]
  end

  def self.core_ext_records
    rows = order(:title)
    [rows.to_a.minimum(:title), rows.to_a.in_order_of(:title, %w[c a]).map(&:title), rows.to_a.second_to_last.title]
  end

  def self.core_ext_sentence_copy
    names = ["one"]
    names.to_sentence << "!"
    names
  end

  def self.core_ext_cache_keys
    [[:a, 1..3], [Set.new([:x, "y"]), 7], [["b", 2], nil]].map { |key| ActiveSupport::Cache.expand_cache_key(key) }
  end

  def self.core_ext_filtered
    given = { "token" => "t", "id" => 2, "user" => { "name" => "n", "token" => "u" } }.with_indifferent_access
    filtered = ActiveSupport::ParameterFilter.new([:token]).filter(given)
    [filtered[:token], filtered[:id], filtered["id"], filtered[:user][:name], filtered[:user][:token], given[:token]]
  end

  def self.core_ext_string_options
    name = "Capital"
    [
      name.camelize(:lower), "HTMLTidy".camelize(:lower), "admin/post_item".camelcase(:lower), "a_b".camelize(:upper),
      "employee id".humanize, "employee_id".humanize, "author id".titleize,
      name.foreign_key(false), "Admin::Post".foreign_key(true), "foo bar baz".remove(" bar", "z"), "a b\tc\nd-".remove(" ", "-"),
    ]
  end

  def self.core_ext_keyword_options
    given = { a: 1 }
    [
      "a b".parameterize(separator: "_"), "^très_Jolie-- ".parameterize(separator: "."), "Foo Bar".parameterize(separator: ""),
      "Donald E. Knuth!".parameterize(preserve_case: true), "employee_id".humanize(keep_id_suffix: true),
      "employee_salary".humanize(capitalize: false), "author_id".titleize(keep_id_suffix: true),
      given.with_defaults(a: 2, b: 3), given,
    ]
  end

  def self.core_ext_range_in_range
    range = 3..5
    [(1..10).include?(range), (1..10) === range, (1..4).include?(range), (1..10).include?(4), (1..10) === 11]
  end

  def self.core_ext_from(source)
    from(source).count
  end
"##;

pub const SCRIPT: &str = r##"want = [
  [4, 5], [], [4, 5], [1, 2], [1, 2, 3, 4], [],
  [[1, 2], [3, 4], [5, nil]], [[1, 2, 3], [4, 5, 0]], [[1, 2], [3, 4], [5]],
  [[1, 2], [3, 4], [5, nil]], [[1, 2], [3, 4], [5, 0]], [[1, 2], [3, 4], [5]],
  [[1, 2], [3, 4], [5, nil], [1, 2, 3], [4, 5]],
  [[1, 2], [4, 5]], [[1], [3], [5]], [[1], [2]], [[], [2, 3, 4, 5]],
  4, 3, nil, nil,
  3, 5, ["apple", "fig"], "apple", [1, 3], [2, 4],
  "e", nil, "el", "llo", "lo", nil,
  "he", "hell", "",
  { a: 1, c: 3 }, { b: 2 }, true, false, true, false,
]
got = Article.core_ext_got
want.each_with_index { |value, i| raise "#{i}: want #{value.inspect}, got #{got[i].inspect}" unless got[i] == value }
raise "size" unless got.size == want.size
raise "message" unless Article.core_ext_group_size_error == "Group size must be a positive integer, was 0"
%w[b a c].each { |title| Article.create!(title: title, body: "Ten characters at least") }
raise Article.core_ext_scope_extremes.inspect unless Article.core_ext_scope_extremes == ["a", "b"]
got = Article.core_ext_record_groups
raise got.inspect unless got == [[["a", "b"], ["c"]], [["a"], ["b"]], [["a"], ["c"]]]
got = Article.core_ext_edges
raise got.inspect unless got == [[[1], [3]], [2, 3, 9], [:b, :a], 7, [1, 2, 3, nil], ["a"]]
got = Article.core_ext_records
raise got.inspect unless got == ["a", ["c", "a"], "b"]
raise Article.core_ext_sentence_copy.inspect unless Article.core_ext_sentence_copy == ["one"]
got = Article.core_ext_cache_keys
raise got.inspect unless got == ["a/1/2/3", "x/y/7", "b/2/"]
got = Article.core_ext_filtered
raise got.inspect unless got == ["[FILTERED]", 2, 2, "n", "[FILTERED]", "t"]
got = Article.core_ext_string_options
raise got.inspect unless got == ["capital", "hTMLTidy", "admin::PostItem", "AB", "Employee id", "Employee", "Author Id", "capitalid", "post_id", "foo ba", "ab\tc\nd"]
got = Article.core_ext_keyword_options
want = ["a_b", "tres_jolie--", "foobar", "Donald-E-Knuth", "Employee id", "employee salary", "Author Id", { a: 1, b: 3 }, { a: 1 }]
raise got.inspect unless got == want
page = Views::Articles.show(Article.new(title: "A B", body: ""))
raise page unless page.include?("[a-b|a_b]")
got = Article.core_ext_range_in_range
raise got.inspect unless got == [true, true, false, true, false]
raise "from" unless Article.core_ext_from("articles") == 3
puts "core ext calls passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/views/articles/show.html.erb", "[<%= @article.title.to_s.parameterize %>|<%= @article.title.to_s.parameterize(separator: \"_\") %>]\n")
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord\n{MODEL}"))
}
