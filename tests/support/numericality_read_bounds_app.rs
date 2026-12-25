//! `numericality:` bounds the record answers as it validates (a Symbol's method, a lambda) and ones printed with their
//! `.0` (`5.0`, `BigDecimal("7.50")`), and the check over a text column (#1482). `WANT` is activerecord 8.1.4's answer.
//! Shared by `emit_and_run::numericality_read_bounds` (ruby) and `spinel_toolchain::numericality_read_bounds`.

use super::emit_and_run;

const MODEL: &str = r#"class Widget < ApplicationRecord
  LIMIT = 4
  validates :price, numericality: { equal_to: :lim }, allow_nil: true
  validates :amount, numericality: { other_than: ->(r) { r.lim }, less_than: BigDecimal("7.50") }, allow_nil: true
  validates :ratio, numericality: { less_than_or_equal_to: :max_stock, greater_than: -> { floor }, equal_to: 5.0, allow_nil: true }
  validates :code, numericality: { other_than: :amount }, allow_blank: true
  validates_numericality_of :big, greater_than: ->(r) { r.lim * 2 }, only_integer: true, allow_nil: true

  def self.floor
    1.5
  end

  def lim
    LIMIT + 1
  end
end
"#;

const COLUMNS: &str = "create_table \"widgets\", force: :cascade do |t|\n    t.integer \"price\"\n    t.integer \"max_stock\"\n    t.decimal \"amount\", precision: 10, scale: 2\n    t.float \"ratio\"\n    t.string \"code\"\n    t.bigint \"big\"\n  end\n\n  create_table \"articles\", force: :cascade do |t|";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", COLUMNS)
        .write("app/models/widget.rb", MODEL)
}

pub const SCRIPT: &str = r##"def check(label, record, want)
  record.valid?
  got = record.errors.to_a
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
check("a Symbol's method", Widget.new(price: 5), [])
check("a Symbol's method, failing", Widget.new(price: 6), ["Price must be equal to 5"])
check("allow_nil", Widget.new(price: nil), [])
check("not a number", Widget.new(price: "abc"), ["Price is not a number"])
check("a lambda taking the record", Widget.new(amount: 5), ["Amount must be other than 5"])
check("a BigDecimal", Widget.new(amount: "7.5"), ["Amount must be less than 7.5"])
check("a class-side lambda, Rails' order", Widget.new(ratio: 1, max_stock: 0), ["Ratio must be greater than 1.5", "Ratio must be equal to 5.0", "Ratio must be less than or equal to 0"])
check("every bound holds", Widget.new(ratio: 5, max_stock: 5), [])
check("a text column's number", Widget.new(code: "6", amount: 3), [])
check("a decimal column's bound", Widget.new(code: "3.0", amount: 3), ["Code must be other than 3.0"])
check("a text column's text", Widget.new(code: "abc", amount: 3), ["Code is not a number"])
check("allow_blank", Widget.new(code: "", amount: 3), [])
check("not an integer ends the check", Widget.new(big: "5.5"), ["Big must be an integer"])
check("an integer too small", Widget.new(big: 10), ["Big must be greater than 10"])
begin
  Widget.new(code: "1").valid?
  raise "a nil bound passed"
rescue TypeError => e
  raise e.message unless e.message == "can't convert nil into Float"
end
puts "read bounds passed"
"##;
