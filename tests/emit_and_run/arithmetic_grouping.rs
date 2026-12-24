//! `(id + 2) % 7` keeps its parentheses in every target: most wrote `id + 2 % 7`, another number, without an error.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

const METHODS: &str = "class Article < ApplicationRecord
  def zz_mod = (id + 2) % 7
  def zz_mul = id * (id + 1)
  def zz_sub = id - (id - 3)
  def zz_neg = -(id + 4)
  def zz_flat = id + id * 5 - 6
";

fn text_of(dir: &std::path::Path, out: &mut String) {
    for entry in std::fs::read_dir(dir).expect("emitted dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            text_of(&path, out);
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            out.push_str(&text);
        }
    }
}

#[test]
fn a_grouped_operand_keeps_its_parentheses() {
    // Each target's `id`, the suffix of its Integer literals, and its remainder where that is a call.
    let cases = [
        (BuildTarget::CSharp, "this.Id", "L", Some("RhRuntime.FloorMod(this.Id + 2L, 7L)")),
        (BuildTarget::Go, "self.ID", "", Some("RhFloorMod(self.ID + 2, 7)")),
        (BuildTarget::Rust, "self.id()", "_i64", Some("(self.id() + 2_i64, 7_i64)")),
        (BuildTarget::Crystal, "id.not_nil!", "_i64", None),
        (BuildTarget::Kotlin, "this.id", "L", Some("Math.floorMod(this.id + 2L, 7L)")),
        (BuildTarget::Swift, "self.id", "", Some("RhInt.floorMod(self.id + 2, 7)")),
        (BuildTarget::Elixir, "record.id", "", Some("Integer.mod(record.id + 2, 7)")),
    ];
    for (target, id, s, remainder) in cases {
        let (dir, errors) = emit_and_run::real_blog().edit("app/models/article.rb", "class Article < ApplicationRecord\n", METHODS).emit(target);
        assert!(errors.is_empty(), "{target:?}: {errors:?}");
        let mut text = String::new();
        text_of(&dir, &mut text);
        let grouped = format!("({id} + 2{s}) % 7{s}");
        for want in [
            remainder.unwrap_or(&grouped).to_string(),
            format!("{id} * ({id} + 1{s})"),
            format!("{id} - ({id} - 3{s})"),
            format!("({id} + 4{s}) * -1{s}"),
        ] {
            assert!(text.contains(&want), "{target:?}: no `{want}`");
        }
        assert!(!text.contains(&format!("({id} * 5{s})")), "{target:?}: parentheses that say nothing");
    }
}

/// Ruby floors an Integer's `/` and `%`: `-7 / 2` is -4 and `-7 % 3` is 2. Four targets truncated both, and Crystal's `/`
/// answers a Float.
#[test]
fn an_integer_s_division_floors() {
    let cases = [
        (BuildTarget::CSharp, "RhRuntime.FloorDiv(this.Id - 9L, 2L)"),
        (BuildTarget::Go, "RhFloorDiv(self.ID - 9, 2)"),
        (BuildTarget::Crystal, "(id.not_nil! - 9_i64) // 2_i64"),
        (BuildTarget::Kotlin, "Math.floorDiv(this.id - 9L, 2L)"),
        (BuildTarget::Swift, "RhInt.floorDiv(self.id - 9, 2)"),
        (BuildTarget::Elixir, "Integer.floor_div(record.id - 9, 2)"),
    ];
    for (target, want) in cases {
        let (dir, errors) = emit_and_run::real_blog()
            .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  def zz_half = (id - 9) / 2\n  def zz_twice = 3 * (id / 4)\n")
            .emit(target);
        assert!(errors.is_empty(), "{target:?}: {errors:?}");
        let mut text = String::new();
        text_of(&dir, &mut text);
        assert!(text.contains(want), "{target:?}: no `{want}`");
        if target == BuildTarget::Crystal {
            assert!(text.contains("3_i64 * (id.not_nil! // 4_i64)"), "a floored quotient is an operand like another");
        }
    }
}
