//! End-to-end CRuby runtime test for `Arel::Nodes::InfixOperation`,
//! `Addition` / `Subtraction` / `Multiplication` / `Division`, `Arel::Math`
//! (`+`, `-`, `*`, `/`), lazy nested `Grouping` collapse, lazy
//! `Grouping#and`/`#or`, `Arel::Visitors::UnsupportedVisitError` vs `TypeError`,
//! and live SQLite queries (`where`, `order`, `select`, `pluck`, `update_all`).

use super::emit_and_run;

const ITEM_RB: &str = r#"class Item < ApplicationRecord
  def self.infix_concat
    t = arel_table
    Arel::Nodes::InfixOperation.new("||", t[:title], Arel::Nodes.build_quoted("!"))
  end

  def self.sum_expr
    t = arel_table
    t[:a] + t[:b]
  end

  def self.weighted_expr
    t = arel_table
    (t[:a] + t[:b]) * 2
  end

  def self.precedence_sqls
    t = arel_table
    [
      (t[:a] + t[:b]).to_sql,
      (t[:a] - 1).to_sql,
      (t[:a] * 2).to_sql,
      (t[:a] / 3).to_sql,
      ((t[:a] + t[:b]) * 2).to_sql,
      ((t[:a] * 2) + 1).to_sql,
      (t[:a] / (t[:b] * 2)).to_sql,
      (t[:a] * Arel.sql("2")).to_sql,
      Arel::Nodes::Addition.new(t[:a], 3).to_sql,
      Arel::Nodes::Subtraction.new(t[:a], 3).to_sql,
      Arel::Nodes::Multiplication.new(t[:a], 3).to_sql,
      Arel::Nodes::Division.new(t[:a], 3).to_sql,
    ]
  end

  def self.grouping_sqls
    t = arel_table
    [
      Arel::Nodes::Grouping.new(t[:a] + 1).to_sql,
      Arel::Nodes::Grouping.new(Arel::Nodes::Grouping.new(t[:a] + 1)).to_sql,
      Arel::Nodes::Grouping.new(t[:a].eq(1)).and(t[:b].eq(2)).to_sql,
      Arel::Nodes::Grouping.new(t[:a].eq(1)).or(t[:b].eq(2)).to_sql,
      t[:a].eq(1).and(t[:b].eq(2)).to_sql,
      Arel::Nodes::Grouping.new(Arel::Nodes::InfixOperation.new("+", t[:a], 1)).to_sql,
    ]
  end

  def self.infix_chain_sqls
    t = arel_table
    op = Arel::Nodes::InfixOperation.new("+", t[:a], t[:b])
    [
      op.asc.to_sql,
      op.desc.to_sql,
      op.eq(10).to_sql,
      op.as("total").to_sql,
    ]
  end

  def self.rescue_unsupported_scalar(bad)
    node = arel_table[:a] + bad
    node.to_sql
  rescue Arel::Visitors::UnsupportedVisitError => e
    "rescued:#{e.class.name}:#{e.message}"
  end

  def self.bump_price_for(title, delta)
    where(title: title).update_all(price: arel_table[:price] + delta)
  end

  def self.scale_price_for(title, factor)
    where(title: title).update_all(price: arel_table[:price] * factor)
  end
end
"#;

const SCRIPT: &str = r##"
require "bigdecimal"
require "date"
require "set"

def assert_eq(label, want, got)
  raise "#{label}: expected #{want.inspect}, got #{got.inspect}" unless want == got
end

t = Item.arel_table

# 1. Hierarchy and accessors
assert_eq("InfixOperation < Node", true, Arel::Nodes::InfixOperation < Arel::Nodes::Node)
assert_eq("Addition < InfixOperation", true, Arel::Nodes::Addition < Arel::Nodes::InfixOperation)
assert_eq("Subtraction < InfixOperation", true, Arel::Nodes::Subtraction < Arel::Nodes::InfixOperation)
assert_eq("Multiplication < InfixOperation", true, Arel::Nodes::Multiplication < Arel::Nodes::InfixOperation)
assert_eq("Division < InfixOperation", true, Arel::Nodes::Division < Arel::Nodes::InfixOperation)
assert_eq("UnsupportedVisitError < StandardError", true, Arel::Visitors::UnsupportedVisitError < StandardError)
assert_eq("UnsupportedVisitError not < ArelError", false, !!(Arel::Visitors::UnsupportedVisitError < Arel::ArelError))

concat = Item.infix_concat
assert_eq("concat.operator", "||", concat.operator)
assert_eq("concat.left", "items.title", concat.left.to_sql)
assert_eq("concat.right", "'!'", concat.right.to_sql)
assert_eq("concat.to_sql", "items.title || '!'", concat.to_sql)
assert_eq("concat.to_s", "items.title || '!'", concat.to_s)
assert_eq("Addition#operator", :+, Arel::Nodes::Addition.new(t[:a], 1).operator)
assert_eq("Subtraction#operator", :-, Arel::Nodes::Subtraction.new(t[:a], 1).operator)
assert_eq("Multiplication#operator", :*, Arel::Nodes::Multiplication.new(t[:a], 1).operator)
assert_eq("Division#operator", :/, Arel::Nodes::Division.new(t[:a], 1).operator)

# 2. Arel::Math node classes, precedence, and no SqlLiteral/Node leakage
sum_node = t[:a] + t[:b]
assert_eq("+ returns Grouping", Arel::Nodes::Grouping, sum_node.class)
assert_eq("+ inner is Addition", Arel::Nodes::Addition, sum_node.expr.class)
assert_eq("- returns Grouping", Arel::Nodes::Grouping, (t[:a] - 1).class)
assert_eq("- inner is Subtraction", Arel::Nodes::Subtraction, (t[:a] - 1).expr.class)
assert_eq("* returns Multiplication", Arel::Nodes::Multiplication, (t[:a] * 2).class)
assert_eq("/ returns Division", Arel::Nodes::Division, (t[:a] / 3).class)

assert_eq(
  "precedence_sqls",
  [
    "(items.a + items.b)",
    "(items.a - 1)",
    "items.a * 2",
    "items.a / 3",
    "(items.a + items.b) * 2",
    "(items.a * 2 + 1)",
    "items.a / items.b * 2",
    "items.a * 2",
    "items.a + 3",
    "items.a - 3",
    "items.a * 3",
    "items.a / 3",
  ],
  Item.precedence_sqls,
)

# Math on other expression nodes
assert_eq("Quoted +", "(1 + 2)", (Arel::Nodes.build_quoted(1) + 2).to_sql)
assert_eq("NamedFunction +", "(SUM(items.a) + 1)", (t[:a].sum + 1).to_sql)
assert_eq("Case *", "CASE items.a WHEN 1 THEN 10 ELSE 0 END * 2", (Arel::Nodes::Case.new(t[:a]).when(1).then(10).else(0) * 2).to_sql)
assert_eq("True +", "(TRUE + 1)", (Arel::Nodes::True.new + 1).to_sql)
assert_eq("False +", "(FALSE + 1)", (Arel::Nodes::False.new + 1).to_sql)
assert_eq("Not +", "(NOT (items.a = 1) + 1)", (t[:a].eq(1).not + 1).to_sql)
assert_eq("Ascending +", "(items.a ASC + 1)", (t[:a].asc + 1).to_sql)

# SqlLiteral, Arel.star, #as, and bare Node must NOT respond to Arel::Math
assert_eq("SqlLiteral no +", false, Arel.sql("1").respond_to?(:+))
assert_eq("Arel.star no +", false, Arel.star.respond_to?(:+))
assert_eq("Attribute#as no +", false, t[:a].as("x").respond_to?(:+))
assert_eq("Node#as no +", false, t[:a].eq(1).as("x").respond_to?(:+))
assert_eq("Node no +", false, Arel::Nodes::Node.new.respond_to?(:+))

# 3. Nested Grouping collapse and lazy Grouping#and / #or
assert_eq(
  "grouping_sqls",
  [
    "(items.a + 1)",
    "(items.a + 1)",
    "((items.a = 1) AND items.b = 2)",
    "((items.a = 1) OR items.b = 2)",
    "(items.a = 1 AND items.b = 2)",
    "(items.a + 1)",
  ],
  Item.grouping_sqls,
)

# 4. InfixOperation chaining
assert_eq(
  "infix_chain_sqls",
  [
    "items.a + items.b ASC",
    "items.a + items.b DESC",
    "items.a + items.b = 10",
    "items.a + items.b AS total",
  ],
  Item.infix_chain_sqls,
)

# 5. SelectManager, Array, Set, Integer operands
sub = t.project(t[:a]).where(t[:b].gt(0))
assert_eq(
  "SelectManager operand",
  "items.a IN (SELECT items.a FROM \"items\" WHERE items.b > 0)",
  Arel::Nodes::InfixOperation.new("IN", t[:a], sub).to_sql,
)
assert_eq(
  "Array operand",
  "items.a IN 1, 2, items.b",
  Arel::Nodes::InfixOperation.new("IN", t[:a], [1, 2, t[:b]]).to_sql,
)
assert_eq(
  "Set operand",
  "items.a IN 1, 2",
  Arel::Nodes::InfixOperation.new("IN", t[:a], Set[1, 2]).to_sql,
)

# 6. Lazy construction & exact UnsupportedVisitError vs TypeError dispatch
# Construction itself must NOT raise:
lazy_bad_str = t[:a] + "x"
lazy_bad_nil = t[:a] + nil
lazy_bad_nested = Arel::Nodes::Grouping.new(lazy_bad_str)
lazy_type_err = Arel::Nodes::InfixOperation.new("+", t[:a], 1..3)

assert_eq(
  "compiled rescue UnsupportedVisitError",
  "rescued:Arel::Visitors::UnsupportedVisitError:Unsupported argument type: String. Construct an Arel node instead.",
  Item.rescue_unsupported_scalar("x"),
)

def assert_raises_exact(label, err_class, expected_msg)
  raised = nil
  begin
    yield
  rescue Exception => e
    raised = e
  end
  raise "#{label}: expected #{err_class}, nothing raised" if raised.nil?
  raise "#{label}: expected #{err_class}, got #{raised.class}: #{raised.message}" unless raised.class == err_class
  assert_eq("#{label} message", expected_msg, raised.message)
end

time_sub = Class.new(Time)
unsupported_operands = [
  1.5,
  BigDecimal("1.5"),
  "x",
  :sym,
  true,
  false,
  nil,
  Date.new(2026, 1, 2),
  DateTime.new(2026, 1, 2, 3, 4, 5),
  Time.utc(2026, 1, 2, 3, 4, 5),
  time_sub.utc(2026, 1, 2, 3, 4, 5),
  { a: 1 },
  Item,
]
unsupported_operands.each do |op|
  node = Arel::Nodes::InfixOperation.new("+", t[:a], op)
  assert_raises_exact(
    "UnsupportedVisitError for #{op.class}",
    Arel::Visitors::UnsupportedVisitError,
    "Unsupported argument type: #{op.class}. Construct an Arel node instead.",
  ) { node.to_sql }
end

assert_raises_exact(
  "lazy string grouping to_sql",
  Arel::Visitors::UnsupportedVisitError,
  "Unsupported argument type: String. Construct an Arel node instead.",
) { lazy_bad_nested.to_sql }
assert_raises_exact(
  "lazy nil grouping to_sql",
  Arel::Visitors::UnsupportedVisitError,
  "Unsupported argument type: NilClass. Construct an Arel node instead.",
) { lazy_bad_nil.to_sql }
assert_raises_exact(
  "Array containing String",
  Arel::Visitors::UnsupportedVisitError,
  "Unsupported argument type: String. Construct an Arel node instead.",
) { Arel::Nodes::InfixOperation.new("IN", t[:a], [1, "bad"]).to_sql }

# A TimeWithZone-style proxy that overrides `is_a?(Time)` to return true without
# having Time in `class.ancestors` must raise TypeError (matching Rails' Visitor).
class FakeTimeWithZone
  def is_a?(klass)
    klass == Time || super
  end
end

type_error_operands = [
  Rational(1, 2),
  ActiveSupport::Duration.days(1),
  FakeTimeWithZone.new,
  1..3,
  Item.all,
  Object.new,
  Enumerable,
]
type_error_operands.each do |op|
  node = Arel::Nodes::InfixOperation.new("+", t[:a], op)
  assert_raises_exact(
    "TypeError for #{op.class}",
    TypeError,
    "Cannot visit #{op.class}",
  ) { node.to_sql }
end

assert_raises_exact("lazy range TypeError", TypeError, "Cannot visit Range") { lazy_type_err.to_sql }
assert_raises_exact("Array containing Object", TypeError, "Cannot visit Object") do
  Arel::Nodes::InfixOperation.new("IN", t[:a], [1, Object.new]).to_sql
end

# 7. Live SQLite execution: where, order, select, pluck, update_all
Item.delete_all
Item.create!(title: "Alpha", a: 2, b: 3, price: 10)
Item.create!(title: "Beta",  a: 5, b: 4, price: 20)
Item.create!(title: "Gamma", a: 1, b: 1, price: 30)

assert_eq("where math", ["Alpha", "Beta"], Item.where(Item.sum_expr.gt(4)).order(:id).pluck(:title))
assert_eq("order math", ["Beta", "Alpha", "Gamma"], Item.order(Item.sum_expr.desc).pluck(:title))
assert_eq("pluck sum", [5, 9, 2], Item.order(:id).pluck(Item.sum_expr))
assert_eq("pluck weighted", [10, 18, 4], Item.order(:id).pluck(Item.weighted_expr))
assert_eq("pluck concat", ["Alpha!", "Beta!", "Gamma!"], Item.order(:id).pluck(Item.infix_concat))
assert_eq(
  "select aliased math",
  [["Alpha", 5], ["Beta", 9], ["Gamma", 2]],
  Item.select(t[:title], Item.sum_expr.as("sum_ab")).order(:id).map { |r| [r.title, r.read_attribute("sum_ab")] },
)

Item.bump_price_for("Beta", 5)
Item.scale_price_for("Alpha", 3)
assert_eq("update_all math", [30, 25, 30], Item.order(:id).pluck(:price))
"##;

#[test]
fn arel_infix_operation_and_math_run_on_real_blog() {
    emit_and_run::real_blog()
        .edit(
            "db/schema.rb",
            "  create_table \"comments\"",
            "  create_table \"items\", force: :cascade do |t|\n    t.string \"title\"\n    t.integer \"a\"\n    t.integer \"b\"\n    t.integer \"price\"\n  end\n\n  create_table \"comments\"",
        )
        .write("app/models/item.rb", ITEM_RB)
        .run_ruby(SCRIPT)
        .assert_passes();
}
