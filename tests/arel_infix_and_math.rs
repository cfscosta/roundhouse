//! Type analysis, negative typing, exception ancestry, and target-availability
//! gate tests for `Arel::Nodes::InfixOperation`, its arithmetic subclasses,
//! `Arel::Math` (`+`, `-`, `*`, `/`), and `Arel::Visitors::UnsupportedVisitError`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use roundhouse::analyze::Analyzer;
use roundhouse::diagnostic::{DiagnosticKind, Severity};
use roundhouse::ingest::ingest_app_from_tree;
use roundhouse::project::{target_files, BuildTarget};

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "items", force: :cascade do |t|
    t.string "title"
    t.integer "a"
    t.integer "b"
    t.integer "price"
  end
end
"#;

const APP_RECORD: &str = "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n";
const ROUTES: &str = "Rails.application.routes.draw do\nend\n";

fn build_app(item_rb: &str) -> (roundhouse::App, Vec<roundhouse::diagnostic::Diagnostic>) {
    let tree: HashMap<PathBuf, Vec<u8>> = [
        ("config/routes.rb", ROUTES),
        ("db/schema.rb", SCHEMA),
        ("app/models/application_record.rb", APP_RECORD),
        ("app/models/item.rb", item_rb),
    ]
    .into_iter()
    .map(|(p, c)| (PathBuf::from(p), c.as_bytes().to_vec()))
    .collect();
    let mut app = ingest_app_from_tree(tree).expect("ingest");
    let mut diags = roundhouse::session::analyze_and_lower(&mut app);
    diags.extend(roundhouse::analyze::diagnose(&app));
    (app, diags)
}

#[test]
fn positive_typing_for_infix_operation_math_and_visitors_error() {
    let item_rb = r#"class Item < ApplicationRecord
  def self.all_infix_and_math_forms
    t = arel_table
    concat = Arel::Nodes::InfixOperation.new("||", t[:title], Arel::Nodes.build_quoted("!"))
    add_node = Arel::Nodes::Addition.new(t[:a], 3)
    sub_node = Arel::Nodes::Subtraction.new(t[:a], 1)
    mul_node = Arel::Nodes::Multiplication.new(t[:a], 2)
    div_node = Arel::Nodes::Division.new(t[:a], 3)

    sum_expr = t[:a] + t[:b]
    diff_expr = t[:a] - 1
    prod_expr = t[:a] * Arel.sql("2")
    quot_expr = t[:a] / 3
    chained = (t[:a] + t[:b]) * 2
    nested_group = Arel::Nodes::Grouping.new(t[:a] + 1)
    grouped_and = Arel::Nodes::Grouping.new(t[:a].eq(1)).and(t[:b].eq(2))
    grouped_or = Arel::Nodes::Grouping.new(t[:a].eq(1)).or(t[:b].eq(2))

    # Math on other expression nodes (Case, NamedFunction, Quoted, Not, True, False,
    # Ordering/Ascending/Descending, As, Union, UnionAll, Predicate, Arel::Node umbrella)
    quoted_math = Arel::Nodes.build_quoted(1) + 2
    not_math = Arel::Nodes::Not.new(t[:a].eq(1)) + 1
    true_math = Arel::Nodes::True.new + 1
    false_math = Arel::Nodes::False.new + 1
    asc_math = t[:a].asc + 1
    desc_math = t[:a].desc - 1
    case_math = Arel::Nodes::Case.new(t[:a]).when(1).then(10).else(0) * 2
    fn_math = Arel::Nodes::NamedFunction.new("COALESCE", [t[:a], 0]) + 1
    as_math = Arel::Nodes::As.new(t[:a], Arel.sql("x")) + 1
    sub = t.project(t[:a])
    union_math = Arel::Nodes::Union.new(sub, sub) + 1
    union_all_math = Arel::Nodes::UnionAll.new(sub, sub) + 1
    node_umbrella_math = t[:a].sum + 1

    # SqlLiteral still supports aggregates and aliasing without Math
    star_count = Arel.star.count.eq(1)
    aliased_col = t[:a].as("col_a").to_sql

    [
      concat.operator,
      concat.left,
      concat.right,
      concat.asc.to_sql,
      concat.desc.to_sql,
      concat.eq("x").to_sql,
      concat.as("labeled").to_sql,
      add_node.to_sql,
      sub_node.to_sql,
      mul_node.to_sql,
      div_node.to_sql,
      sum_expr.to_sql,
      diff_expr.to_sql,
      prod_expr.to_sql,
      quot_expr.to_sql,
      chained.to_sql,
      nested_group.to_sql,
      grouped_and.to_sql,
      grouped_or.to_sql,
      quoted_math.to_sql,
      not_math.to_sql,
      true_math.to_sql,
      false_math.to_sql,
      asc_math.to_sql,
      desc_math.to_sql,
      case_math.to_sql,
      fn_math.to_sql,
      as_math.to_sql,
      union_math.to_sql,
      union_all_math.to_sql,
      node_umbrella_math.to_sql,
      star_count.to_sql,
      aliased_col,
    ]
  end

  def self.rescue_unsupported_visit
    (arel_table[:a] + "bad").to_sql
  rescue Arel::Visitors::UnsupportedVisitError => e
    e.message
  end

  def self.bump_price
    where(a: 1).update_all(price: arel_table[:price] + 1)
  end
end
"#;
    let (_app, diags) = build_app(item_rb);
    let errors: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errors.is_empty(), "expected zero errors, got:\n{errors:#?}");
}

#[test]
fn visitors_unsupported_visit_error_inherits_from_standard_error() {
    let item_rb = r#"class Item < ApplicationRecord
  def self.visitors_module
    Arel::Visitors
  end

  def self.rescue_error
    raise Arel::Visitors::UnsupportedVisitError.new("bad operand")
  rescue Arel::Visitors::UnsupportedVisitError => e
    e.message
  end
end
"#;
    let tree: HashMap<PathBuf, Vec<u8>> = [
        ("config/routes.rb", ROUTES),
        ("db/schema.rb", SCHEMA),
        ("app/models/application_record.rb", APP_RECORD),
        ("app/models/item.rb", item_rb),
    ]
    .into_iter()
    .map(|(p, c)| (PathBuf::from(p), c.as_bytes().to_vec()))
    .collect();
    let app = ingest_app_from_tree(tree).expect("ingest");
    let analyzer = Analyzer::new(&app);
    let visitors_id = roundhouse::ident::ClassId(roundhouse::ident::Symbol::from("Arel::Visitors"));
    let err_id = roundhouse::ident::ClassId(roundhouse::ident::Symbol::from(
        "Arel::Visitors::UnsupportedVisitError",
    ));
    let registry = analyzer.class_registry();
    let visitors = registry.get(&visitors_id).expect("Arel::Visitors registered");
    assert!(visitors.is_module, "Arel::Visitors must be registered as a module");
    let err = registry.get(&err_id).expect("Arel::Visitors::UnsupportedVisitError registered");
    assert_eq!(
        err.parent.as_ref().map(|p| p.0.as_str()),
        Some("StandardError"),
        "Arel::Visitors::UnsupportedVisitError must inherit from StandardError",
    );
    assert!(
        err.instance_methods.contains_key(&roundhouse::ident::Symbol::from("message")),
        "Arel::Visitors::UnsupportedVisitError must have exception surface",
    );
}

#[test]
fn negative_typing_refuses_math_on_sql_literal_star_and_as_results() {
    let cases = [
        ("SqlLiteral + String", r#"Arel.sql("a") + "b""#),
        ("SqlLiteral * Int", r#"Arel.sql("a") * 2"#),
        ("Arel.star + Int", r#"Arel.star + 1"#),
        ("Attribute#as + Int", r#"arel_table[:a].as("x") + 1"#),
        ("Arel::Node#as + Int", r#"arel_table[:a].eq(1).as("x") + 1"#),
        ("InfixOperation#as + Int", r#"Arel::Nodes::InfixOperation.new("+", arel_table[:a], 1).as("x") + 1"#),
        ("Grouping#as - Int", r#"Arel::Nodes::Grouping.new(arel_table[:a]).as("x") - 1"#),
        ("TableAlias + Int", r#"Arel::Nodes::TableAlias.new(arel_table, "i") + 1"#),
        ("On + Int", r#"Arel::Nodes::On.new(arel_table[:a].eq(1)) + 1"#),
    ];

    for (label, expr) in cases {
        let item_rb = format!(
            "class Item < ApplicationRecord\n  def self.probe\n    {expr}\n  end\nend\n"
        );
        let (_app, diags) = build_app(&item_rb);
        let errors: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(
            !errors.is_empty(),
            "expected type error for `{label}` (`{expr}`), but check succeeded cleanly",
        );
    }
}

#[test]
fn arel_math_operators_are_gated_on_spinel_and_strict_targets() {
    let item_rb = r#"class Item < ApplicationRecord
  def self.math_ops(flag)
    t = arel_table
    a = t[:price] + 1
    b = t[:price] - 1
    c = t[:price] * 2
    d = t[:price] / 2
    e = (flag ? t[:price] : (t[:price] * 2)) + 1
    total = t[:a]
    total += t[:b]
    [a, b, c, d, e, total]
  end
end
"#;
    let (app, analysis) = build_app(item_rb);
    let analysis_errors: Vec<_> = analysis.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(analysis_errors.is_empty(), "{analysis_errors:#?}");

    for target in [
        BuildTarget::Ruby,
        BuildTarget::Jruby,
        BuildTarget::Spinel,
        BuildTarget::Go,
        BuildTarget::Rust,
        BuildTarget::Typescript,
        BuildTarget::Swift,
    ] {
        let (files, diags) = roundhouse::emit::diagnostics::scope(|| {
            target_files(&app, Path::new("."), target)
        });
        files.expect("target files");
        let math_gaps: Vec<_> = diags
            .iter()
            .filter(|d| {
                matches!(
                    &d.kind,
                    DiagnosticKind::Unsupported { construct, .. } if construct.as_str() == "arel_math"
                )
            })
            .collect();
        if matches!(target, BuildTarget::Ruby | BuildTarget::Jruby) {
            assert!(math_gaps.is_empty(), "{target:?} should allow Arel::Math: {math_gaps:#?}");
        } else {
            // `+`, `-`, `*`, `/`, inner `*` + outer `+` on union, and `+=` = 7 sites.
            assert_eq!(
                math_gaps.len(),
                7,
                "{target:?} expected 7 arel_math errors, got:\n{math_gaps:#?}",
            );
            for op in ["`+`", "`-`", "`*`", "`/`", "`+=`"] {
                assert!(
                    math_gaps.iter().any(|g| g.message.contains(op)),
                    "{target:?}: missing arel_math diagnostic for {op}: {math_gaps:#?}",
                );
            }
            for gap in &math_gaps {
                assert_eq!(gap.severity, Severity::Error);
                assert!(!gap.span.is_synthetic(), "{target:?}: synthetic span on {gap:?}");
            }
        }
    }
}

#[test]
fn new_arel_constants_and_rescue_are_gated_on_spinel_and_strict_targets() {
    let item_rb = r#"class Item < ApplicationRecord
  def self.nodes_and_rescue
    t = arel_table
    nodes = [
      Arel::Nodes::InfixOperation.new("+", t[:a], 1),
      Arel::Nodes::Addition.new(t[:a], 1),
      Arel::Nodes::Subtraction.new(t[:a], 1),
      Arel::Nodes::Multiplication.new(t[:a], 2),
      Arel::Nodes::Division.new(t[:a], 2),
      Arel::Visitors,
    ]
    begin
      nodes.first.to_sql
    rescue Arel::Visitors::UnsupportedVisitError => e
      e.message
    end
  end
end
"#;
    let (app, analysis) = build_app(item_rb);
    let analysis_errors: Vec<_> = analysis.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(analysis_errors.is_empty(), "{analysis_errors:#?}");

    let expected = [
        "Arel::Nodes::InfixOperation",
        "Arel::Nodes::Addition",
        "Arel::Nodes::Subtraction",
        "Arel::Nodes::Multiplication",
        "Arel::Nodes::Division",
        "Arel::Visitors",
        "Arel::Visitors::UnsupportedVisitError",
    ];
    for target in [
        BuildTarget::Ruby,
        BuildTarget::Jruby,
        BuildTarget::Spinel,
        BuildTarget::Go,
        BuildTarget::Rust,
    ] {
        let (files, diags) = roundhouse::emit::diagnostics::scope(|| {
            target_files(&app, Path::new("."), target)
        });
        files.expect("target files");
        let const_gaps: Vec<_> = diags
            .iter()
            .filter(|d| {
                matches!(
                    &d.kind,
                    DiagnosticKind::Unsupported { construct, .. }
                        if construct.as_str() == "ruby_family_runtime_constant"
                )
            })
            .collect();
        if matches!(target, BuildTarget::Ruby | BuildTarget::Jruby) {
            assert!(const_gaps.is_empty(), "{target:?}: {const_gaps:#?}");
        } else {
            assert_eq!(const_gaps.len(), expected.len(), "{target:?}: {const_gaps:#?}");
            for name in expected {
                let gap = const_gaps
                    .iter()
                    .find(|d| d.message.contains(name))
                    .unwrap_or_else(|| panic!("{target:?}: missing {name} in {const_gaps:#?}"));
                assert_eq!(gap.severity, Severity::Error);
                assert!(!gap.span.is_synthetic(), "{gap:?}");
            }
        }
    }
}
