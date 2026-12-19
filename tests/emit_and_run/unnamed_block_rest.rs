//! `|id, *|` and `|id,|` take the first of the Array a block is given: the
//! unnamed rest was dropped, so the block took the Array itself. What is no
//! Array is the parameter's as it is. The script runs unchanged on Ruby 3.4.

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
puts "unnamed rest passed"
"##;

#[test]
fn an_unnamed_rest_takes_the_first_of_the_array() {
    let run = emit_and_run::empty_app().write("app/models/page.rb", PAGE).run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("unnamed rest passed"), "{}", run.stdout);
}
