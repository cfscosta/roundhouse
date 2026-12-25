//! CRuby I18n available_named Hash index, cached NumberHelper I18n locale
//! profiles + integer number_to_delimited fast path, and bounded GzipCache
//! raw-body threshold & FIFO byte eviction.

#[path = "support/prerequisite.rs"]
#[allow(dead_code)]
mod prerequisite;

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

use std::path::Path;
use std::process::Command;

#[test]
fn cruby_number_helper_i18n_cache_and_available_locales_index() {
    emit_and_run::empty_app()
        .write(
            "db/schema.rb",
            r#"ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "items" do |t|
    t.string "name"
  end
end
"#,
        )
        .write(
            "config/application.rb",
            r#"module NumberI18nCache
  class Application < Rails::Application
    config.i18n.default_locale = :"pt-BR"
    config.i18n.available_locales = [:"pt-BR", :en, :es]
  end
end
"#,
        )
        .write(
            "config/locales/pt-BR.yml",
            r#"pt-BR:
  number:
    format:
      delimiter: "."
      separator: ","
    currency:
      format:
        unit: "R$"
        format: "%u %n"
"#,
        )
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/item.rb", "class Item < ApplicationRecord\nend\n")
        .write(
            "app/models/english_only_config.rb",
            r#"class EnglishOnlyConfig < ::I18n::Config
  LOCALES = [:en]

  def available_locales
    LOCALES
  end

  def default_locale
    :en
  end
end
"#,
        )
        .run_ruby(
            r##"
def assert_eq(expected, actual, msg = nil)
  raise "#{msg || 'mismatch'}: expected #{expected.inspect}, got #{actual.inspect}" unless expected == actual
end

# 1. I18n.available_named uses O(1) frozen map and stays consistent
assert_eq(:"pt-BR", I18n.available_named("pt-BR"))
assert_eq(:en, I18n.available_named("en"))
assert_eq(:es, I18n.available_named("es"))
assert_eq(nil, I18n.available_named("fr"))
assert_eq(nil, I18n.available_named(""))
assert_eq(:"pt-BR", I18n.locale)
assert_eq(:"pt-BR", I18n.available_named("pt-BR"))

# 2. NumberHelper caches I18n profiles and fast-paths integer number_to_delimited
lookup_calls = 0
orig_lookup = ActiveSupport::NumberHelper.method(:_i18n_lookup)
ActiveSupport::NumberHelper.define_singleton_method(:_i18n_lookup) do |*args|
  lookup_calls += 1
  orig_lookup.call(*args)
end

profile_calls = 0
orig_profile = ActiveSupport::NumberHelper.method(:locale_profile)
ActiveSupport::NumberHelper.define_singleton_method(:locale_profile) do |*args|
  profile_calls += 1
  orig_profile.call(*args)
end

begin
  # Small integers (-999..999) with empty/omitted options skip locale_profile & I18n entirely
  assert_eq("0", ActiveSupport::NumberHelper.number_to_delimited(0))
  assert_eq("42", ActiveSupport::NumberHelper.number_to_delimited(42))
  assert_eq("-999", ActiveSupport::NumberHelper.number_to_delimited(-999))
  assert_eq("999", ActiveSupport::NumberHelper.number_to_delimited(999, {}))
  assert_eq(0, profile_calls, "small integer fast path should skip locale_profile")
  assert_eq(0, lookup_calls, "small integer fast path should skip _i18n_lookup")

  # Swapping I18n.config to EnglishOnlyConfig before caching does not poison the cache
  # and swapping back after caching still enforces locale availability.
  prev_cfg = I18n.config
  begin
    I18n.config = EnglishOnlyConfig.new
    rejected_before = false
    begin
      ActiveSupport::NumberHelper.number_to_delimited(1234, locale: :"pt-BR")
    rescue ArgumentError
      rejected_before = true
    end
    raise "expected pt-BR rejection under EnglishOnlyConfig before caching" unless rejected_before
  ensure
    I18n.config = prev_cfg
  end

  # Large integers format with cached pt-BR delimiter "."
  assert_eq("1.000", ActiveSupport::NumberHelper.number_to_delimited(1000))
  assert_eq("-1.234.567", ActiveSupport::NumberHelper.number_to_delimited(-1234567))
  first_lookups = lookup_calls
  raise "expected initial _i18n_lookup calls" unless first_lookups > 0

  # Repeated calls hit the RCU frozen profile cache with 0 additional _i18n_lookup calls
  assert_eq("12.345.678", ActiveSupport::NumberHelper.number_to_delimited(12345678))
  assert_eq("R$ 1.234,50", ActiveSupport::NumberHelper.number_to_currency(1234.5))
  assert_eq(first_lookups, lookup_calls, "expected 0 extra _i18n_lookup calls on cached locale")

  # Swapping I18n.config to EnglishOnlyConfig AFTER caching still rejects pt-BR
  prev_cfg = I18n.config
  begin
    I18n.config = EnglishOnlyConfig.new
    rejected_after = false
    begin
      ActiveSupport::NumberHelper.number_to_delimited(1234, locale: :"pt-BR")
    rescue ArgumentError
      rejected_after = true
    end
    raise "expected pt-BR rejection under EnglishOnlyConfig after caching" unless rejected_after
  ensure
    I18n.config = prev_cfg
  end
  assert_eq("1.234", ActiveSupport::NumberHelper.number_to_delimited(1234, locale: :"pt-BR"))

  # Switching locale resolves :en profile cleanly
  prev_locale = I18n.locale
  begin
    I18n.locale = :en
    assert_eq("1,234,567", ActiveSupport::NumberHelper.number_to_delimited(1234567))
    assert_eq("$1,234.50", ActiveSupport::NumberHelper.number_to_currency(1234.5))
  ensure
    I18n.locale = prev_locale
  end

  # Explicit invalid locale still raises even on small integers
  raised = false
  begin
    ActiveSupport::NumberHelper.number_to_delimited(5, locale: :zz_nonexistent)
  rescue ArgumentError
    raised = true
  end
  raise "expected ArgumentError for unsupported explicit locale" unless raised

  # Custom delimiter/pattern and floats preserve exact Rails parity
  assert_eq("1_234_567", ActiveSupport::NumberHelper.number_to_delimited(1234567, delimiter: "_"))
  assert_eq("1.234,56", ActiveSupport::NumberHelper.number_to_delimited(1234.56))

  # register_locale invalidates the cached profile
  ActiveSupport::NumberHelper.register_locale(:"pt-BR", ",", " ")
  assert_eq("1 234 567", ActiveSupport::NumberHelper.number_to_delimited(1234567))
ensure
  ActiveSupport::NumberHelper.define_singleton_method(:_i18n_lookup, orig_lookup)
  ActiveSupport::NumberHelper.define_singleton_method(:locale_profile, orig_profile)
end
puts "OK"
"##,
        )
        .assert_passes();
}

#[test]
fn cruby_gzip_cache_skips_oversized_bodies_and_bounds_store_bytes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = r#"
require "zlib"
require_relative "runtime/spinel/scaffold/ruby_overlay/runtime/gzip_cache"

# 1. Oversized body (> 512 KiB) still compresses accurately without retaining @last_raw or @store
huge = ("0123456789abcdef" * 40_000) # 640 KiB
raise "expected huge > MAX_CACHEABLE_RAW_BYTES" unless huge.bytesize > GzipCache::MAX_CACHEABLE_RAW_BYTES

gzip_calls = 0
orig_gzip = Zlib.method(:gzip)
Zlib.define_singleton_method(:gzip) do |raw|
  gzip_calls += 1
  orig_gzip.call(raw)
end

begin
  gz1 = GzipCache.compress(huge)
  gz2 = GzipCache.compress(huge)
  raise "expected valid gzip roundtrip" unless Zlib.gunzip(gz1) == huge && Zlib.gunzip(gz2) == huge
  raise "expected oversized response to bypass cache (2 gzip calls), got #{gzip_calls}" unless gzip_calls == 2
  raise "expected oversized response not to populate @last_raw" unless GzipCache._rh_last_raw_bytes == 0
  raise "expected oversized response not to populate @store" unless GzipCache._rh_store_bytes == 0

  # 2. Normal response (<= 512 KiB) hits cache and tracks @store_bytes accurately
  small = "hello world " * 100
  gz_s1 = GzipCache.compress(small)
  gz_s2 = GzipCache.compress(small)
  raise "expected cache hit for small body" unless gz_s1.equal?(gz_s2)
  raise "expected gzip_calls == 3, got #{gzip_calls}" unless gzip_calls == 3
  raise "expected @store_bytes == gz_s1.bytesize" unless GzipCache._rh_store_bytes == gz_s1.bytesize
  raise "expected @last_raw cached" unless GzipCache._rh_last_raw_bytes == small.bytesize

  # 3. FIFO byte budget keeps @store_bytes <= MAX_STORE_BYTES under high-entropy payloads
  #    Generate incompressible random-looking payloads (~400 KiB raw -> ~300 KiB gzip each)
  rng = Random.new(42)
  35.times do |i|
    chunk = rng.bytes(400 * 1024)
    out = GzipCache.compress(chunk)
    raise "roundtrip mismatch on #{i}" unless Zlib.gunzip(out) == chunk
    raise "store_bytes exceeded MAX_STORE_BYTES: #{GzipCache._rh_store_bytes}" if GzipCache._rh_store_bytes > GzipCache::MAX_STORE_BYTES
  end
  raise "expected non-zero bounded store_bytes" unless GzipCache._rh_store_bytes > 0 && GzipCache._rh_store_bytes <= GzipCache::MAX_STORE_BYTES

  puts "ALL OK"
ensure
  Zlib.define_singleton_method(:gzip, orig_gzip)
end
"#;
    let out = Command::new("ruby")
        .arg("-e")
        .arg(script)
        .current_dir(root)
        .output()
        .expect("ruby is on PATH");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stdout.contains("ALL OK"),
        "cruby_gzip_cache_skips_oversized_bodies_and_bounds_store_bytes failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
