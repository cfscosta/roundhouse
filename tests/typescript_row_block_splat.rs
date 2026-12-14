//! A block that takes several parameters over an Array of rows takes each
//! row apart, as Ruby does: `[["a", "b"]].map { |field, other| field + "!" }`
//! is `["a!"]` (CRuby 4.0.7). JS hands the callback the whole row, so the
//! TypeScript emit wrote `(field, other) => field + "!"` and answered
//! `["a,b!"]`, with nothing reported. The arrow now destructures the row.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

const ROWS: &str = r#"class RowBlocks
  def self.mapped
    [["a", "b"]].map { |field, other| field + "!" }
  end

  def self.eached
    out = []
    [["a", "b"]].each { |field, other| out << field + other }
    out
  end

  def self.whole
    [["a", "b"]].map { |row| row.length }
  end

  def self.rest
    [["a", "b"]].map { |field, *others| field.upcase }
  end

  def self.loaded
    [["a", "b"]].map { |field, other| Article.all; field.upcase }
  end

  def self.kept
    [["a", "b"]].select { |field, other| Article.all; field == "a" }
  end
end
"#;

fn emitted_rows() -> String {
    emitted_rows_for(BuildTarget::Typescript)
}

fn emitted_rows_for(target: BuildTarget) -> String {
    let (emitted, errors) = emit_and_run::real_blog()
        .write("app/models/row_blocks.rb", ROWS)
        .edit(
            "app/controllers/articles_controller.rb",
            "  def index\n",
            "  def index\n    @rows = [RowBlocks.mapped, RowBlocks.eached, RowBlocks.whole, RowBlocks.rest, RowBlocks.loaded, RowBlocks.kept]\n",
        )
        .emit(target);
    assert!(errors.is_empty(), "{errors:?}");
    std::fs::read_to_string(emitted.join("app/models/row_blocks.ts")).expect("row_blocks.ts emitted")
}

fn method<'a>(ts: &'a str, name: &str) -> &'a str {
    let start = ts.find(&format!("static {name}(")).unwrap_or_else(|| panic!("no {name}:\n{ts}"));
    let end = ts[start..].find("\n  }\n").map_or(ts.len(), |e| start + e);
    &ts[start..end]
}

/// Two parameters take the row apart. (An optional parameter is refused on
/// this target, so `|field, unused = nil|` never reaches the arrow.)
#[test]
fn a_block_with_several_parameters_destructures_each_row() {
    let ts = emitted_rows();
    assert!(method(&ts, "mapped").contains("([field, other]) =>"), "{ts}");
    assert!(method(&ts, "eached").contains("([field, other]) =>"), "{ts}");
}

/// A lone parameter keeps the whole row.
#[test]
fn a_lone_parameter_keeps_the_row() {
    let ts = emitted_rows();
    assert!(method(&ts, "whole").contains(".map(row =>"), "{ts}");
}

/// A rest beside one required parameter splats too (`|field, *others|`
/// binds `field` to `"a"` and `others` to `["b"]`): it becomes a rest
/// element of the pattern.
#[test]
fn a_rest_parameter_destructures_each_row() {
    let ts = emitted_rows();
    assert!(method(&ts, "rest").contains("([field, ...others]) =>"), "{ts}");
}

/// Under an async database the blocks that read it become `for … of`
/// loops; the loop binds the row, takes it apart first, and a filter keeps
/// the whole row.
#[test]
fn the_async_loop_destructures_each_row() {
    let ts = emitted_rows_for(BuildTarget::TypescriptWorker);
    let loaded = method(&ts, "loaded");
    assert!(loaded.contains("for (const __row of"), "{ts}");
    assert!(loaded.contains("const [field, other] = __row;"), "{ts}");
    let kept = method(&ts, "kept");
    assert!(kept.contains("const [field, other] = __row;"), "{ts}");
    assert!(kept.contains("__r.push(__row)"), "{ts}");
}
