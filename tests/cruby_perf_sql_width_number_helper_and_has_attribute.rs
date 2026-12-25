//! CRuby allocation-cutting fast paths for:
//! 1. `ActiveSupport::NumberHelper` (`valid_decimal_string?`, `symbolize_options`,
//!    and `number_to_delimited` with options / decimals / signs / edge cases).
//! 2. `ActiveRecord::Relation#sql_projection_width` byte-scanning and fast-path
//!    parity with nested expressions, quoted commas, UTF-8 text, and wildcards.
//! 3. `SelectedAliasAccessors` (`has_attribute?`, `respond_to?`, `method_missing`,
//!    `respond_to_missing?`) using zero-alloc `Symbol#name` lookups.

#[path = "support/prerequisite.rs"]
#[allow(dead_code)]
mod prerequisite;

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

#[test]
fn cruby_perf_sql_width_number_helper_and_has_attribute() {
    emit_and_run::empty_app()
        .write(
            "db/schema.rb",
            r#"ActiveRecord::Schema[8.1].define(version: 2026_01_01_000000) do
  create_table "entries", force: :cascade do |t|
    t.string "title", null: false
    t.integer "amount", default: 0, null: false
  end
end
"#,
        )
        .write(
            "app/models/entry.rb",
            r#"class Entry < ActiveRecord::Base
end
"#,
        )
        .write(
            "test/models/entry_perf_test.rb",
            r##"require "test_helper"

class EntryPerfTest < ActiveSupport::TestCase
  test "number helper fast paths, byte-scanned sql_projection_width, and symbol alias lookups" do
    nh = ActiveSupport::NumberHelper
    assert_equal true, nh.valid_decimal_string?("12345.67")
    assert_equal true, nh.valid_decimal_string?("  -123.4  ")
    assert_equal true, nh.valid_decimal_string?("+0.5")
    assert_equal true, nh.valid_decimal_string?(".5")
    assert_equal true, nh.valid_decimal_string?("42.")
    assert_equal false, nh.valid_decimal_string?("")
    assert_equal false, nh.valid_decimal_string?("   ")
    assert_equal false, nh.valid_decimal_string?(".")
    assert_equal false, nh.valid_decimal_string?("1e5")
    assert_equal false, nh.valid_decimal_string?("1d5")
    assert_equal false, nh.valid_decimal_string?("1.2.3")
    assert_equal false, nh.valid_decimal_string?("abc")
    assert_equal false, nh.valid_decimal_string?("\xff".dup.force_encoding(Encoding::UTF_8))

    sym_opts = { delimiter: ".", separator: ",", raise: true }
    norm = nh.symbolize_options(sym_opts)
    refute_same sym_opts, norm
    assert_equal sym_opts, norm
    norm.delete(:raise)
    assert_equal true, sym_opts[:raise], "mutating symbolize_options result must not mutate caller Hash"
    assert_equal({ delimiter: ".", separator: "," }, nh.symbolize_options({ "delimiter" => ".", "separator" => "," }))
    empty_norm = nh.symbolize_options({}.freeze)
    refute empty_norm.frozen?, "empty symbolize_options result must be mutable"
    assert_equal "1,234", ActionView::Helpers::NumberHelper.delegate_number_helper_method(:number_with_delimiter, 1234, {}.freeze)
    caller_opts = { delimiter: ".", raise: true }
    assert_equal "1.234", ActionView::Helpers::NumberHelper.delegate_number_helper_method(:number_with_delimiter, 1234, caller_opts)
    assert_equal true, caller_opts[:raise]

    default_proc_opts = Hash.new { |_h, k| raise "unexpected default_proc lookup for #{k.inspect}" }
    default_proc_opts[:delimiter] = "."
    assert_equal "1.234.56", nh.number_to_delimited("1234.56", default_proc_opts)

    assert_equal "1,234,567", nh.number_to_delimited(1234567)
    assert_equal "1.234.567,89", nh.number_to_delimited("1234567.89", delimiter: ".", separator: ",")
    assert_equal "-1.234,50", nh.number_to_delimited("-1234.50", delimiter: ".", separator: ",")
    assert_equal "+1,234.5", nh.number_to_delimited("+1234.5")
    assert_equal ".5", nh.number_to_delimited(".5")
    assert_equal "1,234", nh.number_to_delimited("1234.")
    assert_equal "not-a-num", nh.number_to_delimited("not-a-num", delimiter: ".")
    assert_equal "$1,234.50", nh.number_to_currency(1234.5)
    assert_equal "12.35%", nh.number_to_percentage(12.346, precision: 2)
    assert_equal "1_23_456", nh.number_to_delimited(123456, delimiter: "_", delimiter_pattern: /(\d)(?=(\d\d)+(\d)(?!\d))/)

    assert_raises(ArgumentError) do
      nh.number_to_delimited(1234.5, locale: :no_such_locale, delimiter: ".", separator: ",")
    end

    e1 = Entry.create!(title: "Ação", amount: 1500)
    e2 = Entry.create!(title: "Beta", amount: 2500)
    rel = Entry.all

    [
      "entries.id",
      "COUNT(*)",
      "entries.id, COALESCE(entries.title, 'ação, teste'), SUM(entries.amount)",
      "entries.*",
      "entries.id, (CASE WHEN entries.amount > 0 THEN 'a,b' ELSE 'c,d' END) AS tag",
      "entries.id, [amount]",
      "1 AS \u042A, 2 AS second".encode("Shift_JIS")
    ].each do |expr|
      assert_equal rel.send(:rh_shared_sql_projection_width, expr), rel.send(:sql_projection_width, expr), "width for #{expr}"
    end

    plucked = Entry.order(:id).pluck(Arel.sql("entries.id, COALESCE(entries.title, 'a, b'), entries.amount + 1"))
    assert_equal [[e1.id, "Ação", 1501], [e2.id, "Beta", 2501]], plucked

    rec = Entry.select("entries.id, entries.amount * 2 AS doubled_amount").where(id: e1.id).first
    assert_equal true, rec.has_attribute?(:id)
    assert_equal true, rec.has_attribute?(:doubled_amount)
    assert_equal true, rec.has_attribute?("doubled_amount")
    assert_equal false, rec.has_attribute?(:title)
    assert_equal false, rec.has_attribute?(:missing_alias)
    assert_equal true, rec.respond_to?(:doubled_amount)
    assert_equal 3000, rec.public_send(:doubled_amount)
    assert_equal 3000, rec[:doubled_amount]
  end
end
"##,
        )
        .run_test("test/models/entry_perf_test.rb")
        .assert_passes();
}
