# frozen_string_literal: true
# Synchronized `Rails.cache` for the spinel binary, overriding the
# shared runtime's unsynchronized store (runtime/ruby/rails.rb).
#
# WHY ONLY HERE. `runtime/ruby` is transpiled to nine targets and
# `Mutex` is not a construct it can spell — a lock there needs an arm in
# every emitter. It does not need one on most of them: the
# single-threaded lanes have nothing to guard, and rust and go already
# put a class-level slot behind their own lock per access. The lane with
# real parallelism is this one — `Tep::Server::Threaded` runs a green
# thread per connection on an M:N scheduler with NO GVL — and a green
# thread can be descheduled at a safepoint in the middle of a Hash
# insert. Two of them resizing `@entries` at once is not a stale read,
# it is a corrupt table. So the lock lives beside the threading, which
# is the two-layer runtime's whole shape (csrf_token.rb is the same
# seam: a reopen that wins by load order).
#
# The CRuby overlay deliberately has NO twin. Puma is threaded too, but
# MRI holds the GVL across `Hash#[]=`, so the same store is already
# atomic there. JRuby is not, and its lane is smoke-only.
#
# ONE LOCK, NOT SHARDS, until something measures otherwise. The DB pool
# is sharded because one pool meant one mutex on every REQUEST held
# across a query ([[project_db_pool_sharding]]); this one is held across
# a Hash lookup and an Array push, tens of nanoseconds, and matz's
# uncontended-Mutex fast path (fc866b04) makes the uncontended case
# nearly free. Shard it when a profile says the room page contends on
# it, not before.
#
# A read-then-write PAIR is still not atomic, and that is deliberate:
# holding the lock across the render would serialize every request on
# the page's first fragment. Two threads that miss the same key both
# render and one write wins — the cost is a duplicate render, which is
# what the cache was avoiding anyway, not a wrong answer.
#
# Reopens the three methods that touch the store's state and nothing
# else: `fetch_str` is defined in terms of them, `fetch` never touches
# it, and the no-op `read`/`write`/`exist?` have no state to guard.
module Rails
  class Cache
    # More shards than the box has OS workers (autodetect is one per
    # core; this box is 6 physical / 12 logical), so two workers
    # colliding on one shard is the exception rather than the steady
    # state.
    SHARD_COUNT = 32

    # Per-shard cap, so the total stays what the shared runtime
    # documents (`MAX_ENTRIES`) rather than that times the shard count.
    SHARD_MAX = (MAX_ENTRIES / SHARD_COUNT) > 0 ? (MAX_ENTRIES / SHARD_COUNT) : 1

    # Built with a `while` loop rather than `Array.new(n) { … }` or
    # `(0...n).map`: a block that constructs per-element state is the
    # kind of shape the AOT lane types poorly, and this runs once at
    # load where clarity costs nothing.
    SHARD_LOCKS = []
    SHARD_ENTRIES = []
    SHARD_EXPIRES = []
    i = 0
    while i < SHARD_COUNT
      SHARD_LOCKS.push(Mutex.new)
      SHARD_ENTRIES.push({})
      SHARD_EXPIRES.push({})
      i = i + 1
    end

    # Which shard owns a key. Read from the TAIL, because that is where
    # our keys differ: a fragment key is
    # `views/<scope><view>/<table>/<id>-<updated_at>`, so the leading
    # bytes are identical across every message on a page and the id and
    # timestamp are at the end. Hashing the first bytes would put a
    # whole room's messages in one shard, which is the thing this
    # exists to avoid.
    def shard_of(k)
      n = k.bytesize
      return 0 if n == 0
      ((k.getbyte(n - 1) * 31) + k.getbyte(n / 2)) % SHARD_COUNT
    end

    def read_str(key)
      k = key.to_s
      s = shard_of(k)
      entries = SHARD_ENTRIES[s]
      hit = nil
      SHARD_LOCKS[s].synchronize do
        if entries.key?(k)
          due = SHARD_EXPIRES[s][k]
          if due == 0.0 || due > Time.now.to_f
            hit = entries[k]
          else
            # Evicted under this lock, not by `forget` after it: a conditional write in between stored a live value
            # that a later `forget` deleted. Not `forget` here either: a nested `synchronize` on this Mutex deadlocks.
            entries.delete(k)
            SHARD_EXPIRES[s].delete(k)
          end
        end
      end
      hit
    end

    def write_str(key, value, ttl)
      k = key.to_s
      s = shard_of(k)
      entries = SHARD_ENTRIES[s]
      expires = SHARD_EXPIRES[s]
      ttl_f = ttl.to_f
      SHARD_LOCKS[s].synchronize do
        # Cleared before the insert, not after: clearing after dropped the value just written.
        if entries.size >= SHARD_MAX && !entries.key?(k)
          entries.clear
          expires.clear
        end
        entries[k] = value
        expires[k] = ttl_f > 0.0 ? Time.now.to_f + ttl_f : 0.0
        VALUES.delete(k)
      end
      value
    end

    # Thread-safe atomic compare-and-set for `write(..., unless_exist: true, expires_in:)`.
    def write_if_absent_str(key, value, ttl)
      k = key.to_s
      s = shard_of(k)
      entries = SHARD_ENTRIES[s]
      expires = SHARD_EXPIRES[s]
      ttl_f = ttl.to_f
      stored = false
      SHARD_LOCKS[s].synchronize do
        hit = entries[k]
        due = expires[k]
        now = Time.now.to_f
        if (hit.nil? || due.nil? || (due != 0.0 && due <= now)) && !VALUES.exist?(k)
          # Cleared before the insert, not after: a true answer must mean the entry is held.
          if entries.size >= SHARD_MAX && !entries.key?(k)
            entries.clear
            expires.clear
          end
          entries[k] = value
          expires[k] = ttl_f > 0.0 ? now + ttl_f : 0.0
          stored = true
        end
      end
      stored
    end

    # Any value but a String, which the shards above hold: a Hash, a count, nil. Not made on first use: two threads
    # would each make one.
    VALUES = ActiveSupport::Cache::MemoryStore.new

    def entry_key(key, opts)
      namespace_prefix(opts) + ActiveSupport::Cache.expanded_key(key)
    end

    def namespace_prefix(opts)
      namespace = opts.is_a?(Hash) ? opts[:namespace] : nil
      namespace = namespace.call if namespace.is_a?(Proc)
      namespace.nil? ? "" : "#{namespace}:"
    end

    def read(key, opts = {})
      k = entry_key(key, opts)
      text = read_str(k)
      text.nil? ? VALUES.read(k) : text
    end

    def exist?(key, opts = {})
      k = entry_key(key, opts)
      !read_str(k).nil? || VALUES.exist?(k)
    end

    def write(key, value, opts = {})
      ttl_present = false
      ttl = 0.0
      unless_exist = false
      k = entry_key(key, opts)
      if opts.is_a?(Hash)
        if !opts[:expires_in].nil?
          ttl_present = true
          ttl = opts[:expires_in].to_f
        elsif !opts[:expires_at].nil?
          ttl_present = true
          ttl = opts[:expires_at].to_f - Time.now.to_f
        end
        unless_exist = !!opts[:unless_exist]
      end
      return !exist?(k) if unless_exist && ttl_present && ttl <= 0.0
      return write_value(k, value, ttl, unless_exist) if unless_exist && !value.is_a?(String)
      return write_if_absent_str(k, value, ttl) if unless_exist
      # Not kept with a `version:`, which has no place here: a read of another version would answer it.
      if (ttl_present && ttl <= 0.0) || (opts.is_a?(Hash) && !opts[:version].nil?)
        delete(k)
      elsif value.is_a?(String)
        write_str(k, value, ttl)
      else
        write_value(k, value, ttl, false)
      end
      true
    end

    # A record is not kept: the store copies what it holds, and it has no copy of one. The next read is a miss.
    # Under the shard's lock, as every write is: the two tables hold one entry between them.
    def write_value(k, value, ttl, unless_exist)
      s = shard_of(k)
      keep = storable?(value, [STORABLE_NODES], 0)
      stored = true
      SHARD_LOCKS[s].synchronize do
        if unless_exist && (live_text_locked?(s, k) || VALUES.exist?(k))
          stored = false
        else
          SHARD_ENTRIES[s].delete(k)
          SHARD_EXPIRES[s].delete(k)
          if !keep
            VALUES.delete(k)
          elsif ttl > 0.0
            VALUES.write(k, value, { expires_in: ttl })
          else
            VALUES.write(k, value)
          end
        end
      end
      stored
    end

    def live_text_locked?(s, k)
      due = SHARD_EXPIRES[s][k]
      !due.nil? && (due == 0.0 || due > Time.now.to_f)
    end

    STORABLE_NODES = 10_000

    # `left` counts every visit, a shared Array's each time, as the copy will make it; a recursive value runs out of depth.
    def storable?(value, left, depth)
      left[0] = left[0] - 1
      return false if left[0] < 0 || depth > 100
      return value.all? { |item| storable?(item, left, depth + 1) } if value.is_a?(Array)
      return value.all? { |name, item| storable?(name, left, depth + 1) && storable?(item, left, depth + 1) } if value.is_a?(Hash)
      value.nil? || value == true || value == false || value.is_a?(String) || value.is_a?(Symbol) || value.is_a?(Integer) || value.is_a?(Float)
    end

    def delete(key, opts = {})
      k = entry_key(key, opts)
      live = !read_str(k).nil?
      forget(k)
      VALUES.delete(k) || live
    end

    def delete_multi(names, opts = {})
      count = 0
      names.each { |name| count += 1 if delete(name, opts) }
      count
    end

    # `/^a/` is the start of the name, not of the namespace before it.
    def delete_matched(matcher, opts = {})
      prefix = namespace_prefix(opts)
      SHARD_ENTRIES.each do |entries|
        entries.keys.each { |k| forget(k) if k.start_with?(prefix) && k.delete_prefix(prefix).match?(matcher) }
      end
      VALUES.delete_names(prefix, matcher)
      nil
    end

    # A String's count goes on as an Integer, which is what Rails reads back after.
    def increment(key, amount = 1, expires_in: 0)
      k = ActiveSupport::Cache.expanded_key(key)
      s = shard_of(k)
      count = 0
      SHARD_LOCKS[s].synchronize do
        if live_text_locked?(s, k)
          due = SHARD_EXPIRES[s][k]
          text = SHARD_ENTRIES[s][k].to_s
          left = due == 0.0 ? 0.0 : due - Time.now.to_f
          if left > 0.0
            VALUES.write(k, text.to_i, { expires_in: left })
          elsif due == 0.0
            VALUES.write(k, text.to_i)
          end
        end
        SHARD_ENTRIES[s].delete(k)
        SHARD_EXPIRES[s].delete(k)
        count = VALUES.increment_str(k, amount, expires_in.to_i)
      end
      count
    end

    def decrement(key, amount = 1, expires_in: 0)
      increment(key, -amount, expires_in: expires_in)
    end

    def read_multi(*names)
      out = {}
      names.each { |name| out[name] = read(name) if exist?(name) }
      out
    end

    def write_multi(hash, opts = {})
      hash.each { |name, value| write(name, value, opts) }
      true
    end

    def fetch_multi(*names)
      out = {}
      names.each { |name| out[name] = yield(name) }
      out
    end

    # The sharded twin of the shared `increment_str`: read-modify-write
    # under the shard's lock, so two workers counting the same key do
    # not both see the same old value. The expiry is kept from the
    # first write in the window, as the shared version's note says.
    def increment_str(key, amount, ttl)
      k = key.to_s
      s = shard_of(k)
      entries = SHARD_ENTRIES[s]
      expires = SHARD_EXPIRES[s]
      ttl_f = ttl.to_f
      n = 0
      SHARD_LOCKS[s].synchronize do
        hit = entries[k]
        due = expires[k]
        now = Time.now.to_f
        if hit.nil? || due.nil? || (due != 0.0 && due <= now)
          n = amount
          if entries.size >= SHARD_MAX && !entries.key?(k)
            entries.clear
            expires.clear
          end
          entries[k] = amount.to_s
          expires[k] = ttl_f > 0.0 ? now + ttl_f : 0.0
        else
          n = hit.to_i + amount
          entries[k] = n.to_s
        end
      end
      n
    end

    def forget(k)
      s = shard_of(k)
      SHARD_LOCKS[s].synchronize do
        SHARD_ENTRIES[s].delete(k)
        SHARD_EXPIRES[s].delete(k)
      end
      nil
    end

    # The sharded twin of the shared `clear`: every shard, each under
    # its own lock. Reached by the test harness before each test.
    def clear
      # A MemoryStore's own `clear` comes here by `super`.
      VALUES.clear unless is_a?(ActiveSupport::Cache::MemoryStore)
      s = 0
      while s < SHARD_COUNT
        SHARD_LOCKS[s].synchronize do
          SHARD_ENTRIES[s].clear
          SHARD_EXPIRES[s].clear
        end
        s = s + 1
      end
      nil
    end
  end
end
