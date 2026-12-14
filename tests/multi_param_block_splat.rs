//! A block that takes more than one parameter splats ONE yielded Array
//! across them, as Ruby does: `pairs.each { |field, key, value| … }`
//! over `[["label", :name, "x"], …]` binds `field` to `"label"`, never
//! to the whole row.
//!
//! The analyzer bound the first parameter to the row and left the rest
//! unbound. A module method that received `field` was then typed from
//! that call site as `Array[(String | Symbol)]`, and spinel's checked
//! `Array[untyped]` slot raised `TypeError: wrong argument type String
//! (expected Array)` on the String Ruby passes there.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use roundhouse::ingest::ingest_app_from_tree;
use roundhouse::project::{target_files, BuildTarget};

const APPLICATION_RECORD: &str =
    "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n";
const APPLICATION_CONTROLLER: &str = "class ApplicationController < ActionController::Base\nend\n";
const SCHEMA: &str = r#"ActiveRecord::Schema.define do
  create_table "widgets", force: :cascade do |t|
    t.string "name"
  end
end
"#;
const ROUTES: &str = "Rails.application.routes.draw do\n  root \"widgets#index\"\nend\n";

const GADGET_TOOLS: &str = r##"module GadgetTools
  def self.fill(hash)
    rows = [ [ "label", :name, "x" ], [ "value", :size, "y" ] ]
    rows.each { |field, key, value| replace!(hash, field, key, value) }
    hash
  end

  def self.pad(hash)
    names = [ [ "label", "x" ], [ "value", "y" ] ]
    names.each { |field, value| stamp!(hash, field, value) }
    hash
  end

  def self.replace!(hash, field, key, value)
    hash[field] = "#{key}=#{value}" if hash.key?(field)
    hash
  end

  def self.stamp!(hash, field, value)
    hash[field] = value if hash.key?(field)
    hash
  end

  def self.whole(rows)
    rows.each { |row| keep(row) }
  end

  def self.strict(rows)
    rows.map(&->(row, unused = nil) { hold(row) })
    rows.map(&lambda { |row, unused = nil| grip(row) })
    rows.map(&proc { |field, unused = nil| name(field) })
    rows.map { |(field, value)| tag(field) }
    rows.map(&(->(row, unused = nil) { clasp(row) }))
    rows.map(&(lambda { |row, unused = nil| cling(row) }))
    rows.map(&((->(row, unused = nil) { brace(row) })))
    rows.map(&begin; ->(row, unused = nil) { bind(row) }; end)
    rows.map(&(proc { |field, unused = nil| label(field) }))
  end

  def self.hold(row)
    row.length
  end

  def self.grip(row)
    row.length
  end

  def self.name(field)
    field.length
  end

  def self.tag(field)
    field.length
  end

  def self.keep(row)
    row.length
  end

  def self.clasp(row)
    row.length
  end

  def self.cling(row)
    row.length
  end

  def self.brace(row)
    row.length
  end

  def self.bind(row)
    row.length
  end

  def self.label(field)
    field.length
  end
end
"##;

const WIDGETS_CONTROLLER: &str = r#"class WidgetsController < ApplicationController
  def index
    GadgetTools.pad({ "label" => "a" })
    GadgetTools.whole([ [ "label", "x" ] ])
    GadgetTools.strict([ [ "label", "x" ] ])
    render json: GadgetTools.fill({ "label" => "a" })
  end
end
"#;

fn spinel_rbs() -> String {
    let mut tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    for (path, content) in [
        ("app/models/application_record.rb", APPLICATION_RECORD),
        ("app/controllers/application_controller.rb", APPLICATION_CONTROLLER),
        ("db/schema.rb", SCHEMA),
        ("config/routes.rb", ROUTES),
        ("app/models/widget.rb", "class Widget < ApplicationRecord\nend\n"),
        ("app/models/gadget_tools.rb", GADGET_TOOLS),
        ("app/controllers/widgets_controller.rb", WIDGETS_CONTROLLER),
    ] {
        tree.insert(PathBuf::from(path), content.as_bytes().to_vec());
    }
    let mut app = ingest_app_from_tree(tree).expect("ingest");
    roundhouse::session::analyze_and_lower(&mut app);
    let files = target_files(&app, Path::new("."), BuildTarget::Spinel).expect("spinel files");
    files
        .into_iter()
        .find(|(p, _)| p == "app/models/gadget_tools.rbs")
        .expect("gadget_tools.rbs emitted")
        .1
}

fn sig<'a>(rbs: &'a str, method: &str) -> &'a str {
    let head = format!("def self.{method}: ");
    rbs.lines()
        .map(str::trim)
        .find(|l| l.starts_with(&head))
        .unwrap_or_else(|| panic!("no sig for {method}:\n{rbs}"))
}

/// Three parameters over rows of mixed elements: none of them is the row.
#[test]
fn three_params_over_rows_do_not_bind_the_row() {
    let rbs = spinel_rbs();
    let replace = sig(&rbs, "replace!");
    assert!(!replace.contains("Array["), "a splatted parameter is no Array:\n{rbs}");
}

/// Two parameters over rows of Strings: each is a String.
#[test]
fn two_params_over_string_rows_bind_strings() {
    let rbs = spinel_rbs();
    let stamp = sig(&rbs, "stamp!");
    assert!(!stamp.contains("Array["), "a splatted parameter is no Array:\n{rbs}");
    assert!(stamp.contains("String field"), "{rbs}");
    assert!(stamp.contains("String value"), "{rbs}");
}

/// A lone parameter still takes the whole row.
#[test]
fn one_param_keeps_the_row() {
    let rbs = spinel_rbs();
    let keep = sig(&rbs, "keep");
    assert!(keep.contains("Array[String]"), "{rbs}");
}

/// A lambda passed as a block keeps its arity and does not splat
/// (CRuby 4.0.7: `[["a", "b"]].map(&->(row, unused = nil) { row })` is
/// `[["a", "b"]]`), with `->` or with `lambda`.
#[test]
fn a_lambda_block_does_not_splat() {
    let rbs = spinel_rbs();
    assert!(sig(&rbs, "hold").contains("Array[String] row"), "{rbs}");
    assert!(sig(&rbs, "grip").contains("Array[String] row"), "{rbs}");
}

/// A `proc` with a required and an optional parameter splats like a block,
/// and a destructured `|(field, value)|` unpacks the row.
#[test]
fn a_proc_block_and_a_destructured_param_take_elements() {
    let rbs = spinel_rbs();
    assert!(sig(&rbs, "name").contains("String field"), "{rbs}");
    assert!(sig(&rbs, "tag").contains("String field"), "{rbs}");
}

/// Parentheses, nested or not, and a lone `begin … end` around the lambda
/// change nothing (CRuby 4.0.7: `[["a", "b"]].map(&(->(row, unused = nil)
/// { row }))` is `[["a", "b"]]`). `&(lambda { … })`, `&begin … end` and
/// `&(proc { … })` are forwarded as expressions, whose block the analyzer
/// does not bind from the yield: untyped, never an element or the row.
#[test]
fn a_grouped_lambda_block_does_not_splat() {
    let rbs = spinel_rbs();
    for method in ["clasp", "brace"] {
        assert!(sig(&rbs, method).contains("Array[String] row"), "{method}:\n{rbs}");
    }
    for method in ["cling", "bind"] {
        assert!(!sig(&rbs, method).contains("String row"), "{method}:\n{rbs}");
    }
    // The grouped `proc` is forwarded too: its field is untyped, never the row.
    assert!(!sig(&rbs, "label").contains("Array["), "{rbs}");
}

const LAMBDA_ROWS: &str = r#"class LambdaRows
  def self.rows
    [["a", "b"]]
  end

  def self.grouped_kernel
    rows.map(&(lambda { |row, unused = nil| row }))
  end

  def self.begun
    rows.map(&begin; ->(row, unused = nil) { row }; end)
  end

  def self.grouped_proc
    rows.map(&(proc { |field, unused = nil| field }))
  end
end
"#;

/// `&(lambda { … })` and `&begin … end` are still written back as the
/// grouped expression, so they pass a lambda and answer the whole row, as
/// CRuby 4.0.7 does: unwrapped into a literal block, they splatted it. The
/// grouped `proc` still splats. (`&->`, `&lambda { … }` and `&(->…)`
/// are written as literal blocks on main as well, a separate gap.)
#[test]
fn grouped_lambda_blocks_run_as_lambdas_once_emitted() {
    let run = emit_and_run::empty_app()
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"probes\" do |t|\n    t.string \"name\"\n  end\nend\n")
        .write("app/models/lambda_rows.rb", LAMBDA_ROWS)
        .run_ruby(
            r#"
got = %i[grouped_kernel begun grouped_proc].to_h { |m| [m, LambdaRows.public_send(m)] }
want = { grouped_kernel: [["a", "b"]], begun: [["a", "b"]], grouped_proc: ["a"] }
wrong = got.reject { |m, v| v == want[m] }
raise "splatted where Ruby does not: #{wrong.inspect}" unless wrong.empty?
"#,
        );
    run.assert_passes();
}
