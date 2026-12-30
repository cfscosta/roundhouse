//! Rust emission and execution of generic RBS libraries.
use roundhouse::emit::rust;
use roundhouse::runtime_src::parse_library_with_rbs;
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

include!("support/rbs_generic_box.inc");
include!("support/rbs_generic_emit.inc");

fn generated() -> String {
    let classes = generic_classes();
    rust::emit_library_classes(&classes).unwrap()
}

#[test]
fn declarations_keep_type_parameters() {
    let rs = generated();
    assert!(rs.contains("struct Box<T>"), "{rs}");
    assert!(rs.contains("pub value: T,"), "{rs}");
}

fn app_calls() -> String {
    let files = app_files(roundhouse::project::BuildTarget::Rust);
    let mut code = String::new();
    let mut untyped = Vec::new();
    for (path, body) in files {
        if path.ends_with("/article.rs") {
            let (start, end) = ("pub fn probe_", "\n    }");
            for method in body.split(start).skip(1) {
                code += start;
                code += method.split_once(end).unwrap().0;
                code += "\n}\n";
            }
        } else if path.contains("/models/")
            && [
                "Named",
                "Names",
                "Scores",
                "Ratings",
                "IndexBox",
                "Maybe",
                "Twin",
                "Bag",
                "Lookup",
                "Tagged",
                "Coupled",
                "PairedMap",
                "NullableResult",
            ]
            .iter()
            .any(|name| body.contains(&format!(" {name}<T>")))
        {
            let start = "#[derive(Clone, Default)]";
            let class = &body[body.find(start).unwrap()..];
            if class.contains("struct Lookup<T>") || class.contains("struct Tagged<T>") {
                untyped.push(class.trim().to_owned());
            } else {
                code += class;
                code += "\n";
            }
        }
    }
    untyped.sort();
    assert_eq!(untyped.join("\n\n"), include_str!("support/rbs_generic_untyped.inc").trim());
    code
}

// CI runs a nextest archive without a Cargo registry. Compile the two
// serde_json callers with this test, then compare their complete source
// with current emission above. The other classes only need rustc.
mod untyped {
    include!("support/rbs_generic_untyped.inc");
}

#[test]
fn rust_box_runs() {
    let dir = scratch::dir("rust-box");
    let mut rs = generated();
    let nested = parse_library_with_rbs(
        br#"
class NullableRows
  def initialize(items); @items=items; end
end
class Selector
  def choose(flag,xs,ys); NullableRows.new(flag ? xs : ys); end
  def pick(flag,xs,ys); NullableRows.new(case flag when true then xs else ys end); end
  def last(xs); NullableRows.new((saved = xs; saved)); end
end
class OptionalList
  def initialize(items); @items = items; end
  def missing; @items == nil; end
  def present; @items != nil; end
end
class IndexSlot
  def initialize(item); @item = item; end
  def [](key); key; end
  def self.run; IndexSlot.new("seed")["key"]; end
end
"#,
        r#"
class NullableRows[V]
  def initialize: (Array[V?] items) -> void
end
class Selector[T]
  def choose: (bool flag, Array[T] xs, Array[T] ys) -> NullableRows[T]
  def pick: (bool flag, Array[T] xs, Array[T] ys) -> NullableRows[T]
  def last: (Array[T] xs) -> NullableRows[T]
end
class OptionalList[V]
  @items: Array[V]?
  def initialize: (Array[V]? items) -> void
  def missing: () -> bool
  def present: () -> bool
end
class IndexSlot[T]
  def initialize: (T item) -> void
  def []: (T key) -> T
  def self.run: () -> String
end
"#,
        "nested.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&nested).unwrap());
    let classes = parse_library_with_rbs(
        b"class Pair\n def initialize(first, ignored, stop)\n @first = first\n return if stop\n end\n def replace(item)\n @first = item\n end\n def first\n @first\n end\nend",
        "class Pair[A, B]\n def initialize: (A first, B ignored, bool stop) -> void\n def replace: (A item) -> void\n def first: () -> A\nend",
        "pair.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&classes).unwrap());
    let implicit = parse_library_with_rbs(
        b"class LateSlot\n def initialize; end\n def relay(x,y); x=y; return if x.nil?; @x=x; end\n def missing; @x == nil; end\n def choose(d); @x == nil ? d : @x; end\n def present(d); @x != nil ? @x : d; end\nend",
        "class LateSlot[T]\n @x: T?\n def initialize: () -> void\n def relay: (T? x, T? y) -> void\n def missing: () -> bool\n def choose: (T d) -> T\n def present: (T d) -> T\nend",
        "late_slot.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&implicit).unwrap());
    let cache = parse_library_with_rbs(
        b"class Cache\n def initialize(data)\n @data = data\n end\n def fetch_key(key); @data.fetch(key, nil); end\n def fallback(key); @data[key] || 'absent'; end\n def lookup(key)\n @data[key]\n end\nend",
        "class Cache[K]\n def fetch_key: (K key) -> String?\n def initialize: (Hash[K, String] data) -> void\n def fallback: (K key) -> String\n def lookup: (K key) -> String?\nend",
        "cache.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&cache).unwrap());
    let lookup = parse_library_with_rbs(
        b"class MapLookup\n def lookup(data, key); data[key]; end\nend",
        "class MapLookup[K]\n def lookup: (Hash[K, String] data, K key) -> String?\nend",
        "lookup.rb",
    )
    .unwrap();
    rs.push_str(&rust::emit_library_classes(&lookup).unwrap());
    let keys = parse_library_with_rbs(
        b"class Keys\n def initialize(key); @key=key; end\n def lookup(map); map[@key]; end\nend",
        "class Keys[K]\n def initialize: (Array[K] key) -> void\n def lookup: (Hash[Array[K],String] map) -> String?\nend",
        "keys.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&keys).unwrap());
    let factory = parse_library_with_rbs(
        br#"
class Factory
  def initialize(item, enabled = true)
    @item = item
    @enabled = enabled
  end
  def self.make; self.new(42); end
  def enabled; @enabled; end
  def self.answer; 7; end
  def answer; self.class.answer; end
end
"#,
        r#"
class Factory[T]
  def initialize: (T item, ?bool enabled) -> void
  def self.make: () -> Factory[Integer]
  def enabled: () -> bool
  def self.answer: () -> Integer
  def answer: () -> Integer
end
"#,
        "factory.rb",
    )
    .unwrap();
    rs.push_str(&rust::emit_library_classes(&factory).unwrap());
    let helpers = parse_library_with_rbs(
        br#"
class Shadowed
  def initialize(item); @item=item; end
  def width(n,other)
    fallback = n.nil? ? 0 : n
    n = other
    return fallback if n.nil?
    n = n.to_s
    n.length
  end
end
class NestedIndex
  def initialize(key, payload); @inner=Keyed.new(key); @payload=payload; end
  def read(key); @inner.read(key); end
end
class Keyed
  def initialize(key); @data={key => 1}; end
  def read(key); @data[key]; end
end
class Cleaner
  def initialize(item); @seed = 1; @item = pick(@seed, self.normalize(item)); end
  def pick(seed, item); item; end
  def normalize(item); finish?(item); end
  def __rh_constructor_finish_pred; 12; end
  def finish?(item); item; end
  def item; @item; end
  def foo; 1; end
  def foo_; 2; end
  def class_foo; 3; end
  def self.foo; 4; end
  def self.foo_; 5; end
end
class Legacy
  def initialize; end
end
class Outer
  def initialize(item); @item = item; end
end
class Deferred
  def initialize(seed); @seed = seed; end
  def store(item); @item = item; end
end
"#,
        r#"
class Shadowed[T]
  def initialize: (T item) -> void
  def width: (Integer? n, Integer? other) -> Integer
end
class NestedIndex[K,V]
  def initialize: (K key, V payload) -> void
  def read: (K key) -> Integer?
end
class Keyed[K]
  def initialize: (K key) -> void
  def read: (K key) -> Integer?
end
class Cleaner[T]
  def initialize: (T item) -> void
  def pick: (Integer seed, T item) -> T
  def normalize: (T item) -> T
  def finish?: (T item) -> T
  def __rh_constructor_finish_pred: () -> Integer
  def item: () -> T
  def foo: () -> Integer
  def foo_: () -> Integer
  def class_foo: () -> Integer
  def self.foo: () -> Integer
  def self.foo_: () -> Integer
end
class Legacy[out U]
  def initialize: () -> void
end
class Outer[T]
  def initialize: (Legacy[T] item) -> void
end
class Deferred[T]
  def initialize: (T seed) -> void
  def store: (Legacy[T] item) -> void
end
"#,
        "helpers.rb",
    )
    .unwrap();
    rs.push_str(&rust::emit_library_classes(&helpers).unwrap());
    rs.push_str(&app_calls());
    assert_eq!(untyped::Lookup::run(), 42);
    assert_eq!(untyped::Lookup::bare(), 43);
    assert_eq!(untyped::Tagged::run(), 42);
    assert_eq!(untyped::Tagged::bare(), 43);
    rs.push_str(
        r#"
#[derive(Clone)]
struct Article { id: i64 }
mod errors_ext;
fn main() {
    let named = NamedParams::new(true, "x".to_string());
    assert_eq!((named.first(), named.second(), named.count()), (true, "x".to_string(), 1));
    for (flag, expected) in [(true, "y"), (false, "z")] {
        let selector = Selector::<i64>::default();
        let rows = vec![Some(if flag { 1 } else { 2 })];
        assert_eq!(selector.choose(flag, vec![1], vec![2]).items, rows);
        assert_eq!(selector.pick(flag, vec![1], vec![2]).items, rows);
        assert_eq!(selector.last(vec![3]).items, [Some(3)]);
        let mut slots = Slots::new("x".to_owned());
        let selected = if flag { "y" } else { "x" };
        assert_eq!(slots.loop_choice("x".into(), "y".into(), flag), selected);
        assert_eq!(slots.case_choice("x".into(), "y".into(), "z".into(), flag), expected);
        assert_eq!(slots.rescue_choice("x".into(), "y".into(), "z".into(), flag), selected);
        assert_eq!(slots.marker(), 0);
        assert_eq!(slots.branch_values("x".into(), "y".into(), "z".into(), flag), vec![expected]);
        assert_eq!(slots.marker(), 9);
        assert_eq!(slots.temporary("unused".into(), flag), "x");
        assert_eq!(slots.marker(), if flag { 1 } else { 9 });
        let mut probe = Slots::new(0_i64);
        assert_eq!(probe.choose(1, 2, flag), vec![if flag { 2 } else { 1 }]);
        assert_eq!(probe.marker(), if flag { 9 } else { 0 });
        assert_eq!(probe.nested_choice(1, 2, true, flag), vec![if flag { 2 } else { 1 }]);
        assert_eq!(probe.nested_choice(1, 2, false, flag), vec![1]);
    }
    let mut late = LateSlot::<i64>::new();
    assert!(late.missing());
    assert_eq!((late.choose(7), late.present(7)), (7, 7));
    late.relay(None, Some(2));
    assert_eq!((late.choose(7), late.present(7)), (2, 2));
    let mut guarded = GuardedSlot::<i64>::new();
    guarded.relay(Some(1), None);
    assert!(guarded.missing());
    guarded.relay(None, Some(2));
    assert!(!guarded.missing());
    assert_eq!(guarded.x, Some(2));
    guarded.guarded(None, Some(3));
    guarded.guarded(Some(4), None);
    assert_eq!(guarded.x, Some(3));
    // The Rust class stores Option<T>. A Ruby caller reading these
    // collections sees a single nullable element even for T = Integer?.
    let slots = Slots::new(Some(42_i64));
    assert_eq!(slots.items, vec![Some(Some(42))]);
    assert_eq!(slots.labels["x"], Some(Some(42)));
    let stored = StoredSlots::new(slots);
    assert_eq!(stored.items, vec![Some(42)]);
    assert_eq!(stored.labels["x"], Some(42));
    let missing = StoredSlots::new(Slots::new(None::<i64>));
    assert_eq!(missing.items, vec![None]);
    assert_eq!(missing.labels["x"], None);
    assert_eq!(probe_read_list(), vec![Some(42_i64)]);
    assert_eq!(probe_nested_read(), Some(42_i64));
    assert_eq!(probe_nested_optional(), None::<i64>);
    assert_eq!(probe_direct_read(), Some(42_i64));
    assert_eq!(probe_local_read(), None::<i64>);
    let slots = Slots::new("x".to_owned());
    assert_eq!(slots.mutate_argument("", ""), 2);
    assert_eq!(slots.mutate_argument("", "abc"), 4);
    assert_eq!(slots.borrowed_sizes("", "abc", true, 3, None), 45);
    assert_eq!(slots.borrowed_sizes("", "abc", false, 3, Some("ok".into())), 12);
    assert_eq!(slots.copy_sizes("abc", "x", 3), 7);
    assert_eq!(slots.copy_sizes("abc", "x", 0), 0);
    let mut triple = TripleRead::new((1_i64, 2, 3));
    assert_eq!(triple.read(), Some(2));
    assert_eq!(triple.read(), Some(3));
    assert_eq!(TupleUser::nil_pair().value(), None);
    assert!(TupleUser::nil_pair().empty());
    assert_eq!(triple.at(1), Some(2));
    assert_eq!(triple.at(-1), Some(3));
    assert_eq!(triple.at(-4), None);
    assert_eq!(triple.missing(), None);
    assert!(triple.absent());
    let pick = |text| TupleUser::pick_pair(text, (1, "a".into()), (2, "b".into())).item().unwrap().0;
    assert_eq!(pick(None), 2);
    assert_eq!(pick(Some(String::new())), 1);
    assert_eq!(TupleUser::sequence_pair(true).item(), Some((42, "x".to_owned())));
    assert_eq!(TupleUser::sequence_pair(false).item(), Some((7, "y".to_owned())));
    assert_eq!(TupleUser::optional_pair(true).item(), Some((42, "x".to_owned())));
    assert_eq!(TupleUser::optional_pair(false).item(), None);
    assert_eq!(TupleUser::nil_pair().item(), (42, ()));
    let mut guarded_tuple = GuardedTuple::<i64>::new();
    assert_eq!(guarded_tuple.first(), None);
    guarded_tuple.put((42, "x".to_owned()));
    assert_eq!(guarded_tuple.first(), Some(42));
    assert_eq!(TupleUser::single(), 42);
    assert_eq!(TupleUser::wide(), 42);
    assert_eq!(TupleUser::pair().first(), 42);
    assert_eq!(TupleUser::assigned().first(), 42);
    let mut discard = TripleRead::new((1_i64, 2, 3));
    discard.discard();
    assert_eq!(discard.step(), 2);
    assert_eq!(TupleUser::pair().item(), (42, "x".to_owned()));
    assert_eq!(TupleUser::triple().item(), ("a".into(), ("b".into(), 42), "c".into()));
    assert_eq!(slots.items(), vec![Some("x".to_owned())]);
    assert_eq!(slots.labels()["x"].as_deref(), Some("x"));
    assert_eq!(slots.values(), vec!["x"]);
    assert_eq!(slots.via_local(), vec!["x"]);
    let copies = slots.copies("ok".to_owned());
    assert_eq!(copies["a"], copies["b"]);
    assert_eq!(slots.count(), 42);
    for (key, expected) in [("a", Some(42)), ("b", None), ("missing", None)] {
        assert_eq!(Table::fetch(key), expected);
        assert_eq!(Table::absent(key), expected.is_none());
        assert_eq!(Table::reboxed(key), expected);
        let table = Table::new(std::collections::HashMap::from([("a".to_owned(), Some(42)), ("b".to_owned(), None)]));
        assert_eq!(ForwardBox::wrap(table, key).value(), expected);
        assert_eq!(ForwardBox::read_or(key), expected.unwrap_or(0));
    }
    assert_eq!(Table::unwrap(Table::new(Default::default())), Some(42));
    assert_eq!(slots.repeat_choice("x".into(), "y".into(), 2), "y");
    assert_eq!(slots.decrement("x".into(), 2.5), 1.5);
    assert_eq!(slots.step(2.5), 1.5);
    assert_eq!(slots.reset_step(None, false), -1.0);
    assert_eq!(slots.reset_step(Some(5.0), true), 1.0);
    assert_eq!(slots.suffix("x".into(), "abc"), "abcx");
    assert_eq!(slots.copy_suffix("x".into(), "abc", "def"), "defx");
    assert_eq!(Shadowed::new(0).width(Some(4), None), 4);
    assert_eq!(Shadowed::new(0).width(None, Some(123)), 3);
    assert_eq!(slots.change_count(Some(1.5), None), 0);
    assert_eq!(slots.change_count(None, Some(3)), 4);
    assert_eq!(slots.shift_count(None, Some(2), true), None);
    assert_eq!(slots.shift_count(Some(4), None, true), None);
    assert_eq!(slots.shift_count(Some(4), None, false), Some(5));
    assert_eq!(slots.twice(None, Some(3), None), 3);
    assert_eq!(slots.twice(None, Some(3), Some(5)), 6);
    assert_eq!(slots.replace_present(Some(4), None), 0);
    assert_eq!(slots.replace_present(Some(4), Some(3)), 3);
    assert_eq!(slots.delayed_guard(Some(4), None), 0);
    assert_eq!(slots.delayed_guard(None, Some(3)), 4);
    assert_eq!(slots.change_counter(Some(4), None), 0.0);
    assert_eq!(slots.change_counter(None, Some(2.5)), -0.5);
    assert_eq!(slots.replace_count(4, None), 4);
    assert_eq!(slots.replace_count(4, Some(8)), 9);
    assert_eq!(slots.increment_present("x".into(), None), 0);
    assert_eq!(slots.increment_present("x".into(), Some(9)), 10);
    assert_eq!(slots.decrement_present(None), None);
    assert_eq!(slots.decrement_present(Some(2.5)), Some(1.5));
    assert_eq!(slots.guarded_step(None), 0.0);
    assert_eq!(slots.guarded_step(Some(2.5)), 1.5);
    assert_eq!(slots.guarded_countdown(None, true), 0.0);
    assert_eq!(slots.guarded_countdown(Some(2.5), true), 1.5);
    assert_eq!(slots.guarded_countdown(Some(2.5), false), -0.5);
    assert_eq!(slots.guarded_choice("x".into(), "y".into(), None), "x");
    assert_eq!(slots.guarded_choice("x".into(), "y".into(), Some(2.5)), "y");
    assert_eq!(slots.select_length(None, "aa", "b", true), 2);
    assert_eq!(slots.select_length(None, "aa", "b", false), 1);
    assert_eq!(slots.select_length(Some("x".into()), "aa", "b", false), 2);
    assert_eq!(slots.after_reset(None, Some(1), None), None);
    assert_eq!(slots.after_reset(None, None, Some(2)), Some(2));
    assert_eq!(slots.after_reset(Some("x".into()), None, None), Some(0));
    assert_eq!(slots.float_choice("x".into(), "y".into(), 2.0), "y");
    assert_eq!(slots.float_choice("x".into(), "y".into(), 0.0), "x");
    let mut slot = ForwardBox::new(Some(1_i64));
    slot.put_present(Some(2));
    slot.put_present(None);
    assert_eq!(slot.or_else(42), 2);
    assert_eq!(slot.put_branch(Some(3), None), Some(3));
    assert_eq!(slot.put_branch(None, Some(4)), Some(4));
    assert_eq!(slot.or_else(42), 3);
    slot.put(None);
    assert_eq!(slot.or_else(42), 42);
    assert_eq!(ForwardBox::make(42).value(), Some(42));
    assert_eq!(probe_factory(), 42);
    for x in [Some(42_i64), None] {
        assert_eq!(NullableResult::list(x), vec![x, None]);
        assert_eq!(NullableResult::map_values(x)["key"], x);
        assert_eq!(NullableResult::choose(x.is_some()), x);
        assert_eq!(NullableResult::forward(x.is_some()), x);
        assert_eq!(NullableResult::branch(x.is_some(), false), x);
        assert_eq!(NullableResult::pick(x.is_some()), x);
        assert_eq!(NullableResult::select_value(x.is_some()), x);
    }
    assert_eq!(NullableResult::branch(false, true), Some(2));
    assert_eq!(NullableResult::reverse(true), None);
    assert_eq!(NullableResult::reverse(false).as_deref(), Some("ok"));
    let ratings = Ratings::<i64>::new(std::collections::HashMap::from([
        ("ok".to_string(), Some(42)), ("nil".to_string(), None),
    ]));
    assert_eq!(ratings.lookup("ok", 1), 42);
    assert_eq!(ratings.or_nil("ok"), Some(42));
    for key in ["nil", "absent"] {
        assert_eq!(ratings.lookup(key, 1), 1);
        assert_eq!(ratings.optional(key, Some(2)), Some(2));
        assert_eq!(ratings.optional(key, None), None);
    }
    let index = IndexBox::<i64>::new(Default::default());
    assert_eq!(index.lookup("absent", 1), 1);
    assert_eq!(index.optional("absent", Some(2)), Some(2));
    assert_eq!(index.optional("absent", None), None);
    assert_eq!(index.or_nil("absent"), None);
    assert_eq!(Bag::new(42_i64).items(), vec![None]);
    assert_eq!(Bag::new(42_i64).map()["x"], None);
    assert_eq!(Twin::new(42_i64).nested()["outer"]["inner"], 42);
    assert_eq!(Twin::new(42_i64).nullable_field()["key"], Some(42));
    let index = Keys::new(vec![1_i64]);
    assert_eq!(index.lookup(std::collections::HashMap::from([(vec![1], "one".into())])).as_deref(), Some("one"));
    // Only the key inherits the nested class's Eq + Hash bounds.
    let index = NestedIndex::new(7_i64, 1.5_f64);
    assert_eq!(index.read(7), Some(1));
    assert_eq!(index.read(8), None);
    let cleaner = Cleaner::new(1_i64);
    assert_eq!(cleaner.item(), 1);
    assert_eq!(cleaner.normalize(2), 2);
    assert_eq!(cleaner.__rh_constructor_finish_pred(), 12);
    assert_eq!((cleaner.foo(), cleaner.foo_(), cleaner.class_foo()), (1, 2, 3));
    assert_eq!((Cleaner::class_foo_(), Cleaner::class_foo__()), (4, 5));
    let _outer = Outer::<i64>::new(Legacy::new());
    let _deferred = Deferred::new(1_i64);
    assert!(Factory::make().enabled());
    assert_eq!(Factory::new("x".to_string(), false).answer(), 7);
    assert_eq!(MapLookup::<i64>::default().lookup(std::collections::HashMap::from([(1, "one".into())]), 1).as_deref(), Some("one"));
    let empty: Vec<Option<i64>> = probe_empty_items();
    let entries: std::collections::HashMap<String, Option<i64>> = probe_empty_entries();
    assert!(empty.is_empty() && entries.is_empty());
    assert_eq!(probe_nullable(), None::<i64>);
    assert_eq!(probe_nullable_merge()["c"], Some(2_i64));
    assert_eq!(probe_string_echo(), "ok");
    assert_eq!(probe_nil_key()[&()], 1);
    assert_eq!(probe_nested_nil()["x"], vec![()]);
    assert_eq!(probe_paired(), vec![None::<i64>]);
    assert_eq!(probe_paired_map()["x"], None::<i64>);
    assert_eq!(probe_nils(), vec![()]);
    assert_eq!(probe_nil_map().get("x"), Some(&()));
    assert_eq!(probe_wrapped(), 17);
    assert_eq!(probe_add(), 4);
    assert_eq!(probe_self()["answer"], 42);
    assert_eq!(probe_bare()["answer"], 17);
    assert_eq!(probe_other()["b"], 2);
    assert_eq!(probe_singleton(), 8);
    assert_eq!(probe_merge()["b"], 2);
    assert!(probe_predicate());
    assert_eq!(probe_copy(), "test");
    assert_eq!(probe_explicit(), 23);
    assert_eq!(probe_seed(), 17);
    assert_eq!(probe_keyword(), 42);
    let store = Store::new(std::collections::HashMap::from([(1_i64, "one".to_owned())]));
    assert_eq!(store.read(1), "one");
    assert_eq!(store.maybe(2), None);
    assert_eq!(store.explicit(1), "one");
    assert_eq!(store.indirect(1), "one");
    assert_eq!(store.prefixed(1), "one");
    assert!(store.empty().is_empty());
    assert_eq!(store.guard(1, true), "one");
    assert_eq!(store.choose(2, 1, false), "one");
    assert_eq!(store.optional(2), None);
    let nullable = Store::new(std::collections::HashMap::from([(1_i64, None::<String>)]));
    assert_eq!(nullable.explicit(1), None);
    assert_eq!(nullable.explicit(2), None);
    assert_eq!(nullable.read(2), None);
    assert_eq!(nullable.again(2), None);
    let boxed = Labels::new(std::collections::HashMap::from([("key".to_owned(), Box::new(42_i64))]));
    assert_eq!(NestedReader::new(boxed).fetch().value(), 42);
    let labels = Labels::new(std::collections::HashMap::from([("one".to_owned(), 1_i64)]));
    assert_eq!(labels.read("one"), 1);
    assert_eq!(labels.keep("one", 42), 42);
    assert_eq!(labels.nullable(42)["key"], Some(42));
    assert_eq!(labels.plain(42)["key"], 42);
    assert_eq!(labels.maybe("two"), None);
    assert_eq!(probe_named_map()["answer"], 42);
    assert_eq!(probe_records()[0]["answer"], 42);
    assert_eq!(probe_options()["answer"], 42);
    assert_eq!(probe_nested()["outer"]["inner"], 1);
    assert_eq!(probe_missing()["a"], Some(1));
    assert_eq!(probe_missing()["b"], None);
    assert_eq!(probe_strings()["a"].as_deref(), Some("x"));
    assert_eq!(probe_ratings()["a"], Some(1));
    assert_eq!(probe_full(), [Some(1)]);
    assert_eq!(probe_scores(), [Some(1), None]);
    assert_eq!(probe_array(), ["a", "b"]);
    assert_eq!(probe_map()["a"], "x");
    assert_eq!(probe_optional(), Some(42));
    let (): () = probe_nil();
    assert_eq!(probe_answer(), 42);
    assert_eq!(probe_instance(), "ok");
    assert_eq!(probe_class(), 7);
    assert_eq!(Box::default_value(), 42);
    assert_eq!(Box::number().get_value(), 42);
    assert_eq!(Box::text().read(), "ok");
    assert_eq!(Consumer::mapping()["a"], "b");
    let cache = Cache::new(std::collections::HashMap::from([(1_i64, "one".to_owned())]));
    assert_eq!(cache.lookup(1).as_deref(), Some("one"));
    assert_eq!(cache.lookup(2), None);
    assert_eq!(cache.fallback(1), "one");
    assert_eq!(cache.fallback(2), "absent");
    assert_eq!(cache.fetch_key(1).as_deref(), Some("one"));
    assert_eq!(cache.fetch_key(2), None);
    assert_eq!(GenericFlow::make().item(), 42);
    let flow = GenericFlow::new(1);
    assert_eq!(flow.run(1, 2, true), [2, 2]);
    assert_eq!(flow.run(1, 2, false), [1, 1]);
    assert_eq!(NullableKeys::new(42).items()[&Some(42)], "value");
    assert_eq!(IndexSlot::run(), "key");
    assert!(OptionalList::<Article>::new(None).missing());
    assert!(OptionalList::new(Some(vec![Article { id: 1 }])).present());
    assert_eq!(Pair::new(2_i64, true, true).first(), 2);
    let mut pair = Pair::new(1_i64, true, false);
    pair.replace(3_i64);
    assert_eq!(pair.first(), 3);
    let number: i64 = Box::new(42_i64).value();
    assert_eq!(number, 42);
    let text = Box::new(String::from("hello"));
    assert_eq!(text.value(), "hello");
    assert_eq!(text.value(), "hello");
    let article: Article = Box::new(Article { id: 7 }).value();
    assert_eq!(article.id, 7);
    assert_eq!(Consumer::labels(), ["left", "right"]);
    assert_eq!(Consumer::optional_numbers(), [Some(1), None]);
    assert_eq!(UseBox::forward(None), None);
    assert_eq!(UseBox::forward(Some(42)), Some(42));
    assert_eq!(UseBox::wrapped(), Some(42));
    assert_eq!(Consumer::number(), 42);
    assert_eq!(Consumer::text(), "hello");
    let () = Consumer::nil_slot((1, ())).value();
    let () = Consumer::past_end((1, 2)).value();
    assert_eq!(Consumer::optional_slot((1, ())).value(), None);
    assert_eq!(Consumer::optional_miss((1, 2)).value(), None);
    assert!(Consumer::saved_nil((1, 2)));
    assert!(Consumer::boxed_nil((1, 2)));
    assert_eq!(Consumer::article(article).id, 7);
}
"#,
    );
    // A shadowed loop counter would hang the probe.
    assert!(!rs.contains("let mut n = n -"), "{rs}");
    std::fs::write(dir.join("errors_ext.rs"), include_str!("../runtime/rust/errors_ext.rs")).unwrap();
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
fn application_sidecar_supplies_the_generic_library_and_model_call() {
    let (app, dir) = sidecar_app();
    use roundhouse::project::{BuildTarget, target_files};
    let (target, path, declaration, caller, signature) = (
            BuildTarget::Rust,
            "src/models/box.rs",
            "struct Box<T>",
            "src/models/article.rs",
            "fn boxed_number() -> i64",
        );
    let (files, diagnostics) =
        roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let boxed = &files
        .iter()
        .find(|(name, _)| name.ends_with(path))
        .unwrap()
        .1;
    let expected = [
        "self.value()",
        "fn number() -> Box<i64>",
        "fn text() -> Box<String>",
    ];
    for snippet in expected {
        assert!(boxed.contains(snippet), "{path} lacks {snippet}: {boxed}");
    }
    for (file, snippet) in [(path, declaration), (caller, signature)] {
        let (_, code) = files.iter().find(|(name, _)| name.ends_with(file)).unwrap();
        assert!(code.contains(snippet), "{file} lacks {snippet}");
    }
}

#[test]
fn app_generic_ivar_declaration_is_retained_for_lowering() {
    let (app, dir) = generic_ivar_app();
    let (files, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        roundhouse::project::target_files(&app, &dir, roundhouse::project::BuildTarget::Rust)
            .unwrap()
    });
    let bag = &files
        .iter()
        .find(|(name, _)| name.ends_with("bag.rs"))
        .unwrap()
        .1;
    assert!(bag.contains("Vec<T>"), "{bag}\n{diagnostics:?}");
    assert!(!bag.contains("Vec<serde_json::Value>"), "{bag}");
}

#[test]
fn inherited_factory_retains_the_instance_type() {
    let factory = parse_library_with_rbs(
        SOURCE,
        &SIG.replace("-> Box[String]", "-> instance"),
        "box.rb",
    )
    .unwrap();
    assert!(
        rust::emit_library_classes(&factory)
            .unwrap()
            .contains("fn text() -> Box<String>")
    );
}

#[test]
fn generic_factory_cannot_pass_a_class_ivar_to_new() {
    let classes = factory_classes();
    assert!(rust::emit_library_classes(&classes).unwrap_err().contains("Slot.load uses a class instance variable"));
}

#[test]
fn generic_class_storage_never_aliases_an_instance_field() {
    let classes = class_storage_classes();
    assert!(rust::emit_library_classes(&classes).unwrap_err().contains("class instance variable"));
}

#[test]
fn an_ivar_alone_does_not_leak_a_free_parameter_into_an_erased_class() {
    let classes = erased_classes();
    let rust = rust::emit_library_classes(&classes).unwrap();
    assert!(rust.contains("pub value: serde_json::Value"), "{rust}");
}

#[test]
fn a_rigid_parameter_has_no_implicit_default() {
    let classes = rigid_classes();
    let error = rust::emit_library_classes(&classes).unwrap_err();
    assert!(error.contains("@item"), "{error}");
}

#[test]
fn generic_rest_setter_is_not_a_direct_field_initializer() {
    let classes = rest_setter_classes();
    let error = rust::emit_library_classes(&classes).unwrap_err();
    assert!(error.contains("before its instance is available"), "{error}");
}

#[test]
fn raw_generic_references_use_the_emitted_arity() {
    let (app, dir) = raw_references_app();
    use roundhouse::project::{BuildTarget, target_files};
    let (target, path, expected, model, caller, read) = (BuildTarget::Rust, "/peer.rs", "other: Box<serde_json::Value>) -> Box<serde_json::Value>",
            "/article.rs", "fn wrapped() -> Peer<Box<serde_json::Value>>", "fn nested() -> serde_json::Value");
    let files = target_files(&app, &dir, target).unwrap();
    let body = &files.iter().find(|f| f.0.ends_with(path)).unwrap().1;
    assert!(body.contains(expected), "{body}");
    let calls = &files.iter().find(|f| f.0.ends_with(model)).unwrap().1;
    assert!(calls.contains(caller) && calls.contains(read), "{calls}");
    let twice = "fn twice() -> Peer<Peer<Box<serde_json::Value>>>";
    assert!(calls.contains(twice), "{calls}");
    let reused = "fn reused() -> Peer<Peer<serde_json::Value>>";
    assert!(calls.contains(reused) && calls.contains(&reused.replace("reused", "delegated")), "{calls}");
}

#[test]
fn generic_reopenings_emit_one_class_with_the_last_definition_on_each_receiver() {
    use roundhouse::project::{BuildTarget, target_files};

    let (app, dir) = reopened_app();
    let (target, path, constructor, getter, version) = (BuildTarget::Rust, "/box.rs", "fn new(item: T)", "fn value(&self) -> T", "fn version(");
    let (files, diagnostics) =
        roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut emitted = files.iter().filter(|(name, _)| name.ends_with(path));
    let (_, code) = emitted.next().unwrap();
    assert!(emitted.next().is_none(), "multiple outputs for {path}");
    for expected in [constructor, getter, version, "42", "99"] {
        assert!(code.contains(expected), "{path} lacks {expected}: {code}");
    }
    assert!(!code.contains("13"), "overridden method in {path}: {code}");
    assert!(code.contains("fn class_value() -> String") && code.contains(".to_string()"), "{code}");
}

#[test]
fn rust_nil_argument_with_no_other_evidence_keeps_the_fallback_type() {
    let classes = parse_library_with_rbs(
        br#"class Maybe
  def initialize(x); @x=x; end
  def ok; true; end
  def echo(x); x; end
end
class Use
  def self.run; Maybe.new(nil).ok; end
  def initialize(count); @count=count; end
  def boxed; Maybe.new(nil).echo(@count); end
end"#,
        r#"class Maybe[T]
  def initialize: (T? x) -> void
  def ok: () -> bool
  def echo: (T x) -> T
end
class Use
  def self.run: () -> bool
  def initialize: (Integer count) -> void
  def boxed: () -> untyped
end"#,
        "nil.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert!(code.contains("Maybe::<serde_json::Value>::new(None).ok()"), "{code}");
    assert!(
        code.contains("Maybe::<serde_json::Value>::new(None).echo(serde_json::Value::from(self.count))"),
        "{code}"
    );
}

#[test]
fn rust_reports_constructor_helpers_that_require_an_instance() {
    let classes = parse_library_with_rbs(
        b"class Box\n def initialize(x); @x = convert(x); end\n def convert(x); previous; end\n def previous; @x; end\nend",
        "class Box[T]\n def initialize: (T x) -> void\n def convert: (T x) -> T\n def previous: () -> T\nend",
        "stateful.rb",
    ).unwrap();
    let error = rust::emit_library_classes(&classes).unwrap_err();
    assert!(
        error.contains("previous") && error.contains("initialize"),
        "{error}"
    );
}

#[test]
fn rust_empty_generic_literals_have_a_type_when_only_the_size_is_used() {
    let classes = parse_library_with_rbs(
        b"class Box\n def initialize(x); @x=x; end\n def value; @x; end\nend\nclass Consumer\n def self.run; Box.new([]).value.size; end\n def self.run_map; Box.new({}).value.size; end\n def self.nested; Box.new({\"x\" => []}).value.size; end\nend",
        "class Box[T]\n def initialize: (T x) -> void\n def value: () -> T\nend\nclass Consumer\n def self.run: () -> Integer\n def self.run_map: () -> Integer\n def self.nested: () -> Integer\nend",
        "empty.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(
        code.matches("<Vec<serde_json::Value>>::new()").count(),
        2,
        "{code}"
    );
    assert!(code.contains("<std::collections::HashMap<"), "{code}");
}

#[test]
fn rust_library_only_project_provides_view_imports() {
    use roundhouse::project::{BuildTarget, target_files};
    let dir = box_app("library-only");
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let files = target_files(&app, &dir, BuildTarget::Rust).unwrap();
    for file in ["src/models/box.rs", "src/views/mod.rs"] {
        assert!(files.iter().any(|(name, _)| name.ends_with(file)), "{file}");
    }
}

#[test]
fn generic_mixed_arrays_use_the_same_value_boxing_as_other_arrays() {
    let source = std::str::from_utf8(SOURCE)
        .unwrap()
        .replace("[1, nil]", r#"[1, "two"]"#);
    let sig = SIG.replace("Array[Integer?]", "Array[untyped]");
    let classes = parse_library_with_rbs(source.as_bytes(), &sig, "mixed.rb").unwrap();
    let rs = rust::emit_library_classes(&classes).unwrap();
    let line = rs.lines().find(|line| line.contains("two")).unwrap();
    assert!(line.matches("Value::").count() >= 2, "{line}");
}

// Compile the exact emitted code with this crate's serde dependencies.
mod mixed_json {
    include!("support/rbs_generic_collections.inc");
}

#[test]
fn rust_collection_literals_require_serialize_only_for_boxed_parameters() {
    let source = br#"
class Mixed
  def initialize(item, other, keep); @item=item; @other=other; @keep=keep; end
  def with_int; [@item, 1]; end
  def pack(flag, x); [case flag when true then x else 1 end]; end
  def mapping; {"item" => @other, "count" => 1}; end
  def mixed_len(x); [x, 1].length; end
  def plain; [@keep]; end
end
"#;
    let sig = r#"
class Mixed[T,U,V,W]
  def initialize: (T item, U other, V keep) -> void
  def with_int: () -> Array[T | Integer]
  def pack: (bool flag, T x) -> untyped
  def mapping: () -> Hash[String, U | Integer]
  def mixed_len: (W x) -> Integer
  def plain: () -> Array[V]
end
"#;
    let classes = parse_library_with_rbs(source, sig, "mixed.rb").unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(code.trim(), include_str!("support/rbs_generic_collections.inc").trim());

    #[derive(Clone)]
    struct LocalOnly;
    let mixed = mixed_json::Mixed::new(String::from("x"), true, LocalOnly);
    assert_eq!(mixed.with_int(), [serde_json::json!("x"), serde_json::json!(1)]);
    assert_eq!(mixed.pack(true, "y".to_string()), serde_json::json!(["y"]));
    assert_eq!(mixed.pack(false, "y".to_string()), serde_json::json!([1]));
    let values = mixed.mapping();
    assert_eq!(values["item"], true);
    assert_eq!(values["count"], 1);
    assert_eq!(mixed.mixed_len(false), 2);
    let _: Vec<LocalOnly> = mixed.plain();
}

#[test]
fn rust_collection_bounds_follow_branches_and_keyword_values() {
    // Each method boxes a different parameter. The typed keyword must stay unconstrained.
    let source = br#"
class Packet
  def initialize(item:, data:); @item=item; @data=data; end
end
class Sender
  def wrap(flag, x); [flag ? [x, 1] : [2]]; end
  def as_any(y); [y, 1]; end
  def pack(key, z); Packet.new(item: key, data: [z, 1]); end
end
"#;
    let sig = r#"
class Packet[K]
  def initialize: (item: K, data: untyped) -> void
end
class Sender[K,X,Y,Z]
  def wrap: (bool flag, X x) -> Array[Array[X | Integer]]
  def as_any: (Y y) -> untyped
  def pack: (K key, Z z) -> Packet[K]
end
"#;
    let case = std::str::from_utf8(source).unwrap()
        .replace("flag ? [x, 1] : [2]", "case flag when true then [x, 1] else [2] end")
        .replace("as_any(y); [y, 1]", "as_any(flag, y); [case flag when true then [y, 1] else [2] end]");
    let list = sig.replace("data: untyped", "data: Array[untyped]")
        .replace("as_any: (Y y)", "as_any: (bool flag, Y y)");
    for (ruby, rbs) in [(source.as_slice(), sig), (case.as_bytes(), list.as_str())] {
        let classes = parse_library_with_rbs(ruby, rbs, "sender.rb").unwrap();
        let code = rust::emit_library_classes(&classes).unwrap();
        assert!(code.contains("impl<K: Clone, X: Clone + serde::Serialize, Y: Clone + serde::Serialize, Z: Clone + serde::Serialize>"), "{code}");
        assert!(code.contains("vec![serde_json::Value::from(2_i64)]"), "{code}");
        assert!(code.contains("serde_json::Value::Array(vec![serde_json::to_value(&("), "{code}");
    }
}

// Compile the generated JSON-dependent methods with the test crate,
// as for the untyped application callers above.
mod tuple_json {
    include!("support/rbs_generic_tuple.inc");
}

#[test]
fn rust_dynamic_tuple_reads_and_nullable_slot_conversions_run() {
    let classes = parse_library_with_rbs(TUPLE_SOURCE, TUPLE_SIG, "read.rb").unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(code.trim(), include_str!("support/rbs_generic_tuple.inc").trim());
    #[derive(Clone)]
    struct LocalOnly;
    let local = tuple_json::LocalTuple::new((LocalOnly, LocalOnly));
    assert_eq!(local.tag(0, 7.into()), 7);
    // Separate parameters ensure one conversion cannot mask a missing
    // Serialize bound for any of the other expression shapes.
    let values = tuple_json::WidenValues::<i64>::default();
    let pair = values.nullable(vec![7], std::collections::HashMap::from([("a".into(), 8)])).pair;
    assert_eq!(pair.0, vec![Some(7)]);
    assert_eq!(pair.1["a"], Some(8));
    let result = tuple_json::ResultOnly::<i64, i64>::default();
    assert_eq!(result.empty().item.0, None);
    assert_eq!(result.present(7).item.0, Some(7));
    let cond = tuple_json::ConditionalValue::<i64, i64, i64, i64>::default();
    for flag in [true, false] {
        let expected = if flag { 7 } else { 42 };
        assert_eq!(cond.branch(flag, 7).item.0[0], expected);
        assert_eq!(cond.mapping(flag, 7).item.0["a"], expected);
        assert_eq!(cond.sequence(flag, 7).item.0[0], expected);
        assert_eq!(cond.logical(flag, 7).item.0[0], if flag { 7.into() } else { serde_json::Value::Bool(false) });
    }
    let xs = std::collections::HashMap::from([("a".into(), tuple_json::NestedValue::new(8))]);
    assert_eq!(cond.objects(xs).item.0["a"]["value"], 8);
    let caller = tuple_json::TupleReturn::<i64>::default();
    assert_eq!(caller.boxed(tuple_json::NestedValue::new(8)).item.0["value"], 8);
    assert_eq!(caller.inline_list(7).item.0, serde_json::json!([7]));
    assert_eq!(caller.inline_map(7).item.0, serde_json::json!({"a": 7}));
    assert_eq!(caller.nested(7).item.0, serde_json::json!([{"a": 7}, 42]));
    assert_eq!(caller.inner(None).item[0].1, None);
    assert_eq!(caller.inner(Some(7)).item[0].1, Some(7.into()));
    assert!(caller.maybe(None).item.0.is_null());
    assert_eq!(caller.maybe(Some(3)).item.0, 3);
    assert_eq!(caller.mapping(std::collections::HashMap::from([("a".into(), 5)])).item.0["a"], 5);
    assert_eq!(caller.typed(42).item.0, 42);
    assert_eq!(caller.mixed(42).item.0, 42);
    let tuple = tuple_json::TupleRead::new((42_i64, "x".to_string()));
    assert_eq!(tuple.optional(0), Some(42.into()));
    assert_eq!(tuple.optional(2), None);
    assert_eq!(tuple.at(0), 42);
    assert_eq!(tuple.at(-2), 42);
    assert_eq!(tuple.at(-1), "x");
    assert_eq!(tuple.at(1), "x");
    assert!(tuple.at(2).is_null());
    assert!(tuple.at(-3).is_null());
    assert!(tuple.missing().is_null());
    let source = tuple_json::TupleSource::new((vec![7_i64], "a".into()));
    assert_eq!(source.list(vec![9]).a.0[0], 9);
    assert_eq!(source.direct().a.0[0], 7);
    assert_eq!(source.direct().b.0[0], "x");
    assert_eq!(source.select(true).item[0].0[0], 7);
    assert_eq!(source.select(false).item[0].0[0], "x");
    let caller = tuple_json::BoundCaller::<i64, i64, i64>::default();
    assert_eq!(caller.wrap(7).item.0, 7);
    assert_eq!(caller.forward(tuple_json::Sink::default(), 8), 8);
    assert_eq!(caller.recover(serde_json::json!(["x", 9])).item[0].1, Some(9));
    assert_eq!(tuple_json::TupleMaker::assigned(tuple_json::Sink::default()), (42, "x".into()));
    let arrays = tuple_json::TupleMaker::mixed((vec![42], "a".into()));
    assert_eq!(arrays.item[0].0[0], 42);
    assert_eq!(arrays.item[1].0[0], "x");
    let choice = tuple_json::TupleMaker::variant(serde_json::json!(["x", 5]));
    assert_eq!(choice.item[1], ("x".into(), Some(5)));
    let store = tuple_json::TupleMaker::pick((42, 7));
    assert_eq!(store.item[0], (42.into(), Some(7)));
    assert_eq!(store.item[1], (true.into(), None));
}

#[test]
fn rust_nested_tuple_bounds_only_cover_the_converted_parameter() {
    for (param, arg) in [
        ("[[T,V],String]", "choice"),
        ("[[[T,V],String], Integer]", "[choice, 5]"),
        ("Hash[String, [[T,V],String]]", r#"{"k" => choice}"#),
    ] {
        let value = arg.replace("choice", "(flag ? pair : other)");
        let source = format!(
            "class Holder\n def initialize(item); @item=item; end\nend\nclass Caller\n def pick(flag,pair,other); Holder.new({value}); end\nend"
        );
        let sig = format!(
            "class Holder[T,V]\n def initialize: ({param} item) -> void\nend\nclass Caller[U,V]\n def pick: (bool flag, [[U,V],String] pair, [[Integer,V],String] other) -> Holder[untyped,V]\nend"
        );
        let classes = parse_library_with_rbs(source.as_bytes(), &sig, "nested.rb").unwrap();
        let code = rust::emit_library_classes(&classes).unwrap();
        assert!(code.contains("impl<U: Clone + serde::Serialize, V: Clone> Caller<U, V>"), "{code}");
    }
}

#[test]
fn assigned_tuple_ivar_retains_the_unchanged_generic_slot() {
    let source = br#"
class Rows
  def initialize(item); @item=item; end
end
class Source
  def initialize(pair); @pair=pair; end
  def select(flag, keep); Rows.new([flag ? @pair : [[keep, "x"], "a"]]); end
end
"#;
    let sig = r#"
class Rows[A, B]
  def initialize: (Array[[[A, B], String]] item) -> void
end
class Source[U, V]
  def initialize: ([[U, V], String] pair) -> void
  def select: (bool flag, U keep) -> Rows[U, untyped]
end
"#;
    let classes = parse_library_with_rbs(source, sig, "keep.rb").unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert!(code.contains("impl<U: Clone, V: Clone + serde::Serialize> Source<U, V>"), "{code}");
    assert!(code.contains("Rows::<U, serde_json::Value>::new"), "{code}");
}

#[test]
fn rust_boxes_only_the_conflicting_tuple_slot() {
    for (param, arg) in [
        ("Array[[T, String]]", r#"[pair, [42, "a"]]"#),
        ("Hash[String, [T, String]]", r#"{"p"=>pair, "x"=>[42,"a"]}"#),
    ] {
        let ruby = format!(
            "class Holder\n def initialize(item); @item=item; end\nend\nclass Caller\n def self.pick(pair); Holder.new({arg}); end\nend"
        );
        let rbs = format!(
            "class Holder[T]\n def initialize: ({param} item) -> void\nend\nclass Caller\n def self.pick: ([String, String] pair) -> Holder[untyped]\nend"
        );
        let classes = parse_library_with_rbs(ruby.as_bytes(), &rbs, "mixed.rb").unwrap();
        let rs = rust::emit_library_classes(&classes).unwrap();
        assert!(rs.contains("(serde_json::Value::from(__rh_tuple.0), __rh_tuple.1)"), "{rs}");
        assert!(rs.contains("serde_json::Value::from(42_i64)"), "{rs}");
    }
}

#[test]
fn rust_rejects_nil_checks_after_writing_an_unconstrained_parameter() {
    for (writer, sig) in [
        ("def put(x); @x=x; end", "def put: (T x) -> void"),
        ("def put(x,h,k); x=h[k]; return if x.nil?; @x=x; end",
         "def put: (T? x, Hash[String,T] h, String k) -> void"),
        ("def put(x,items); items.each { |x| @x=x }; end", "def put: (Integer? x, Array[T] items) -> void"),
    ] {
        let classes = parse_library_with_rbs(
            format!("class Slot\n def initialize; @x=nil; end\n {writer}\n def choose(d); @x.nil? ? d : @x; end\nend").as_bytes(),
            &format!("class Slot[T]\n @x: T?\n def initialize: () -> void\n {sig}\n def choose: (T d) -> T\nend"),
            "slot.rb",
        ).unwrap();
        let error = rust::emit_library_classes(&classes).unwrap_err();
        assert!(error.contains("@x.nil?") && error.contains("T?"), "{writer}: {error}");
    }
}

#[test]
fn rust_detects_nullable_reassignment_at_the_write() {
    for body in [
        "x=y; @x=x",
        "x=x.nil? ? y : x; @x=x",
        "[1].each { x=y }; return if x.nil?; @x=x",
        "(x=y; return if x.nil?; self).put(x)",
    ] {
        let classes = parse_library_with_rbs(
            format!("class Slot\n def initialize; @x=nil; end\n def put(v); @x=v; end\n def relay(x,y); {body}; end\n def missing; @x.nil?; end\nend").as_bytes(),
            "class Slot[T]\n @x: T?\n def initialize: () -> void\n def put: (T? v) -> void\n def relay: (T? x, T y) -> void\n def missing: () -> bool\nend",
            "slot.rb",
        ).unwrap();
        let error = rust::emit_library_classes(&classes).unwrap_err();
        assert!(error.contains("reassign nullable parameter x"), "{body}: {error}");
    }
}

#[test]
fn rust_rejects_wrapping_a_bare_parameter_before_a_nullable_writer_guard() {
    for (source, signature) in [
        ("def relay(x); put(x); end\nend", "def relay: (T x) -> void\nend"),
        ("end\nclass Caller\n def initialize(s); @s=s; end\n def relay(x); @s.put(x); end\nend",
         "end\nclass Caller[T]\n def initialize: (Slot[T] s) -> void\n def relay: (T x) -> void\nend"),
    ] {
        let classes = parse_library_with_rbs(
            format!("class Slot\n def initialize; @x=nil; end\n def put(v); return if v.nil?; @x=v; end\n def choose(d); @x.nil? ? d : @x; end\n {source}").as_bytes(),
            &format!("class Slot[T]\n @x: T?\n def initialize: () -> void\n def put: (T? v) -> void\n def choose: (T d) -> T\n {signature}"),
            "slot.rb",
        ).unwrap();
        let error = rust::emit_library_classes(&classes).unwrap_err();
        assert!(error.contains("Slot#put") && error.contains("T?"), "{error}");
    }
}

#[test]
fn rust_checks_nullable_generic_constructor_and_keyword_arguments() {
    for (call, method) in [("Slot.new(x).missing", "new"), ("s.test(v: x)", "test")] {
        let classes = parse_library_with_rbs(
            format!("class Slot\n def initialize(v); @v=v; end\n def missing; @v.nil?; end\n def test(v:); v.nil?; end\nend\nclass Caller\n def relay(x,s); {call}; end\nend").as_bytes(),
            "class Slot[T]\n def initialize: (T? v) -> void\n def missing: () -> bool\n def test: (v: T?) -> bool\nend\nclass Caller[T]\n def relay: (T x, Slot[T] s) -> bool\nend",
            "slot.rb",
        ).unwrap();
        let error = rust::emit_library_classes(&classes).unwrap_err();
        assert!(error.contains(&format!("Slot#{method}")) && error.contains("T?"), "{error}");
    }
}

#[test]
fn rust_does_not_apply_arguments_to_an_erased_class() {
    let classes = parse_library_with_rbs(
        b"class Wrapper\n def initialize(item); @item = item; end\nend\nclass Use\n def self.make; Wrapper.new(42); end\nend",
        "class Wrapper[out T]\n def initialize: (T item) -> void\nend\nclass Use\n def self.make: () -> Wrapper[Integer]\nend",
        "wrapper.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert!(code.contains("fn make() -> Wrapper {"), "{code}");
    // An external declaration has no generic Rust implementation here.
    let caller_only = rust::emit_library_classes(&classes[1..]).unwrap();
    assert!(
        caller_only.contains("fn make() -> Wrapper {"),
        "{caller_only}"
    );
}

#[test]
fn generic_keys_borrow_even_when_missing_values_are_json_null() {
    let cache = parse_library_with_rbs(
        b"class Cache\n def initialize(data); @data = data; end\n def lookup(key); @data[key]; end\nend",
        "class Cache[K]\n def initialize: (Hash[K, untyped] data) -> void\n def lookup: (K key) -> untyped\nend",
        "cache.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&cache).unwrap();
    assert!(
        code.contains(".get(&key).cloned().unwrap_or(serde_json::Value::Null)"),
        "{code}"
    );
}

#[test]
fn generic_defaults_require_only_the_elements_they_construct() {
    for (field, allowed) in [
        ("[T, String]", false),
        ("[String, [T, Integer]]", false),
        ("Box[T]", false),
        ("[String, Box[T]]", false),
        ("Box[Array[T]]", true),
        ("Box[T]?", true),
        ("[Array[T], T?]", true),
        ("Hash[String, T]", true),
    ] {
        let classes = parse_library_with_rbs(
            b"class Box\n def initialize(item); @item=item; end\nend\nclass Slot\n def initialize; end\n def store(item); @item = item; end\nend",
            &format!("class Box[T]\n def initialize: (T item) -> void\nend\nclass Slot[T]\n def initialize: () -> void\n def store: ({field} item) -> void\nend"),
            "slot.rb",
        ).unwrap();
        let result = rust::emit_library_classes(&classes);
        if allowed {
            assert!(result.is_ok(), "{field}: {result:?}");
        } else {
            assert!(result.unwrap_err().contains("@item"), "{field}");
        }
    }
}

#[test]
fn generic_library_rust_module_collisions_are_reported() {
    let dir = box_app("generic-collision");
    for (path, text) in [("lib/box.rb", std::str::from_utf8(SOURCE).unwrap()), ("sig/box.rbs", SIG)] {
        let class = text.split_once("class Consumer").unwrap().0;
        std::fs::write(dir.join(path), format!("{}\nmodule Admin\n{}\nend", class.replace("Box", "AdminNote"), class.replace("Box", "Note"))).unwrap();
    }
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    use roundhouse::project::{BuildTarget, target_files};
    let error = target_files(&app, &dir, BuildTarget::Rust).unwrap_err();
    assert!(error.contains("admin_note.rs") && error.contains("Admin::Note"), "{error}");
}

include!("support/rbs_generic_call_review.inc");

#[test]
fn rust_optional_generic_result_observes_nil_and_preserves_owned_labels() {
    let classes = parse_library_with_rbs(
        br#"class Maybe
  def initialize(item); @item = item; end
  def optional(x); x; end
  def self.label; "box"; end
end
class Check
  def self.empty; Maybe.new(nil).optional(nil).nil?; end
  def self.present; Maybe.new(1).optional(1).nil?; end
end"#,
        "class Maybe[T]\n @item: T\n def initialize: (T item) -> void\n def optional: (T x) -> T?\n def self.label: () -> String\nend\nclass Check\n def self.empty: () -> bool\n def self.present: () -> bool\nend",
        "maybe.rb",
    ).unwrap();
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(r#"
fn main() {
    assert_eq!(Maybe::label(), "box");
    assert!(Check::empty());
    assert!(!Check::present());
}
"#);
    let dir = scratch::dir("rust-generic-nil");
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
fn rust_inner_test_class_shadows_an_app_class_with_type_parameters() {
    use roundhouse::project::{BuildTarget, target_files};
    let dir = box_app("inner-box");
    std::fs::create_dir_all(dir.join("test/models")).unwrap();
    std::fs::write(dir.join("test/models/article_test.rb"), r#"
class ArticleTest < ActiveSupport::TestCase
  class Box
    def initialize(item); @item = item; end
    def value; @item; end
    def self.build; Box.new(1); end
  end
  def test_local_box
    assert_equal 1, Box.build.value
  end
end
"#).unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let files = target_files(&app, &dir, BuildTarget::Rust).unwrap();
    assert!(files.iter().any(|(path, code)| path.ends_with("/models/box.rs") && code.contains("struct Box<T>")));
    let (_, test) = files.iter().find(|(path, _)| path.ends_with("/tests/article.rs")).unwrap();
    assert!(test.contains("struct Box {") && test.contains("fn build() -> Box {"), "{test}");
}

mod packed_json {
    include!("support/rbs_generic_packed.inc");
}

#[test]
fn rust_boxing_keeps_json_null_and_stringifies_only_the_key() {
    let classes = parse_library_with_rbs(
        br#"class Packed
  def initialize(key, items, other); @key = key; @items = items; @other = other; end
  def pack(key, value); [{key => value}, 1]; end
end
class Builder
  def self.build; Packed.new(7, [1, nil], "x"); end
end"#,
        r#"class Packed[K, V]
  @key: K
  @items: Array[V]
  @other: V
  def initialize: (K key, Array[V] items, V other) -> void
  def pack: (K key, V value) -> Array[Hash[K, V] | Integer]
end
class Builder
  def self.build: () -> Packed[Integer, untyped]
end"#,
        "packed.rb",
    ).unwrap();
    let rs = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(rs.trim(), include_str!("support/rbs_generic_packed.inc").trim());
    let packed = packed_json::Builder::build();
    assert_eq!(packed.items, [serde_json::json!(1), serde_json::Value::Null]);
    assert_eq!(packed.pack(7, serde_json::json!("ok"))[0], serde_json::json!({"7": "ok"}));
}
