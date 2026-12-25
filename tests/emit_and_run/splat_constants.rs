//! `FIRST, *REST = LIST` and `A, (B, *C) = x, LIST` in a class body write their constants (#2572).

use super::emit_and_run;
use super::splat_constants_app as contract;

#[test]
fn a_splat_and_a_group_write_each_constant_its_part() {
    let run = contract::app().run_ruby(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("splat constants passed"), "{}", run.stdout);
}

const COMPUTED: &str = r#"class Computed
  ALL = %w[round square flat].freeze
  SEVEN, *NONE = 7
  *EMPTY, NOTHING = nil
  PAIRS, *NO_PAIRS = { a: 1 }
  LOUD, *LOUDER = ALL.map { |kind| kind.upcase }
  *LONG, LONGEST = ALL.map { |kind| kind.length }.select { |size| size > 4 }
  ONE, (TWO, *THREE) = 1, ALL
  NUMBER, (NESTED, MISSING) = 1, 2
  OUTER, (MIDDLE, (DEEP, *DEEPER)), *TAIL = [1, [2, [3, 4, 5]], 6, 7]

  SOURCE = [1, 2]
  SOURCE_KEPT, *SOURCE_REST = SOURCE
  RANGE_ONE, (RANGE, STEP), *RANGE_REST = 1, [(2..3), 4]

  def self.ranges = [SOURCE_KEPT, SOURCE_REST, RANGE.to_a, STEP].inspect

  def self.report
    [SEVEN, NONE, EMPTY, NOTHING, PAIRS, NO_PAIRS, LOUD, LOUDER, LONG, LONGEST, ONE, TWO, THREE,
     NUMBER, NESTED, MISSING, OUTER, MIDDLE, DEEP, DEEPER, TAIL].inspect
  end
end
"#;

#[test]
fn a_value_that_is_no_array_literal_is_taken_apart_as_it_runs() {
    let run = emit_and_run::real_blog()
        .write("app/models/computed.rb", COMPUTED)
        .run_ruby("puts Computed.report, Computed.constants.length, Computed.ranges\n");
    run.assert_passes();
    assert_eq!(
        run.stdout.lines().take(3).collect::<Vec<_>>(),
        [
            "[7, [], [], nil, {a: 1}, [], \"ROUND\", [\"SQUARE\", \"FLAT\"], [5], 6, 1, \"round\", [\"square\", \"flat\"], \
             1, 2, nil, 1, 2, 3, [4, 5], [6, 7]]",
            "29",
            "[1, [2], [2, 3], 4]"
        ]
    );
}

#[test]
fn a_model_a_nested_class_and_a_namespace_alone_write_them_too() {
    let run = emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  SIZES = %w[s m l]\n  SMALLEST, *LARGER = SIZES\n  def self.sizes = [SMALLEST, LARGER]\n",
        )
        .write(
            "app/models/outer.rb",
            "module Outer\n  class Deep\n    BASE = [1, 2, 3].freeze\n    HEAD, *TAIL = BASE\n    SUM = TAIL.sum\n    def self.get = [HEAD, TAIL, SUM]\n  end\n  LEFT, *MORE = Deep::BASE\nend\n",
        )
        .run_ruby("puts Article.sizes.inspect, Outer::Deep.get.inspect, [Outer::LEFT, Outer::MORE].inspect\n");
    run.assert_passes();
    assert_eq!(run.stdout.lines().take(3).collect::<Vec<_>>(), ["[\"s\", [\"m\", \"l\"]]", "[1, [2, 3], 5]", "[1, [2, 3]]"]);
}

#[test]
fn a_statement_whose_constants_cannot_be_written_is_reported() {
    for statement in ["KEPT, *local = [1, 2]", "KEPT, *REST = build_kinds", "KEPT, *REST = [1, KEPT]", "KEPT, (*) = 1, Article.all.to_a"] {
        let errors = emit_and_run::real_blog().write("app/models/odd.rb", &format!("class Odd\n  {statement}\n  def self.name_of = \"odd\"\nend\n")).check_errors();
        assert!(errors.iter().any(|e| e.contains("multiple assignment")), "{statement}: {errors:?}");
    }
}
