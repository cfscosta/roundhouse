fn kotlin_generic_truth_and_writes() -> String {
    let classes = parse_library_with_rbs(
        br#"
class Box
  def initialize(item); @item = item; end
  def both(x, y); x && y; end
  def inverse(x); !x; end
  def predicate(x, active); (x && active) ? 1 : 0; end
  def choose(value); value ? 1 : 0; end
  def pick(value, fallback); value || fallback; end
  def maybe(value); value; end
  def put(value); @item = value; end
end
class Defaults
  def initialize(item, others = []); @item = item; @others = others; end
  def read; @others; end
  def pick(first: {}, last:); last; end
end
class Sink
  def initialize(box); consume(box); end
  def consume(box); box.put(42); end
end
class Base
  def consume(box); box.put(42); end
end
class Child < Base
  def self.consume(box); box; end
  def forward_number(box); consume(box); end
end
class Caller
  def self.route(box); Consumer.forward(box); end
  def self.inherited(child, box); child.consume(box); end
end
class Writer
  def initialize(x); @x = x; end
  def write(box, x); box.put(x); end
end
class Consumer
  def self.forward(box); run(box); end
  def self.via(writer, box); writer.write(box, 42); end
  def self.nullable(box); box.maybe(42); end
  def self.make(box); Sink.new(box); end
  def self.store(box); box.put({"a" => 42}); end
  def self.kw(box); box.put(a: 42); end
  def self.run(box); box.put(42); end
  def self.pass(box); box; end
end
"#,
        r#"
class Box[T]
  @item: T
  def initialize: (T item) -> void
  def both: (T x, T y) -> T
  def inverse: (T x) -> bool
  def predicate: (T x, bool active) -> Integer
  def choose: (T value) -> Integer
  def pick: (T value, T fallback) -> T
  def maybe: (T? value) -> T?
  def put: (T value) -> void
end
class Defaults[T]
  @item: T
  @others: Array[T]
  def initialize: (T item, ?Array[T] others) -> void
  def read: () -> Array[T]
  def pick: (?first: Hash[String, T], last: T) -> T
end
class Sink
  def initialize: (Box box) -> void
  def consume: (Box box) -> void
end
class Base
  def consume: (Box box) -> void
end
class Child < Base
  def self.consume: (Box box) -> Box
  def forward_number: (Box box) -> void
end
class Caller
  def self.route: (Box box) -> void
  def self.inherited: (Child child, Box box) -> void
end
class Writer[U]
  @x: U
  def initialize: (U x) -> void
  def write: (Box box, U x) -> void
end
class Consumer
  def self.via: (Writer[Integer] writer, Box box) -> void
  def self.forward: (Box box) -> void
  def self.nullable: (Box box) -> untyped
  def self.make: (Box box) -> Sink
  def self.store: (Box box) -> void
  def self.kw: (Box box) -> void
  def self.run: (Box box) -> void
  def self.pass: (Box box) -> Box
end
"#,
        "box.rb",
    ).unwrap();
    let (kt, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_classes(&classes).unwrap()
    });
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    kt
}

#[test]
fn kotlin_raw_write_constrains_only_the_consumed_parameter() {
    let kt = kotlin_generic_truth_and_writes();
    assert!(kt.contains("fun route(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun via(writer: Writer<Long>, box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun forward(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun run(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun pass(box: Box<*>): Box<*>"), "{kt}");
}

#[test]
fn kotlin_raw_write_follows_constructor_and_inherited_calls() {
    let kt = kotlin_generic_truth_and_writes();
    assert!(kt.contains("class Sink(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun make(box: Box<in Long>): Sink"), "{kt}");
    assert!(kt.contains("fun forwardNumber(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun inherited(child: Child, box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun consume(box: Box<*>): Box<*>"), "{kt}");
}

fn kotlin_standalone_writer() -> String {
    // No earlier emit on this thread can have populated the class registry.
    std::thread::spawn(|| {
        let classes = parse_library_with_rbs(
            br#"
class Standalone
  def initialize(item); @item = item; end
  def put(value); @item = value; end
  def forward(other); consume(other); end
  def consume(other); other.put(42); end
end
"#,
            r#"
class Standalone[T]
  @item: T
  def initialize: (T item) -> void
  def put: (T value) -> void
  def forward: (Standalone other) -> void
  def consume: (Standalone other) -> void
end
"#,
            "standalone.rb",
        ).unwrap();
        kotlin::emit_library_class_result(&classes[0]).unwrap()
    }).join().unwrap()
}

#[test]
fn kotlin_raw_write_registers_own_arity_before_standalone_forwarding() {
    let kt = kotlin_standalone_writer();
    assert!(kt.contains("fun forward(other: Standalone<in Long>)"), "{kt}");
}

fn kotlin_collection_writers() -> String {
    let classes = parse_library_with_rbs(
        br#"
class Store
  def initialize(item, rows, index); @item = item; @rows = rows; @index = index; end
  def put(value); @item = value; end
  def put_rows(values); @rows = values; end
  def put_index(values); @index = values; end
  def rows; @rows; end
  def index; @index; end
  def accept(h); yield h["a"]; end
  def replace(values); @rows = values; @item; end
  def put_optional(values); @optional = values; end
end
class Grid
  def initialize(rows, groups); @rows = rows; @groups = groups; end
  def put(rows, groups); @rows = rows; @groups = groups; end
end
class Runner
  def each(x); yield x; end
  def run(flag); each(if flag; tmp = 42; tmp; else; 0; end) { |n| n }; end
end
class Writes
  def nested(grid, row); grid.put([row], {"k" => row}); end
  def fresh(grid); grid.put([[42]], {"k" => [42]}); end
  def read(box); box.replace([42]); end
  def rows(box); box.rows; end
  def index(box); data = box.index; data; end
  def with_block(box); box.accept({"a" => "ok"}) { |v| v }; end
  def shadow_param(box, other); box=box; box.put(41); box=other; box.put(42); end
  def route(box, other, flag); target=box; target=other if flag; target.put(42); end
  def nullable(box); box.put(nil); box.put(42); end
  def via_alias(box); first = box; target = first; target.put(42); end
  def fallback(box); target = nil; target ||= box; target.put(42); end
  def sequence(box); (target = box; target).put(42); end
  def concrete(box, other); target = box; target.put(42); target = other; target.put("s"); end
  def clear(box); box.put_rows([]); end
  def put_and_clear(box); box.put(42); box.put_rows([]); end
  def empty(box); box.put(42); box.put([]); end
  def branch_rows(box, other, rows, flag)
    target = box
    if flag
      target = other
      target.put("ok")
    else
      target.put("a")
      target.put_rows(rows)
    end
  end
  def choose_switch(box, alt, other, flag)
    target = flag ? box : alt
    target.put(42)
    target = other
    target.put("ok")
  end
  def switch_rows(box, other, rows)
    target = box
    target.put("ok")
    target.put_rows(rows)
    target = other
    target.put(42)
  end
  def rebound(box, other); target = box; target = other; target.put(42); end
  def shadow(box, others); target = box; others.each { |target| target.put("ok") }; target.put(42); end
  def literals(box); box.put_rows([42]); box.put_index({"n" => 42}); end
  def variables(box, rows, index); box.put_rows(rows); box.put_index(index); end
  def optional(box, rows); box.put_optional(rows); end
  def reset(box); box.put_rows([]); box.put_rows([42]); end
  def mixed(box); box.put(42); box.put_rows(["ok"]); end
  def mixed_rows(box, rows); box.put("ok"); box.put_rows(rows); end
  def conditional(box, flag); box.put_index(flag ? {"n" => 42} : {}); end
  def branch(box, other, k)
    target = box
    case k
    when 1 then target = other
    when 2 then target.put(42)
    end
  end
  def switch(box, other); target = box; target.put(42); target = other; target.put("ok"); end
  def choose(box, other, flag); target = flag ? box : other; target.put(42); end
  def loop_write(box, other, n)
    target = box
    i = 0
    while i < n
      target.put(42)
      target = other
      i = i + 1
    end
  end
  def block_write(box, other, rows); target = box; rows.each { |x| target = other }; target.put(42); end
end
"#,
        r#"
class Store[T]
  @item: T
  @rows: Array[T]
  @index: Hash[String, T]
  @optional: Array[T?]
  def initialize: (T item, Array[T] rows, Hash[String, T] index) -> void
  def put: (T value) -> void
  def put_rows: (Array[T] values) -> void
  def put_index: (Hash[String, T] values) -> void
  def rows: () -> Array[T]
  def index: () -> Hash[String,T]
  def accept: (Hash[String,T] h) { (T?) -> String? } -> String?
  def replace: (Array[T] values) -> T
  def put_optional: (Array[T?] values) -> void
end
class Grid[T]
  @rows: Array[Array[T]]
  @groups: Hash[String, Array[T]]
  def initialize: (Array[Array[T]] rows, Hash[String, Array[T]] groups) -> void
  def put: (Array[Array[T]] rows, Hash[String, Array[T]] groups) -> void
end
class Runner
  def each: (Integer x) { (Integer) -> Integer } -> Integer
  def run: (bool flag) -> Integer
end
class Writes
  def nested: (Grid grid, Array[Integer] row) -> void
  def fresh: (Grid grid) -> void
  def read: (Store box) -> untyped
  def rows: (Store box) -> Array[untyped]
  def index: (Store box) -> Hash[String,untyped]
  def with_block: (Store[String] box) -> String?
  def shadow_param: (Store box, Store[Integer] other) -> void
  def route: (Store box, Store[Integer] other, bool flag) -> void
  def nullable: (Store box) -> void
  def via_alias: (Store box) -> void
  def fallback: (Store box) -> void
  def sequence: (Store box) -> void
  def concrete: (Store box, Store[String] other) -> void
  def clear: (Store box) -> void
  def put_and_clear: (Store box) -> void
  def empty: (Store box) -> void
  def branch_rows: (Store box, Store[String] other, Array[Integer] rows, bool flag) -> void
  def choose_switch: (Store box, Store alt, Store other, bool flag) -> void
  def switch_rows: (Store box, Store other, Array[Integer] rows) -> void
  def rebound: (Store box, Store other) -> void
  def shadow: (Store box, Array[Store[String]] others) -> void
  def literals: (Store box) -> void
  def variables: (Store box, Array[Integer] rows, Hash[String, Integer] index) -> void
  def optional: (Store box, Array[Integer] rows) -> void
  def reset: (Store box) -> void
  def mixed: (Store box) -> void
  def mixed_rows: (Store box, Array[Integer] rows) -> void
  def conditional: (Store box, bool flag) -> void
  def branch: (Store box, Store other, Integer k) -> void
  def switch: (Store box, Store other) -> void
  def choose: (Store box, Store other, bool flag) -> void
  def loop_write: (Store box, Store other, Integer n) -> void
  def block_write: (Store box, Store other, Array[Integer] rows) -> void
end
"#,
        "writes.rb",
    ).unwrap();
    let (kt, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_classes(&classes).unwrap()
    });
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    kt
}

#[test]
fn kotlin_raw_write_tracks_aliases_and_invariant_collection_inputs() {
    let kt = kotlin_collection_writers();
    assert!(kt.contains("fun viaAlias(box: Store<in Long>)"), "{kt}");
    assert!(kt.contains("fun rebound(box: Store<*>, other: Store<in Long>)"), "{kt}");
    assert!(kt.contains("fun shadow(box: Store<in Long>, others: MutableList<Store<String>>)"), "{kt}");
    assert!(kt.contains("fun literals(box: Store<in Long>)"), "{kt}");
    assert!(kt.contains("fun variables(box: Store<Long>,"), "{kt}");
    assert!(kt.contains("fun reset(box: Store<in Long>)"), "{kt}");
    assert!(kt.contains("fun mixed(box: Store<Any?>)"), "{kt}");
    assert!(kt.contains("fun mixedRows(box: Store<Any?>, rows: MutableList<Long>)"), "{kt}");
    assert!(kt.contains("fun conditional(box: Store<in Long>,"), "{kt}");
    assert!(kt.contains("fun optional(box: Store<Long>,"), "{kt}");
}

#[test]
fn kotlin_raw_write_joins_alternative_receivers_and_loop_iterations() {
    let kt = kotlin_collection_writers();
    assert!(kt.contains("fun branch(box: Store<in Long>, other: Store<*>,"), "{kt}");
    assert!(kt.contains("fun switch(box: Store<in Long>, other: Store<in String>)"), "{kt}");
    for method in ["choose", "loopWrite", "blockWrite"] {
        assert!(kt.contains(&format!("fun {method}(box: Store<in Long>, other: Store<in Long>,")), "{kt}");
    }
}

#[test]
#[ignore = "requires kotlinc and java"]
fn kotlin_generic_truth_and_writes_run() {
    let dir = scratch::dir("kotlin-generic-truth");
    let mut kt = String::from("import roundhouse.rhTruthy\n");
    kt.push_str(&kotlin_generic_truth_and_writes());
    kt.push_str(&kotlin_standalone_writer());
    kt.push_str(&kotlin_collection_writers());
    kt.push_str(&kotlin::emit_library_classes(&generic_initializers()).unwrap());
    kt.push_str(r#"
fun main() {
    for (flag in listOf(true,false)) {
        val expected = if (flag) 1L else 42L
        check(ByIf(1L,42L,flag).value() == expected)
        check(ByCase(1L,42L,flag).value() == expected)
        check(ByBranch(1L,42L,flag).value() == expected)
        for (second in listOf(false, true)) {
            val selected = if (flag) 1L else if (second) 2L else 3L
            check(ByElsif(1L,2L,3L,flag,second).value() == selected)
        }
        check(ByExpr(1L,42L,flag).value() == expected)
        check(BySetter(1L,42L,flag).value() == 1L)
    }
    val receiver = Standalone(0L)
    Standalone("x").forward(receiver)
    check(receiver.item == 42L)
    check(Runner().run(true) == 42L && Runner().run(false) == 0L)
    val writes = Writes()
    val reader = Store(1L, mutableListOf(1L), mutableMapOf("a" to 1L))
    check(writes.rows(reader) === reader.rows())
    check(writes.index(reader) === reader.index())
    writes.rows(reader)[0] = 42L
    writes.index(reader)["a"] = 42L
    check(reader.rows()[0] == 42L && reader.index()["a"] == 42L)
    check(writes.withBlock(Store("", mutableListOf(), mutableMapOf())) == "ok")
    val store = Store(0L, mutableListOf<Long>(), mutableMapOf<String, Long>())
    val text = Store("x", mutableListOf<String>(), mutableMapOf<String, String>())
    writes.viaAlias(store)
    check(store.item == 42L)
    store.put(0L)
    writes.rebound(text, store)
    check(text.item == "x" && store.item == 42L)
    store.put(0L)
    writes.shadow(store, mutableListOf(text))
    check(text.item == "ok" && store.item == 42L)
    check(writes.read(Store<Any?>("old", mutableListOf(), mutableMapOf())) == "old")
    check(writes.read(Store<Long?>(null, mutableListOf(), mutableMapOf())) == null)
    writes.literals(store)
    check(store.rows == listOf(42L) && store.index["n"] == 42L)
    val rows = mutableListOf(7L)
    val index = mutableMapOf("n" to 7L)
    val grid = Grid<Long>(mutableListOf(), mutableMapOf())
    writes.nested(grid, rows)
    check(grid.rows[0] === rows && grid.groups["k"] === rows)
    val wideGrid = Grid<Any?>(mutableListOf(), mutableMapOf())
    writes.fresh(wideGrid)
    check(wideGrid.rows[0] == listOf(42L) && wideGrid.groups["k"] == listOf(42L))
    writes.variables(store, rows, index)
    check(store.rows === rows && store.index === index)
    writes.optional(store, rows)
    check(store.optional === rows)
    writes.clear(store)
    check(store.rows.isEmpty())
    store.put(0L)
    writes.fallback(store)
    check(store.item == 42L)
    store.put(0L)
    writes.sequence(store)
    check(store.item == 42L)
    writes.concrete(store, text)
    check(text.item == "s" && store.item == 42L)
    writes.reset(store)
    check(store.rows == listOf(42L))
    val mixed = Store<Any?>(null, mutableListOf(), mutableMapOf())
    writes.putAndClear(store)
    check(store.item == 42L && store.rows.isEmpty())
    writes.empty(mixed)
    check((mixed.item as List<*>).isEmpty())
    writes.branchRows(mixed, text, rows, false)
    check(mixed.rows === rows && mixed.item == "a")
    writes.branchRows(mixed, text, rows, true)
    check(text.item == "ok")
    store.put(0L)
    mixed.put(0L)
    mixed.putRows(mutableListOf())
    writes.switchRows(mixed, store, rows)
    check(mixed.item == "ok")
    check(mixed.rows === rows && store.item == 42L)
    writes.mixed(mixed)
    check(mixed.item == 42L && mixed.rows.single() == "ok")
    writes.mixedRows(mixed, rows)
    check(mixed.item == "ok" && mixed.rows === rows && mixed.rows.single() == 7L)
    writes.conditional(store, true)
    check(store.index["n"] == 42L)
    writes.conditional(store, false)
    check(store.index.isEmpty())
    store.put(0L)
    writes.branch(store, text, 2L)
    check(store.item == 42L)
    store.put(0L)
    text.put("x")
    writes.switch(store, text)
    check(store.item == 42L && text.item == "ok")
    val other = Store(0L, mutableListOf<Long>(), mutableMapOf<String, Long>())
    for (flag in listOf(true, false)) {
        store.put(0L)
        other.put(0L)
        text.put("x")
        writes.chooseSwitch(store, other, text, flag)
        check(text.item == "ok")
        check(store.item == (if (flag) 42L else 0L))
        check(other.item == (if (flag) 0L else 42L))
        store.put(0L)
        other.put(0L)
        writes.route(store, other, flag)
        check(store.item == (if (flag) 0L else 42L))
        check(other.item == (if (flag) 42L else 0L))
    }
    writes.shadowParam(store, other)
    check(store.item == 41L && other.item == 42L)
    val nullable = Store<Long?>(null, mutableListOf(), mutableMapOf())
    writes.nullable(nullable)
    check(nullable.item == 42L)
    writes.literals(nullable)
    check(nullable.rows.single() == 42L && nullable.index["n"] == 42L)
    writes.literals(mixed)
    check(mixed.rows.single() == 42L && mixed.index["n"] == 42L)
    other.put(0L)
    writes.choose(store, other, false)
    check(other.item == 42L)
    store.put(0L)
    other.put(0L)
    writes.loopWrite(store, other, 2L)
    check(store.item == 42L && other.item == 42L)
    other.put(0L)
    writes.blockWrite(store, other, rows)
    check(other.item == 42L)
    val box = Box<Any?>(null)
    for (value in listOf(null, false)) {
        check(box.inverse(value))
        check(box.both(value, 7L) == value)
        check(box.predicate(value, true) == 0L)
        check(box.choose(value) == 0L)
        check(box.pick(value, "fallback") == "fallback")
    }
    for (value in listOf(true, 0L, "")) {
        check(!box.inverse(value))
        check(box.both(value, 7L) == 7L)
        check(box.predicate(value, true) == 1L)
        check(box.choose(value) == 1L)
        check(box.pick(value, "fallback") == value)
    }
    check(Box(false).pick(false, true))
    check(Defaults(1L).read().isEmpty())
    check(Defaults(1L).pick(last = 7L) == 7L)
    val map = Box(mutableMapOf("a" to 0L))
    Consumer.store(map)
    check(map.item["a"] == 42L)
    map.item.clear()
    Consumer.kw(map)
    check(map.item["a"] == 42L)
    val sink = Box(1L)
    Consumer.make(sink)
    check(sink.item == 42L)
    val child = Child()
    val direct = Box(0L)
    child.forwardNumber(direct)
    check(direct.item == 42L)
    val indirect = Box<Any?>(null)
    Caller.inherited(child, indirect)
    check(indirect.item == 42L)
    check(Child.consume(Box("ok")).item == "ok")
    val numbers = Box(1L)
    check(Consumer.nullable(numbers) == 42L)
    Caller.route(numbers)
    val forwarded = Box(0L)
    Consumer.via(Writer(1L), forwarded)
    check(forwarded.item == 42L)
    check(numbers.item == 42L)
    Consumer.run(box)
    check(box.item == 42L)
    check(Consumer.pass(Box("ok")).item == "ok")
}
"#);
    std::fs::write(dir.join("Main.kt"), kt).unwrap();
    std::fs::write(dir.join("rh_core.kt"), include_str!("../../runtime/kotlin/rh_core.kt")).unwrap();
    run(Command::new("kotlinc").current_dir(&dir).args([
        "Main.kt", "rh_core.kt", "-include-runtime", "-d", "probe.jar",
    ]));
    run(Command::new("java").current_dir(&dir).args(["-jar", "probe.jar"]));
}
