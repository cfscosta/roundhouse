//! `|field, |` binds a yielded Array's first element, not the Array (#2536).

use super::emit_and_run;

#[test]
fn a_block_parameter_list_that_ends_in_a_comma_takes_the_row_apart() {
    let run = emit_and_run::real_blog()
        .write(
            "app/models/pairs.rb",
            r#"class Pairs
  def self.rows = [["label", "x"], ["value", "y"]]
  def self.firsts = rows.map { |field, | field.upcase }
  def self.keys = { "a" => 1, "b" => 2 }.map { |key, | key }
  def self.nested = [[["p", "q"], 1]].map { |(first, second), | first + second }
  def self.listed
    out = []
    rows.each do |field, |
      out << tagged(field)
    end
    out
  end
  def self.tagged(text) = "<#{text}>"
end
"#,
        )
        .run_ruby(
            r##"got = [Pairs.firsts, Pairs.keys, Pairs.nested, Pairs.listed]
raise "got #{got.inspect}" unless got == [["LABEL", "VALUE"], ["a", "b"], ["pq"], ["<label>", "<value>"]]
puts "comma passed"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("comma passed"), "{}", run.stdout);
}
