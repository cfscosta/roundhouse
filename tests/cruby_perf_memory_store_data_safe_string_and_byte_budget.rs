//! CRuby Rails::MemoryStore zero-Marshal fast paths for SafeString, Data, and
//! Struct graphs, plus per-shard byte budget eviction.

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
CustomInitData = Data.define(:a) do
  def initialize(a:)
    super(a: a.to_i + 1)
  end
end

EntryStruct = Struct.new(:label, :tags)
CustomAssignStruct = Struct.new(:label) do
  def []=(k, v)
    super(k, "wrapped:#{v}")
  end
end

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

  # 2. Data containing mutable Arrays/Hashes bypasses Marshal and isolates mutations
  row = MetricRow.new(name: +"alpha", items: [1, 2])
  store.write("metric_row", { rows: [row, row], title: SafeString.new("<em>M</em>") })
  row.items << 99
  m1 = store.read("metric_row")
  raise "expected MetricRow" unless m1[:rows][0].instance_of?(MetricRow)
  raise "expected DAG identity preserved" unless m1[:rows][0].equal?(m1[:rows][1])
  raise "write mutation leaked into Data" unless m1[:rows][0].items == [1, 2]
  raise "expected nested SafeString safe" unless m1[:title].instance_of?(SafeString) && m1[:title].html_safe?
  m1[:rows][0].items << 3
  m2 = store.read("metric_row")
  raise "read mutation leaked into Data" unless m2[:rows][0].items == [1, 2]

  # 3. Deeply immutable Data returns zero-copy
  fp = FrozenPoint.new(x: 10, y: 20)
  store.write("frozen_point", [fp, fp].freeze)
  fp_hit = store.read("frozen_point")
  raise "expected zero-copy immutable Data" unless fp_hit[0].equal?(fp)

  # 4. Mutable and frozen Structs bypass Marshal and isolate mutations
  st = EntryStruct.new(+"card", ["a", "b"])
  store.write("entry_struct", [st, st])
  st.tags << "c"
  s1 = store.read("entry_struct")
  raise "expected EntryStruct" unless s1[0].instance_of?(EntryStruct)
  raise "expected Struct DAG identity" unless s1[0].equal?(s1[1])
  raise "write mutation leaked into Struct" unless s1[0].tags == ["a", "b"]
  s1[0].tags << "d"
  s2 = store.read("entry_struct")
  raise "read mutation leaked into Struct" unless s2[0].tags == ["a", "b"]

  frozen_st = EntryStruct.new("fixed".freeze, ["k".freeze].freeze).freeze
  store.write("frozen_struct", frozen_st)
  raise "expected zero-copy immutable Struct" unless store.read("frozen_struct").equal?(frozen_st)

  # 4b. CopyBox shares deeply-immutable subtrees zero-copy while isolating mutable siblings
  deep_sub = [FrozenPoint.new(x: 1, y: 2), FrozenPoint.new(x: 3, y: 4)].freeze
  mixed_row = MetricRow.new(name: deep_sub, items: [+"m"])
  store.write("mixed_imm_sub", mixed_row)
  mixed_hit1 = store.read("mixed_imm_sub")
  mixed_hit2 = store.read("mixed_imm_sub")
  raise "expected deeply-immutable subtree shared zero-copy" unless mixed_hit1.name.equal?(deep_sub) && mixed_hit2.name.equal?(deep_sub)
  mixed_hit1.items[0] << "!"
  raise "mutable sibling leaked across CopyBox reads" unless mixed_hit2.items == ["m"]

  # 4c. Large graphs (>20,000 nodes) stay on CopyBox without Marshal fallback
  large_items = Array.new(25_000) { |idx| FrozenPoint.new(x: idx, y: idx + 1) }
  store.write("large_data_graph", large_items)
  large_hit = store.read("large_data_graph")
  raise "expected large graph length 25000" unless large_hit.length == 25_000 && large_hit[24_999].x == 24_999

  # 4d. Non-UTC Time with RH_TIME_ZONES preserves zone across CopyBox write/read
  unless ActiveSupport.const_defined?(:RH_TIME_ZONES)
    ActiveSupport.const_set(:RH_TIME_ZONES, ObjectSpace::WeakMap.new)
  end
  tz_time = Time.utc(2026, 6, 1, 15, 0, 0).getlocal(-10_800)
  ActiveSupport::RH_TIME_ZONES[tz_time] = "America/Sao_Paulo".freeze
  store.write("zoned_time", [tz_time])
  tz_hit = store.read("zoned_time")[0]
  raise "expected fresh Time copy" if tz_hit.equal?(tz_time)
  raise "expected RH_TIME_ZONES preserved, got #{ActiveSupport::RH_TIME_ZONES[tz_hit].inspect}" unless ActiveSupport::RH_TIME_ZONES[tz_hit] == "America/Sao_Paulo"

  # 4e. Keys with identical prefixes and suffixes spread across multiple shards
  shard_set = {}
  64.times { |idx| shard_set[store.send(:shard_of, "metric/v6/#{idx}/30d-29926770/#{idx * 75}//1798027527/")] = true }
  raise "expected keys with shared prefix/suffix to spread across shards, got only #{shard_set.size}" unless shard_set.size >= 16

  raise "expected 0 Marshal dumps/loads for SafeString/Data/Struct fast paths, got #{marshal_dumps}/#{marshal_loads}" unless marshal_dumps == 0 && marshal_loads == 0

  # 5. Custom initialize Data, custom []= Struct, and singleton-method objects fall back to Marshal
  cid = CustomInitData.new(a: 5)
  store.write("custom_init_data", cid)
  raise "expected Marshal fallback for custom initialize Data" unless marshal_dumps >= 1
  raise "expected custom Data value" unless store.read("custom_init_data").a == 6

  before_cs = marshal_dumps
  cs = CustomAssignStruct.new
  cs[:label] = "x"
  store.write("custom_struct", cs)
  raise "expected Marshal fallback for custom []= Struct" unless marshal_dumps > before_cs
  raise "expected custom Struct value without double-wrapping" unless store.read("custom_struct").label == "wrapped:x"

  before_sm = marshal_dumps
  sm_str = +"plain"
  sm_str.define_singleton_method(:tag) { :hi }
  begin
    store.write("singleton_str", sm_str)
  rescue TypeError
    # Marshal refuses objects with singleton methods, matching Rails MemoryStore
  end
  raise "expected singleton-method String to bypass fast path" unless marshal_dumps > before_sm

  # 5b. Struct with custom initialize_dup or extended module dup override falls back to Marshal
  CustomDupStruct = Struct.new(:items) do
    def initialize_dup(other)
      super
      items << :hooked
    end
  end
  before_dup_struct = marshal_dumps
  cds_items = []
  cds = CustomDupStruct.new(cds_items)
  store.write("custom_dup_struct", cds)
  raise "expected Marshal fallback for Struct with custom initialize_dup" unless marshal_dumps > before_dup_struct
  raise "initialize_dup hook must not have mutated caller array" unless cds_items.empty?

  module BadDupMod
    def dup
      self
    end
  end
  before_ext_mod = marshal_dumps
  ext_struct = EntryStruct.new("e", [1])
  ext_struct.extend(BadDupMod)
  store.write("extended_struct", ext_struct)
  raise "expected Marshal fallback for extended Struct" unless marshal_dumps > before_ext_mod

  before_ext_ss = marshal_dumps
  ext_ss = SafeString.new("<b>x</b>")
  ext_ss.extend(BadDupMod)
  store.write("extended_ss", [ext_ss])
  raise "expected Marshal fallback for extended SafeString" unless marshal_dumps > before_ext_ss

  # 6. Cyclic Data/Struct graphs safely fall back to Marshal instead of looping
  before_cyc = marshal_dumps
  cyc_arr = []
  cyc_data = MetricRow.new(name: "loop", items: cyc_arr)
  cyc_arr << cyc_data
  store.write("cyclic_data", cyc_data)
  raise "expected cyclic Data to fall back to Marshal" unless marshal_dumps > before_cyc
  cyc_hit = store.read("cyclic_data")
  raise "expected cyclic identity after Marshal" unless cyc_hit.items[0].equal?(cyc_hit)

  # 7. Per-shard byte budget evicts expired entries first, then FIFO oldest entries,
  #    and skips entries larger than total store size
  small = Rails::MemoryStore.new(size: 32 * 1024) # 1024 B/shard
  # Find keys that hash to the same shard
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
  # Writing key 2 should evict expired key 0 first and keep key 1
  raise "expired key should be evicted" if small.exist?(shard_keys[0])
  raise "live key 1 should remain after evicting expired key 0" unless small.read(shard_keys[1]) == "b" * 400
  raise "live key 2 should be stored" unless small.read(shard_keys[2]) == "c" * 400

  # Writing key 3 overflows 1024 B shard budget and FIFO-evicts key 1
  small.write(shard_keys[3], "d" * 500)
  raise "oldest key 1 should be FIFO-evicted on byte budget overflow" if small.exist?(shard_keys[1])
  raise "newest key 3 should be stored" unless small.read(shard_keys[3]) == "d" * 500
  raise "total bytes should stay bounded" unless small._rh_total_bytes <= 2048

  # Oversized entry (> total store size) is rejected without corrupting shard byte tracking,
  # and entries exceeding a single shard's share enforce aggregate total budget across shards,
  # including Hash#default, deep tails past 256 nodes, and large increment counters.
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

  big_default_hash = Hash.new("d" * (40 * 1024))
  small.write("big_default", big_default_hash)
  raise "Hash with oversized default should be rejected" if small.exist?("big_default")

  tail_payload = Array.new(260) { [] }
  tail_payload << ("t" * (40 * 1024))
  small.write("big_tail", tail_payload)
  raise "Array with oversized tail past 256 nodes should be rejected" if small.exist?("big_tail")

  small.increment("ctr", 1, expires_in: 60)
  small.increment("ctr", 10**40_000)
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
