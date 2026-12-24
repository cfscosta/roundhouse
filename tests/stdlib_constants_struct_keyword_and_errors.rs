//! Regressions for keyword-initialized Struct superclasses, Rails.backtrace_cleaner,
//! ActiveRecord::IrreversibleMigration, rescuing RecordInvalid#record in errors.merge!,
//! and bundled Ruby stdlib constants (`Date::Infinity`, `BigDecimal::ROUND_*`, `Net::HTTP*`).

#[path = "support/prerequisite.rs"]
#[allow(dead_code)]
mod prerequisite;

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

use roundhouse::project::BuildTarget;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "items", force: :cascade do |t|
    t.string "name", null: false
  end
end
"#;

const ITEM: &str = r#"class Item < ApplicationRecord
  validates :name, presence: true
end
"#;

const BOX_VIEW: &str = r##"class BoxView < Struct.new(:title, :tags, keyword_init: true)
  def summary
    "#{title}:#{tags.size}"
  end
end
"##;

const PROBE: &str = r#"require "bigdecimal"
require "date"
require "net/http"

class Probe
  def self.build_box
    BoxView.new(title: "alpha", tags: ["a", "b"]).summary
  end

  def self.clean_trace
    Rails.backtrace_cleaner.clean(["app/models/item.rb:1:in 'foo'", "/usr/lib/ruby/core.rb:1:in 'bar'"])
  end

  def self.round_half_up(val)
    val.round(2, BigDecimal::ROUND_HALF_UP)
  end

  def self.compare_infinity(date)
    [date <=> Date::Infinity.new, -Date::Infinity.new <=> Date::Infinity.new]
  end

  def self.http_status_kind(response)
    return :unprocessable if response.is_a?(Net::HTTPUnprocessableEntity)
    return :unauthorized if response.is_a?(Net::HTTPUnauthorized)
    return :not_found if response.is_a?(Net::HTTPNotFound)
    return :conflict if response.is_a?(Net::HTTPConflict)
    return :too_many if response.is_a?(Net::HTTPTooManyRequests)
    return :bad_gateway if response.is_a?(Net::HTTPBadGateway)
    :other
  end

  def self.raise_irreversible
    raise ActiveRecord::IrreversibleMigration, "cannot undo"
  end

  def self.merge_rescued_errors
    target = Item.new
    begin
      Item.create!(name: "")
    rescue ActiveRecord::RecordInvalid => invalid
      target.errors.merge!(invalid.record.errors)
    end
    target.errors.full_messages
  end
end
"#;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/item.rb", ITEM)
        .write("app/models/box_view.rb", BOX_VIEW)
        .write("app/models/probe.rb", PROBE)
}

#[test]
fn struct_keyword_superclass_backtrace_cleaner_errors_merge_and_stdlib_constants_run() {
    app()
        .run_ruby(
            r##"
raise "BoxView keyword_init failed" unless Probe.build_box == "alpha:2"

cleaned = Probe.clean_trace
raise "backtrace_cleaner mismatch: #{cleaned.inspect}" unless cleaned == ["app/models/item.rb:1:in 'foo'"]

rounded = Probe.round_half_up(BigDecimal("1.005"))
raise "BigDecimal ROUND_HALF_UP mismatch: #{rounded.inspect}" unless rounded == BigDecimal("1.01")

d1 = Date.new(2026, 1, 1)
cmp = Probe.compare_infinity(d1)
raise "Date::Infinity compare mismatch: #{cmp.inspect}" unless cmp == [-1, -1]

raise "422" unless Probe.http_status_kind(Net::HTTPUnprocessableEntity.new("1.1", "422", "Unprocessable")) == :unprocessable
raise "401" unless Probe.http_status_kind(Net::HTTPUnauthorized.new("1.1", "401", "Unauthorized")) == :unauthorized
raise "404" unless Probe.http_status_kind(Net::HTTPNotFound.new("1.1", "404", "Not Found")) == :not_found
raise "409" unless Probe.http_status_kind(Net::HTTPConflict.new("1.1", "409", "Conflict")) == :conflict
raise "429" unless Probe.http_status_kind(Net::HTTPTooManyRequests.new("1.1", "429", "Too Many")) == :too_many
raise "502" unless Probe.http_status_kind(Net::HTTPBadGateway.new("1.1", "502", "Bad Gateway")) == :bad_gateway

raised = false
begin
  Probe.raise_irreversible
rescue ActiveRecord::IrreversibleMigration => e
  raised = e.message == "cannot undo" && e.is_a?(ActiveRecord::ActiveRecordError)
end
raise "IrreversibleMigration failed" unless raised

msgs = Probe.merge_rescued_errors
raise "errors.merge!(invalid.record.errors) failed: #{msgs.inspect}" unless msgs.any? { |m| m.include?("Name") }

puts "ok"
"##,
        )
        .assert_passes();
}

#[test]
fn positional_struct_superclass_still_refuses_keyword_construction() {
    let (_, errors) = emit_and_run::empty_app()
        .write(
            "app/models/pos_box.rb",
            "class PosBox < Struct.new(:title, :count)\nend\n",
        )
        .write(
            "app/models/caller.rb",
            "class Caller\n  def self.go\n    PosBox.new(title: 'a', count: 1)\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("Struct keyword construction")),
        "positional Struct superclass must still refuse keyword construction: {errors:#?}"
    );
}

#[test]
fn keyword_init_struct_refuses_string_keys_and_object_bigdecimal_is_gated_on_ts() {
    let (_, str_key_errors) = emit_and_run::empty_app()
        .write(
            "app/models/kw_box.rb",
            "class KwBox < Struct.new(:title, :count, keyword_init: true)\nend\n",
        )
        .write(
            "app/models/caller.rb",
            "class Caller\n  def self.go\n    KwBox.new('title' => 'a', 'count' => 1)\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        str_key_errors.iter().any(|e| e.contains("Struct keyword construction")),
        "keyword_init Struct must refuse String keys: {str_key_errors:#?}"
    );

    let (_, narrowed_errors) = emit_and_run::empty_app()
        .write(
            "app/models/http_reader.rb",
            r##"class HttpReader
  def self.summary(response)
    if response.is_a?(Net::HTTPNotFound)
      "#{response.code}:#{response.body}:#{response['x-id']}"
    end
  end
end
"##,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        narrowed_errors.is_empty(),
        "narrowed Net::HTTPNotFound must retain Net::HTTPResponse readers: {narrowed_errors:#?}"
    );

    let (_, ts_errors) = emit_and_run::empty_app()
        .write(
            "app/models/rounder.rb",
            "class Rounder\n  def self.mode\n    Object::BigDecimal::ROUND_HALF_UP\n  end\nend\n",
        )
        .emit(BuildTarget::Typescript);
    assert!(
        ts_errors.iter().any(|e| e.contains("BigDecimal::ROUND_HALF_UP")),
        "Object::BigDecimal::ROUND_HALF_UP must be refused on TypeScript: {ts_errors:#?}"
    );

    // 1. Recomputed Symbol-keyed splat forwarding (`def self.build(opts); KwBox.new(**opts); end`)
    //    and empty splat (`KwBox.new(**{})`) both pass without stale refusal.
    let (_, splat_errors) = emit_and_run::empty_app()
        .write(
            "app/models/kw_box.rb",
            "class KwBox < Struct.new(:title, :count, keyword_init: true)\nend\n",
        )
        .write(
            "app/models/builder.rb",
            r#"class Builder
  def self.build(opts)
    KwBox.new(**opts)
  end

  def self.empty
    KwBox.new(**{})
  end

  def self.run
    build({ title: "a", count: 1 })
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        splat_errors.is_empty(),
        "inferred Symbol-keyed splat and empty splat must pass: {splat_errors:#?}"
    );

    // 2. Reopened keyword Struct with custom `def initialize(attrs)` allows positional Hash construction.
    let (_, reopen_errors) = emit_and_run::empty_app()
        .write(
            "app/models/kw_box.rb",
            "class KwBox < Struct.new(:title, keyword_init: true)\nend\n",
        )
        .write(
            "app/models/kw_box_ext.rb",
            "class KwBox\n  def initialize(attrs)\n    self.title = attrs[\"title\"]\n  end\nend\n",
        )
        .write(
            "app/models/caller.rb",
            "class Caller\n  def self.go\n    KwBox.new({ \"title\" => \"x\" })\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        reopen_errors.is_empty(),
        "reopened Struct with custom initialize must accept positional Hash: {reopen_errors:#?}"
    );

    // 2b. Included module custom `initialize` also overrides keyword_struct flag.
    let (_, inc_errors) = emit_and_run::empty_app()
        .write(
            "app/models/from_hash.rb",
            "module FromHash\n  def initialize(attrs)\n    self.title = attrs[\"title\"]\n  end\nend\n",
        )
        .write(
            "app/models/inc_box.rb",
            "class IncBox < Struct.new(:title, keyword_init: true)\n  include FromHash\nend\n",
        )
        .write(
            "app/models/caller.rb",
            "class Caller\n  def self.go\n    IncBox.new({ \"title\" => \"x\" })\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        inc_errors.is_empty(),
        "Struct with included custom initialize must accept positional Hash: {inc_errors:#?}"
    );

    // 3. App-owned `Loofah::VERSION` is not refused via `Object::Loofah::VERSION` on TypeScript,
    //    and emits `Loofah.VERSION` rather than `Object.Loofah.VERSION`.
    let (ts_dir, app_loofah_errors) = emit_and_run::empty_app()
        .write("app/models/loofah.rb", "module Loofah\n  VERSION = \"1.0\"\nend\n")
        .write(
            "app/models/reader.rb",
            "class Reader\n  def self.ver\n    Object::Loofah::VERSION\n  end\nend\n",
        )
        .emit(BuildTarget::Typescript);
    assert!(
        !app_loofah_errors.iter().any(|e| e.contains("Loofah::VERSION")),
        "app-defined Loofah::VERSION must not be refused as bundled constant: {app_loofah_errors:#?}"
    );
    let reader_ts = [
        "src/lib/reader.ts",
        "src/models/reader.ts",
        "app/models/reader.ts",
        "reader.ts",
    ]
    .iter()
    .find_map(|p| std::fs::read_to_string(ts_dir.join(p)).ok())
    .unwrap_or_else(|| {
        fn find_reader(dir: &std::path::Path) -> Option<String> {
            for entry in std::fs::read_dir(dir).ok()?.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if let Some(found) = find_reader(&path) {
                        return Some(found);
                    }
                } else if path.file_name().and_then(|n| n.to_str()) == Some("reader.ts") {
                    return std::fs::read_to_string(path).ok();
                }
            }
            None
        }
        find_reader(&ts_dir).unwrap_or_default()
    });
    assert!(
        reader_ts.contains("Loofah.VERSION") && !reader_ts.contains("Object.Loofah.VERSION"),
        "expected Loofah.VERSION without Object prefix in TypeScript output:\n{reader_ts}"
    );
}
