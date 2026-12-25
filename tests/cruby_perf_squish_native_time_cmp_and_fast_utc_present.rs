//! Regression tests for CRuby performance hotpaths:
//! 1. Pure-C `String#squish!` / `String#squish` fast path for ASCII and valid
//!    UTF-8 without non-ASCII whitespace lead bytes, preserving Unicode
//!    whitespace fallback, `SafeString#html_safe?` invalidation, and
//!    `FrozenError` on frozen receivers.
//! 2. Native C `Time#<=>` preserved (no Ruby override on `Time#<=>`) while
//!    `ActiveSupport::Duration#<=>` handles `Time <=> Duration` and
//!    `Duration <=> Time` via Ruby's `rb_invcmp`.
//! 3. Canonical-UTC fast path in `ActiveSupport.present_db` / `present`
//!    respecting `use_zone`, `Time.zone=`, `set_default_zone`, direct
//!    `DEFAULT_ZONE` mutations, and non-canonical UTC aliases (`Etc/UTC`/`GMT`).

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema.define(version: 1) do
  create_table :events do |t|
    t.string :label, null: false
    t.datetime :occurred_at
  end
end
"#;

const APPLICATION_RECORD: &str =
    "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n";

const EVENT_MODEL: &str = r#"class Event < ApplicationRecord
end
"#;

#[test]
fn cruby_perf_squish_native_time_cmp_and_fast_utc_present() {
    let run = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("app/models/application_record.rb", APPLICATION_RECORD)
        .write("app/models/event.rb", EVENT_MODEL)
        .write(
            "test/models/perf_squish_time_utc_test.rb",
            r##"require "test_helper"

class PerfSquishTimeUtcTest < ActiveSupport::TestCase
  test "String#squish! pure-C fast path matches Unicode regexp semantics and preserves SafeString/FrozenError" do
    samples = [
      "",
      "   \t\n\r\f\v  ",
      "plain",
      "  hello\t\tworld \n\r\f\v  again  ",
      "  olá\t\tmundo\n\ncafé   ação  çãõ  ",
      "  a\u00A0b  ",
      "  a\u0085b  ",
      "  a\u1680b  ",
      "  a\u2003b\u202Fc  ",
      "  a\u3000b  ",
      "trailing\x00",
      "  \x00lead  ",
      "a\x00  b",
    ]
    samples.each do |s|
      expected = s.dup
      expected.gsub!(/[[:space:]]+/, " ")
      expected.strip!

      actual = s.dup
      ret = actual.squish!
      assert_same actual, ret
      assert_equal expected, actual, "mismatch for #{s.inspect}"
      assert_equal s.encoding, actual.encoding, "encoding changed for #{s.inspect}"
      assert_equal expected, s.squish, "non-destructive squish mismatch for #{s.inspect}"

      # Also exercise dynamic String#squish! / String#squish directly (unlowered)
      dyn = s.dup
      assert_same dyn, dyn.public_send(:squish!)
      assert_equal expected, dyn
      assert_equal expected, s.public_send(:squish)
    end

    # Invalid UTF-8 bytes fall back to gsub! (raising ArgumentError) without corrupting encoding
    bad_utf8 = +"  a\xFF\t  b  ".force_encoding(Encoding::UTF_8)
    refute bad_utf8.valid_encoding?
    bad_utf8_copy = bad_utf8.dup
    assert_raises(ArgumentError) { bad_utf8_copy.squish! }
    assert_equal Encoding::UTF_8, bad_utf8_copy.encoding

    # Frozen strings still raise FrozenError even when already squished
    assert_raises(FrozenError) { "clean".freeze.squish! }
    assert_raises(FrozenError) { "olá".freeze.squish! }
    assert_raises(FrozenError) { "  a\u00A0b  ".freeze.squish! }

    # SafeString#squish! / #squish always clear html_safe? on ASCII, UTF-8, and Unicode space paths
    [
      SafeString.new("<b>ok</b>"),
      SafeString.new("<b>olá   mundo</b>"),
      SafeString.new("<b>a\u00A0b</b>"),
    ].each do |ss|
      copy = ss.squish
      assert_instance_of SafeString, copy
      refute copy.html_safe?, "squish copy must be unsafe for #{ss.inspect}"
      assert ss.html_safe?, "squish must not mutate receiver"

      ret = ss.squish!
      assert_same ss, ret
      refute ss.html_safe?, "squish! must mark SafeString unsafe for #{ss.inspect}"
    end
  end

  test "Time#<=> remains native C method while Time <=> Duration comparisons stay exact" do
    # Native C Time#<=> has nil source_location (no Ruby wrapper breaking OPTIMIZED_CMP / BOP)
    assert_nil Time.instance_method(:<=>).source_location

    t0 = Time.at(0)
    assert_equal false, (t0 <= 2440587.seconds)
    assert_equal true, (t0 <= 2440589.seconds)
    assert_equal false, t0.public_send(:<=, 2440587.seconds)
    assert_equal true, t0.public_send(:<=, 2440589.seconds)
    assert_equal 0, (t0 <=> 2440587.5.seconds)
    assert_equal 0, (2440587.5.seconds <=> t0)
    assert_equal 1, (t0 <=> 1.hour)
    assert_equal(-1, (1.hour <=> t0))
    assert_equal false, (t0 <= 1.hour)
    assert_equal true, (t0 > 1.hour)
    assert_equal true, t0.public_send(:>, 1.hour)
    assert_equal true, (t0 == 2440587.5.seconds)
    assert_equal false, (2440587.5.seconds == t0)

    # Normal Time sorting uses native C comparison cleanly
    times = [
      Time.utc(2026, 5, 3, 10, 0, 0),
      Time.utc(2026, 5, 1, 10, 0, 0),
      Time.utc(2026, 5, 2, 10, 0, 0),
    ]
    assert_equal [1, 2, 3], times.sort.map(&:day)
  end

  test "canonical-UTC present_db/present fast path honors use_zone, Time.zone=, set_default_zone, and DEFAULT_ZONE.clear" do
    t_utc = Time.utc(2026, 6, 15, 12, 0, 0)
    ev = Event.create!(label: "E1", occurred_at: t_utc)
    loaded = Event.find(ev.id)

    # Canonical UTC fast path returns unfrozen UTC Time without mutating frozen cached input
    assert_equal 0, loaded.occurred_at.utc_offset
    assert loaded.occurred_at.utc?
    refute loaded.occurred_at.frozen?

    frozen_t = t_utc.dup.freeze
    pres_f = ActiveSupport.present_db(frozen_t)
    refute_same frozen_t, pres_f
    refute pres_f.frozen?
    assert pres_f.utc?

    # Non-UTC Time still converts to UTC even when canonical UTC fast path is active
    sp_t = t_utc.getlocal(-10_800)
    pres_sp = ActiveSupport.present_db(sp_t)
    assert pres_sp.utc?
    assert_equal t_utc.to_i, pres_sp.to_i

    # ActiveSupport.use_zone temporarily disables fast path and restores it cleanly on exit
    ActiveSupport.use_zone("America/Sao_Paulo") do
      in_sp = loaded.occurred_at
      assert_equal(-10_800, in_sp.utc_offset)
      assert_equal "America/Sao_Paulo", in_sp.time_zone.name
    end
    assert_equal 0, ActiveSupport.instance_variable_get(:@__rh_thread_tz_depth)
    assert loaded.occurred_at.utc?

    # Time.zone= disables fast path while set and restores depth when cleared
    begin
      Time.zone = "America/New_York"
      in_ny = loaded.occurred_at
      assert_equal(-14_400, in_ny.utc_offset)
      assert_equal "America/New_York", in_ny.time_zone.name
    ensure
      Time.zone = nil
    end
    assert_equal 0, ActiveSupport.instance_variable_get(:@__rh_thread_tz_depth)
    assert loaded.occurred_at.utc?

    # Direct DEFAULT_ZONE mutation is never fooled by stale canonical UTC cache
    prev_default = ActiveSupport::DEFAULT_ZONE.first
    begin
      ActiveSupport::DEFAULT_ZONE.clear
      local_t = ActiveSupport.present_db(t_utc)
      assert_equal t_utc.getlocal.utc_offset, local_t.utc_offset

      # Non-canonical UTC alias ("Etc/UTC") tags RH_TIME_ZONES cleanly
      ActiveSupport.set_default_zone("Etc/UTC")
      etc_t = ActiveSupport.present_db(t_utc)
      assert_equal "Etc/UTC", etc_t.time_zone.name
    ensure
      ActiveSupport::DEFAULT_ZONE.clear
      ActiveSupport::DEFAULT_ZONE << prev_default if prev_default
    end

    # Tagged non-UTC time converted to UTC in place still gets cleaned by present_db/present
    ny_mut = ActiveSupport.in_time_zone(t_utc, "America/New_York")
    ny_mut.utc
    cleaned_db = ActiveSupport.present_db(ny_mut)
    refute_same ny_mut, cleaned_db
    assert_equal "UTC", cleaned_db.localtime(-14_400).time_zone.name
    cleaned_p = ActiveSupport.present(ny_mut)
    refute_same ny_mut, cleaned_p
    assert_equal "UTC", cleaned_p.localtime(-14_400).time_zone.name

    # After restoring UTC default, an Etc/UTC-tagged Time is still cleaned back to UTC
    etc_tagged = ActiveSupport.in_time_zone(t_utc, "Etc/UTC")
    assert_equal "Etc/UTC", etc_tagged.time_zone.name
    back_to_utc = ActiveSupport.present_db(etc_tagged)
    assert_equal "UTC", back_to_utc.time_zone.name
  end
end
"##,
        )
        .run_test("test/models/perf_squish_time_utc_test.rb");

    run.assert_passes();
}
