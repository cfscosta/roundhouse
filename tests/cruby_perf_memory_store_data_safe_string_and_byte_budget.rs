//! CRuby Rails::MemoryStore zero-Marshal SafeString fast path, immutable
//! subtree sharing, full-key shard distribution, and default 32 MiB byte
//! budget eviction (leaving Data/Struct on Marshal).

use std::path::Path;
use std::process::Command;

#[path = "support/prerequisite.rs"]
mod prerequisite;

#[test]
fn cruby_memory_store_safe_string_data_struct_and_byte_budget() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = r#"
require_relative "runtime/spinel/scaffold/ruby_overlay/runtime/active_support_core_ext"
require_relative "runtime/spinel/scaffold/ruby_overlay/runtime/rails_cache"

MetricRow = Data.define(:name, :items) do
  def total
    items.length
  end
end

FrozenPoint = Data.define(:x, :y)
EntryStruct = Struct.new(:label, :tags)

marshal_dumps = 0
marshal_loads = 0
orig_dump = Marshal.method(:dump)
orig_load = Marshal.method(:load)
Marshal.define_singleton_method(:dump) do |*args|
  marshal_dumps += 1
  orig_dump.call(*args)
end
Marshal.define_singleton_method(:load) do |*args|
  marshal_loads += 1
  orig_load.call(*args)
end

begin
  store = Rails::MemoryStore.new

  # 1. SafeString bypasses Marshal, preserves html_safe? (true and false), and isolates mutations
  safe = SafeString.new("<b>ok</b>")
  store.write("frag_safe", safe)
  safe.safe_concat("<i>mut</i>")
  hit = store.read("frag_safe")
  raise "expected SafeString, got #{hit.class}" unless hit.instance_of?(SafeString)
  raise "expected html_safe?" unless hit.html_safe?
  raise "mutation leaked: #{hit.inspect}" unless hit == "<b>ok</b>"
  hit.safe_concat("<em>local</em>")
  raise "read mutation leaked" unless store.read("frag_safe") == "<b>ok</b>"

  raw_str_hit = store.read_str("frag_safe")
  raise "read_str should share frozen SafeString" unless raw_str_hit.instance_of?(SafeString) && raw_str_hit.frozen? && raw_str_hit.html_safe?

  unsafe_ss = SafeString.new("<span>x</span>")
  unsafe_ss.squish!
  raise "expected unsafe SafeString" if unsafe_ss.html_safe?
  store.write("frag_unsafe", unsafe_ss)
  unsafe_hit = store.read("frag_unsafe")
  raise "expected unsafe SafeString back" unless unsafe_hit.instance_of?(SafeString) && !unsafe_hit.html_safe?

  # 2. Plain Array/Hash graphs containing SafeString bypass Marshal and preserve safety/isolation
  nested_safe = SafeString.new("<em>M</em>")
  store.write("plain_graph", { title: nested_safe, items: [1, +"a"] })
  nested_safe.safe_concat("!")
  pg1 = store.read("plain_graph")
  raise "expected nested SafeString safe" unless pg1[:title].instance_of?(SafeString) && pg1[:title].html_safe? && pg1[:title] == "<em>M</em>"
  pg1[:items] << 2
  pg2 = store.read("plain_graph")
  raise "read mutation leaked in plain graph" unless pg2[:items] == [1, "a"]

  # 3. Deeply immutable plain Arrays/Hashes return zero-copy; CopyBox shares immutable subtrees
  deep_sub = [{ x: 1, y: 2 }.freeze, { x: 3, y: 4 }.freeze].freeze
  store.write("frozen_arr", deep_sub)
  raise "expected zero-copy immutable Array" unless store.read("frozen_arr").equal?(deep_sub)

  mixed = { imm: deep_sub, mut: [+"m"] }
  store.write("mixed_imm_sub", mixed)
  mixed_hit1 = store.read("mixed_imm_sub")
  mixed_hit2 = store.read("mixed_imm_sub")
  raise "expected deeply-immutable subtree shared zero-copy" unless mixed_hit1[:imm].equal?(deep_sub) && mixed_hit2[:imm].equal?(deep_sub)
  mixed_hit1[:mut][0] << "!"
  raise "mutable sibling leaked across CopyBox reads" unless mixed_hit2[:mut] == ["m"]

  # 4. Large plain graphs (>20,000 nodes) stay on CopyBox without Marshal fallback
  large_items = Array.new(25_000) { |idx| [idx, idx + 1].freeze }
  store.write("large_plain_graph", large_items)
  large_hit = store.read("large_plain_graph")
  raise "expected large graph length 25000" unless large_hit.length == 25_000 && large_hit[24_999] == [24_999, 25_000]

  # 4b. Non-UTC Time with RH_TIME_ZONES preserves zone across CopyBox write/read
  unless ActiveSupport.const_defined?(:RH_TIME_ZONES)
    ActiveSupport.const_set(:RH_TIME_ZONES, ObjectSpace::WeakMap.new)
  end
  tz_time = Time.utc(2026, 6, 1, 15, 0, 0).getlocal(-10_800)
  ActiveSupport::RH_TIME_ZONES[tz_time] = "America/Sao_Paulo".freeze
  store.write("zoned_time", [tz_time])
  tz_hit = store.read("zoned_time")[0]
  raise "expected fresh Time copy" if tz_hit.equal?(tz_time)
  raise "expected RH_TIME_ZONES preserved, got #{ActiveSupport::RH_TIME_ZONES[tz_hit].inspect}" unless ActiveSupport::RH_TIME_ZONES[tz_hit] == "America/Sao_Paulo"

  # 4c. Keys with identical prefixes and suffixes spread across multiple shards
  shard_set = {}
  64.times { |idx| shard_set[store.send(:shard_of, "metric/v6/#{idx}/30d-29926770/#{idx * 75}//1798027527/")] = true }
  raise "expected keys with shared prefix/suffix to spread across shards, got only #{shard_set.size}" unless shard_set.size >= 16

  raise "expected 0 Marshal dumps/loads for SafeString/plain Array/Hash fast paths, got #{marshal_dumps}/#{marshal_loads}" unless marshal_dumps == 0 && marshal_loads == 0

  # 5. Data and Struct stay on Marshal (faster in C), preserving isolation, DAG identity, and SafeString safety
  row = MetricRow.new(name: SafeString.new("<b>alpha</b>"), items: [1, 2])
  store.write("metric_row", { rows: [row, row] })
  raise "expected Data to use Marshal" unless marshal_dumps >= 1
  row.items << 99
  m1 = store.read("metric_row")
  raise "expected MetricRow" unless m1[:rows][0].instance_of?(MetricRow)
  raise "expected DAG identity preserved" unless m1[:rows][0].equal?(m1[:rows][1])
  raise "write mutation leaked into Data" unless m1[:rows][0].items == [1, 2]
  raise "expected SafeString inside Data to stay html_safe?" unless m1[:rows][0].name.instance_of?(SafeString) && m1[:rows][0].name.html_safe?

  before_st = marshal_dumps
  st = EntryStruct.new(+"card", ["a", "b"])
  store.write("entry_struct", [st, st])
  raise "expected Struct to use Marshal" unless marshal_dumps > before_st
  st.tags << "c"
  s1 = store.read("entry_struct")
  raise "expected EntryStruct" unless s1[0].instance_of?(EntryStruct) && s1[0].tags == ["a", "b"]

  # 5b. Singleton-method String / extended SafeString fall back to Marshal
  before_sm = marshal_dumps
  sm_str = +"plain"
  sm_str.define_singleton_method(:tag) { :hi }
  begin
    store.write("singleton_str", sm_str)
  rescue TypeError
    # Marshal refuses objects with singleton methods, matching Rails MemoryStore
  end
  raise "expected singleton-method String to bypass fast path" unless marshal_dumps > before_sm

  module BadDupMod
    def dup
      self
    end
  end
  before_ext_ss = marshal_dumps
  ext_ss = SafeString.new("<b>x</b>")
  ext_ss.extend(BadDupMod)
  store.write("extended_ss", [ext_ss])
  raise "expected Marshal fallback for extended SafeString" unless marshal_dumps > before_ext_ss

  # 6. Cyclic Data safely falls back to Marshal
  before_cyc = marshal_dumps
  cyc_arr = []
  cyc_data = MetricRow.new(name: "loop", items: cyc_arr)
  cyc_arr << cyc_data
  store.write("cyclic_data", cyc_data)
  raise "expected cyclic Data to use Marshal" unless marshal_dumps > before_cyc
  cyc_hit = store.read("cyclic_data")
  raise "expected cyclic identity after Marshal" unless cyc_hit.items[0].equal?(cyc_hit)

  # 7. Per-shard byte budget evicts expired entries first, then FIFO oldest entries,
  #    and skips entries larger than total store size
  small = Rails::MemoryStore.new(size: 32 * 1024) # 1024 B/shard
  shard_keys = []
  i = 0
  while shard_keys.length < 6
    k = "k_#{i}"
    shard_keys << k if small.send(:shard_of, k) == 0
    i += 1
  end

  small.write(shard_keys[0], "a" * 300, expires_in: 0.001)
  sleep 0.01
  small.write(shard_keys[1], "b" * 400)
  small.write(shard_keys[2], "c" * 400)
  raise "expired key should be evicted" if small.exist?(shard_keys[0])
  raise "live key 1 should remain after evicting expired key 0" unless small.read(shard_keys[1]) == "b" * 400
  raise "live key 2 should be stored" unless small.read(shard_keys[2]) == "c" * 400

  small.write(shard_keys[3], "d" * 500)
  raise "oldest key 1 should be FIFO-evicted on byte budget overflow" if small.exist?(shard_keys[1])
  raise "newest key 3 should be stored" unless small.read(shard_keys[3]) == "d" * 500
  raise "total bytes should stay bounded" unless small._rh_total_bytes <= 2048

  small.write(shard_keys[3], "z" * (40 * 1024))
  raise "oversized write should clear previous key and not store" if small.exist?(shard_keys[3])

  # Two 20 KiB entries in different shards must not exceed the 32 KiB total store budget
  other_shard_key = nil
  j = 0
  while other_shard_key.nil?
    cand = "other_#{j}"
    other_shard_key = cand if small.send(:shard_of, cand) != 0
    j += 1
  end
  small.write(shard_keys[0], "p" * (20 * 1024))
  small.write(other_shard_key, "q" * (20 * 1024))
  raise "aggregate bytes across oversized-shard entries exceeded 32 KiB: #{small._rh_total_bytes}" unless small._rh_total_bytes <= 32 * 1024
  raise "second oversized entry should be stored" unless small.exist?(other_shard_key)

  # Ordinary write into another shard after a near-full oversized write must still respect aggregate 32 KiB cap
  small.clear
  small.write(shard_keys[0], "m" * 32_000)
  small.write(other_shard_key, "n" * 800)
  raise "ordinary write after oversized write exceeded 32 KiB budget: #{small._rh_total_bytes}" unless small._rh_total_bytes <= 32 * 1024
  raise "new ordinary entry must be stored" unless small.read(other_shard_key) == "n" * 800

  # Concurrent increments on an oversized counter (size: 1024 => 32 B/shard) remain atomic
  tiny = Rails::MemoryStore.new(size: 1024)
  tiny.increment("ctr", 1, expires_in: 60)
  threads = 4.times.map do
    Thread.new { 25.times { tiny.increment("ctr", 1, expires_in: 60) } }
  end
  threads.each(&:join)
  raise "expected atomic oversized counter == 101, got #{tiny.read('ctr').inspect}" unless tiny.read("ctr") == 101

  # Concurrent unless_exist between an oversized writer and an ordinary writer on the same key admits exactly one
  race_store = Rails::MemoryStore.new(size: 32 * 1024)
  20.times do |round|
    rk = "race_ue_#{round}"
    results = []
    mu = Mutex.new
    t1 = Thread.new do
      ok = race_store.write(rk, "L" * 2048, unless_exist: true)
      mu.synchronize { results << ok }
    end
    t2 = Thread.new do
      ok = race_store.write(rk, "s", unless_exist: true)
      mu.synchronize { results << ok }
    end
    t1.join
    t2.join
    raise "expected exactly one unless_exist winner, got #{results.inspect}" unless results.count(true) == 1
  end

  # Coordinated oversized admission into a full shard evicts expired entries before live oldest entry
  cap_store = Rails::MemoryStore.new(size: 32 * 1024 * 1024)
  cap_keys = []
  ci = 0
  while cap_keys.length < 1025
    ck = "cap_#{ci}"
    cap_keys << ck if cap_store.send(:shard_of, ck) == 0
    ci += 1
  end
  cap_store.write(cap_keys[0], "oldest_live")
  1022.times { |idx| cap_store.write(cap_keys[idx + 1], "mid_#{idx}") }
  cap_store.write(cap_keys[1023], "soon_expired", expires_in: 0.001)
  sleep 0.01
  cap_store.write(cap_keys[1024], "B" * (2 * 1024 * 1024))
  raise "expired entry should be evicted before oldest live entry on oversized write" if cap_store.exist?(cap_keys[1023])
  raise "oldest live entry should survive when an expired entry frees the slot" unless cap_store.read(cap_keys[0]) == "oldest_live"
  raise "oversized entry should be stored" unless cap_store.exist?(cap_keys[1024])

  big_default_hash = Hash.new("d" * (40 * 1024))
  small.write("big_default", big_default_hash)
  raise "Hash with oversized default should be rejected" if small.exist?("big_default")

  tail_payload = Array.new(260) { [] }
  tail_payload << ("t" * (40 * 1024))
  small.write("big_tail", tail_payload)
  raise "Array with oversized tail past 256 nodes should be rejected" if small.exist?("big_tail")

  small.increment("ctr", 1, expires_in: 60)
  small.increment("ctr", 10**100_000)
  raise "oversized increment counter should not exceed budget" if small.exist?("ctr")
  raise "total store bytes must stay within budget" unless small._rh_total_bytes <= 32 * 1024

  small.clear
  raise "clear must reset byte tracking to 0" unless small._rh_total_bytes == 0

  puts "ALL OK"
ensure
  Marshal.define_singleton_method(:dump, orig_dump)
  Marshal.define_singleton_method(:load, orig_load)
end
"#;
    let mut cmd = Command::new("ruby");
    cmd.arg("-e").arg(script).current_dir(root);
    let Some(out) = prerequisite::output_of(&mut cmd) else {
        return;
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stdout.contains("ALL OK"),
        "cruby_memory_store_safe_string_data_struct_and_byte_budget failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
