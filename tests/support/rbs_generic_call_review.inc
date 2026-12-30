#[test]
fn rust_generic_calls_bind_defaults_and_evaluate_keywords_in_source_order() {
    let source = br#"
class Box
  def initialize(item, others = []); @item = item; @others = others; end
  def put(first:, second:); @item = first; end
  def value; @item; end
  def read; @others; end
  def take(first:, second:); first; end
end
class Holder
  def initialize(b); @b = b; end
  def update; @b = Box.new(1); @b.put(second: @b.value, first: 2); @b.value; end
end
class Counter
  def initialize(x); @x = x; end
  def next; @x = @x + 1; @x; end
  def self.update
    b = Box.new(1)
    b.put(second: b.value, first: 2)
    b.value
  end
  def self.defaults; Box.new(1).read; end
  def run(box); box.take(second: self.next, first: self.next); end
  def chained; Box.new(self.next).take(second: self.next, first: self.next); end
end
"#;
    let sig = r#"
class Box[T]
  @item: T
  @others: Array[T]
  def initialize: (T item, ?Array[T] others) -> void
  def put: (first: T, second: T) -> void
  def value: () -> T
  def read: () -> Array[T]
  def take: (first: T, second: T) -> T
end
class Holder
  @b: Box[Integer]
  def initialize: (Box[Integer] b) -> void
  def update: () -> Integer
end
class Counter
  @x: Integer
  def initialize: (Integer x) -> void
  def next: () -> Integer
  def self.update: () -> Integer
  def self.defaults: () -> Array[Integer]
  def run: (Box[Integer] box) -> Integer
  def chained: () -> Integer
end
"#;
    let classes = parse_library_with_rbs(source, sig, "calls.rb").unwrap();
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(
        r#"
fn main() {
    assert_eq!(Counter::update(), 2);
    assert_eq!(Holder::new(Box::new(0, vec![])).update(), 2);
    assert!(Counter::defaults().is_empty());
    let mut counter = Counter::new(0);
    assert_eq!(counter.run(Box::new(1, vec![])), 2);
    assert_eq!(counter.x, 2);
    assert_eq!(counter.chained(), 5);
    assert_eq!(counter.x, 5);
}
"#,
    );
    let dir = scratch::dir("rust-generic-calls");
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
fn rust_keyword_calls_pass_blocks_after_evaluating_arguments() {
    // All eight combinations share a compiler and an executable. The
    // counter captures evaluation order, yield count and yielded value.
    let mut rs = String::new();
    let mut checks = String::new();
    for declared in [false, true] {
        let block = if declared { " { (T) -> void }" } else { "" };
        let name = if declared { "declared" } else { "inferred" };
        let mut source = String::from(r#"
class Box
  def initialize(item); @item = item; end
  def visit(first:, second:); yield first; end
end
class Counter
  def initialize(x); @x = x; @calls = 0; @seen = 0; end
  def step; @x = @x + 1; @x; end
"#);
        let mut sig = format!(r#"
class Box[T]
  @item: T
  def initialize: (T item) -> void
  def visit: (first: T, second: T){block} -> void
end
class Counter
  @x: Integer
  @calls: Integer
  @seen: Integer
  def initialize: (Integer x) -> void
  def step: () -> Integer
"#);
        for (method, receiver, args, expected) in [
            ("ordered", "box", "first: self.step, second: self.step", (2, 1, 1)),
            ("reversed", "box", "second: self.step, first: self.step", (2, 1, 2)),
            ("computed", "Box.new(self.step)", "first: self.step, second: self.step", (3, 1, 2)),
            ("both", "Box.new(self.step)", "second: self.step, first: self.step", (3, 1, 3)),
        ] {
            source += &format!("  def {method}(box)\n    {receiver}.visit({args}) {{ |x| @calls += 1; @seen = x }}\n  end\n");
            sig += &format!("  def {method}: (Box[Integer] box) -> void\n");
            checks += &format!(r#"
    let mut c = {name}::Counter::new(0);
    c.{method}({name}::Box::new(0));
    assert_eq!((c.x, c.calls, c.seen), {expected:?});
"#);
        }
        source += "  def capture(box)\n    __rh_arg0 = 99\n    box.visit(second: 2, first: 1) { |x| @seen = __rh_arg0 }\n    @seen\n  end\n";
        sig += "  def capture: (Box[Integer] box) -> Integer\n";
        checks += &format!("    assert_eq!({name}::Counter::new(0).capture({name}::Box::new(0)), 99);\n");
        source += "end\n";
        sig += "end\n";
        let classes = parse_library_with_rbs(source.as_bytes(), &sig, "blocks.rb").unwrap();
        let code = rust::emit_library_classes(&classes).unwrap();
        rs += &format!("mod {name} {{\n{code}\n}}\n");
    }
    rs += &format!("fn main() {{\n{checks}\n}}");
    let dir = scratch::dir("rust-generic-keyword-blocks");
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

// Compile the actual emitted library against the test binary's serde dependencies.
mod generic_readers {
    include!("rbs_generic_readers.inc");
}

#[test]
fn rust_generic_returns_box_only_at_an_untyped_boundary() {
    let source = br#"class Reading
 def initialize(x); @x=x; end
 def typed; @x; end
 def raw; @x; end
 def explicit; return @x; end
 def via; self.typed; end
 def argument(x); x; end
 def choose(flag,x); if flag; @x; else; x; end; end
end
class MixedReading
 def initialize(item,x); @item=item; @x=x; end
 def raw; @x; end
end
"#;
    let sig = r#"class Reading[T]
 @x: T
 def initialize: (T x) -> void
 def typed: () -> T
 def raw: () -> untyped
 def explicit: () -> untyped
 def via: () -> untyped
 def argument: (T x) -> untyped
 def choose: (bool flag, T x) -> untyped
end
class MixedReading[T]
 @item: T
 @x: (T | String)
 def initialize: (T item, (T | String) x) -> void
 def raw: () -> untyped
end
"#;
    let classes = parse_library_with_rbs(source, sig, "readers.rb").unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(code.trim(), include_str!("rbs_generic_readers.inc").trim());
    let reading = generic_readers::Reading::new(42_i64);
    assert_eq!(reading.typed(), 42);
    assert_eq!(reading.raw(), serde_json::json!(42));
    assert_eq!(reading.explicit(), reading.raw());
    assert_eq!(reading.via(), reading.raw());
    assert_eq!(reading.argument(7), serde_json::json!(7));
    assert_eq!(reading.choose(true, 7), reading.raw());
    assert_eq!(reading.choose(false, 7), reading.argument(7));
    let words = generic_readers::Reading::new(vec!["x".to_owned()]);
    assert_eq!(words.raw(), serde_json::json!(["x"]));
    let empty = generic_readers::Reading::new(None::<i64>);
    assert!(empty.raw().is_null());
    let mixed = generic_readers::MixedReading::new(1, serde_json::json!("word"));
    assert_eq!(mixed.raw(), serde_json::json!("word"));
    assert_eq!(mixed.raw(), mixed.x);
}

#[test]
fn rust_generic_aliases_preserve_writer_semantics_and_index_dispatch() {
    // All three natural aliases are occupied by real Ruby methods. A
    // collision must change both the definition and every generated call.
    let classes = parse_library_with_rbs(
        br#"
class Box
  def initialize(x); @x = self[x]; end
  def [](x); x; end
  def self.[](x); x + 1; end
  def []=(i, x); @x = x; end
  def self.[]=(i, x); x = 10 / x; end
  def value=(x); @x = x; end
  def self.value=(x); x = 10 / x; end
  def self.run(x); self.value = x; self[1] = x; self[x]; end
  def self.assign(x); self.value = x; end
  def class_get_index(x); x + 10; end
  def class_set_value(x); x + 20; end
  def __rh_constructor_get_index(x); x + 30; end
end
class Index
  def initialize(x); @x = x; end
  def self.[](x); x + 1; end
  def self.run(x); self[x]; end
  def self.value=(x); x; end
  def self.assign; self.value = 42; end
  def self.discard(x); self.value = x; end
  def self.clear; self.value = nil; end
  def self.maybe(flag); self.value = 42 if flag; 1; end
end
class Caller
  def self.read(x); Index[x]; end
  def self.run(x); Box.value = x; Box[1] = x; Box[x]; end
  def self.assign(x); y = (Box[1] = x); y; end
end
"#,
        r#"
class Box[T]
  @x: T
  def initialize: (T x) -> void
  def []: (T x) -> T
  def self.[]: (Integer x) -> Integer
  def []=: (Integer i, T x) -> T
  def self.[]=: (Integer i, Integer x) -> Integer
  def value=: (T x) -> T
  def self.value=: (Integer x) -> Integer
  def self.run: (Integer x) -> Integer
  def self.assign: (Integer x) -> Integer
  def class_get_index: (Integer x) -> Integer
  def class_set_value: (Integer x) -> Integer
  def __rh_constructor_get_index: (Integer x) -> Integer
end
class Index[T]
  @x: T
  def initialize: (T x) -> void
  def self.[]: (Integer x) -> Integer
  def self.value=: (Integer? x) -> void
  def self.assign: () -> Integer
  def self.discard: (Integer? x) -> void
  def self.clear: () -> Integer?
  def self.maybe: (bool flag) -> Integer
  def self.run: (Integer x) -> Integer
end
class Caller
  def self.read: (Integer x) -> Integer
  def self.run: (Integer x) -> Integer
  def self.assign: (Integer x) -> Integer
end
"#,
        "aliases.rb",
    ).unwrap();
    let mut code = rust::emit_library_classes(&classes).unwrap();
    code.push_str(r#"
fn main() {
    let mut b = Box::new(1_i64);
    assert_eq!(b.x, 1);
    assert_eq!(b.get_index(2), 2);
    b.set_value(3);
    assert_eq!(b.x, 3);
    b.set_index(0, 4);
    assert_eq!(b.x, 4);
    assert_eq!(Box::run(41), 42);
    assert_eq!(Caller::run(43), 44);
    assert_eq!(Index::run(4), 5);
    assert_eq!(Index::assign(), 42);
    Index::discard(None);
    assert_eq!(Index::clear(), None);
    assert_eq!(Index::maybe(true), 1);
    assert_eq!(Caller::read(5), 6);
    assert_eq!(Box::assign(11), 11);
    assert_eq!(Caller::assign(13), 13);
    // The returned RHS alone cannot prove that either writer ran.
    assert!(std::panic::catch_unwind(|| Box::assign(0)).is_err());
    assert!(std::panic::catch_unwind(|| Caller::assign(0)).is_err());
    assert_eq!(b.class_get_index(1), 11);
    assert_eq!(b.class_set_value(1), 21);
    assert_eq!(b.__rh_constructor_get_index(1), 31);
}
"#);
    let dir = scratch::dir("rust-generic-aliases");
    std::fs::write(dir.join("main.rs"), code).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
fn rust_generic_constructor_writes_preserve_the_selected_value() {
    let mut code = rust::emit_library_classes(&generic_initializers()).unwrap();
    let classes = parse_library_with_rbs(
        b"class Slot\n def initialize(x); @a=(self[0]=x); @b=(self.value=x);end\n def []=(i,x);x;end\n def value=(x);x;end\nend",
        "class Slot[T]\n @a: T\n @b: T\n def initialize: (T x) -> void\n def []=: (Integer i,T x) -> T\n def value=: (T x) -> T\nend",
        "slot.rb",
    ).unwrap();
    code.push_str(&rust::emit_library_classes(&classes).unwrap());
    code.push_str(r#"
fn main() {
    for flag in [true, false] {
        let expected = if flag { 1 } else { 42 };
        assert_eq!(ByIf::new(1,42,flag).value(), expected);
        assert_eq!(ByCase::new(1,42,flag).value(), expected);
        for second in [false, true] {
            let selected = if flag { 1 } else if second { 2 } else { 3 };
            assert_eq!(ByElsif::new(1,2,3,flag,second).value(), selected);
        }
        assert_eq!(ByBranch::new(1,42,flag).value(), expected);
        assert_eq!(ByExpr::new(1,42,flag).value(), expected);
        assert_eq!(BySetter::new(1,42,flag).value(), 1);
    }
    let slot = Slot::new(String::from("ok"));
    assert_eq!(slot.a, "ok");
    assert_eq!(slot.b, "ok");
}
"#);
    let dir = scratch::dir("generic-init");
    std::fs::write(dir.join("main.rs"), code).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
fn rust_untyped_class_writers_require_serialization_only_for_the_forwarded_parameter() {
    let classes = parse_library_with_rbs(
        b"class Audit\n def initialize(x,y);@x=x;@y=y;end\n def self.value=(x);x;end\n def self.track(x);x;end\n def publish(x);Audit.value=x;end\n def record(x);Audit.track(x);x;end\nend",
        "class Audit[T,U]\n @x: T\n @y: U\n def initialize: (T x,U y) -> void\n def self.value=: (untyped x) -> untyped\n def self.track: (untyped x) -> untyped\n def publish: (T x) -> T\n def record: (T x) -> T\nend",
        "audit.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert!(code.contains("impl<T: Clone + serde::Serialize, U: Clone>"), "{code}");
    assert!(code.contains("Audit::set_value(serde_json::to_value("), "{code}");
    assert!(code.contains("Audit::track(serde_json::to_value("), "{code}");

    let classes = parse_library_with_rbs(
        b"class Sink\n def initialize(n);@n=n;end\n def track(x);@n; x;end\nend\nclass Box\n def initialize(x);@x=x;end\n def record(sink,x);sink.track(x);x;end\nend",
        "class Sink\n @n: Integer\n def initialize: (Integer n) -> void\n def track: (untyped x) -> untyped\nend\nclass Box[T]\n @x: T\n def initialize: (T x) -> void\n def record: (Sink sink,T x) -> T\nend",
        "sink.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert!(code.contains("impl<T: Clone + serde::Serialize>"), "{code}");
    assert!(code.contains("sink.track(serde_json::to_value("), "{code}");

    // The writer's result is the original Option<T>, never Option<Option<T>>.
    let classes = parse_library_with_rbs(
        br#"
class Sender
  def initialize(x); @x = x; end
  def self.value=(x); x; end
  def self.[]=(i, x); x; end
  def forward; Sender.value = @x; end
  def indexed(x); Sender[0] = x; end
end
"#,
        r#"
class Sender[T]
  @x: T?
  def initialize: (T? x) -> void
  def self.value=: (untyped x) -> untyped
  def self.[]=: (Integer i, untyped x) -> untyped
  def forward: () -> T?
  def indexed: (T? x) -> T?
end
"#,
        "sender.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert!(code.contains("Sender::set_value(") && !code.contains(".map(Some)"), "{code}");
    assert!(code.contains("Sender::set_index(") && !code.contains("Some(match"), "{code}");
}

mod generic_store {
    include!("rbs_generic_store.inc");
}

#[test]
fn rust_generic_union_hash_tests_follow_the_lookup_representation() {
    let classes = parse_library_with_rbs(
        br#"
class Store
  def initialize(data); @data = data; end
  def missing(key); @data[key].nil?; end
  def present(key); @data[key] != nil; end
  def absent(key); @data.fetch(key, nil).nil?; end
  def equal(key); @data.fetch(key, nil) == nil; end
  def different(key); @data.fetch(key, nil) != nil; end
end
"#,
        r#"
class Store[K,V]
  @data: Hash[K,V | Integer | nil]
  def initialize: (Hash[K,V | Integer | nil] data) -> void
  def missing: (K key) -> bool
  def present: (K key) -> bool
  def absent: (K key) -> bool
  def equal: (K key) -> bool
  def different: (K key) -> bool
end
"#, "store.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(code.trim(), include_str!("rbs_generic_store.inc").trim());
    let store = generic_store::Store::<i64, String>::new(std::collections::HashMap::from([
        (1, serde_json::Value::Null),
        (2, serde_json::json!(42)),
    ]));
    for (key, nil) in [(1, true), (2, false), (3, true)] {
        assert_eq!(store.missing(key), nil);
        assert_eq!(store.present(key), !nil);
        assert_eq!(store.absent(key), nil);
        assert_eq!(store.equal(key), nil);
        assert_eq!(store.different(key), !nil);
    }
}

#[test]
fn rust_requires_explicit_nullability_for_generic_hash_nil_tests() {
    // The second column is the expected result for a present value when flag is false.
    let cases = [
        ("@data[key].nil?", false),
        ("item = @data[key]; item.nil?", false),
        ("item = @data[key]; other = item; other.nil?", false),
        ("(item = @data[key]; item).nil?", false),
        ("@data[key] == nil", false),
        ("item = nil; while flag; item = @data[key]; flag = false; next unless flag; item = nil; end; item.nil?", true),
        ("item = nil; while flag; item = @data[key]; break if flag; item = nil; end; item.nil?", true),
        ("@data.fetch(key, nil) == nil", false),
        ("item = nil; case flag; when true; item = @data[key]; else; item = nil; end; item.nil?", true),
        ("(item = @data[key]; item).nil?; item.nil?", false),
        ("item = @data[key]; item == nil", false),
        ("item = @data[key]; case flag; when true; item = @data[key]; else; item = nil; end; item.nil?", true),
        ("item = @data[key]; case flag; when false; item = nil; end; item.nil?", true),
        ("item = @data[key]; while !flag; item = nil; flag = true; end; item.nil?", true),
    ];
    let mut program = String::new();
    for (index, (body, _)) in cases.iter().enumerate() {
        let ruby = format!("class Cache\n def initialize(data);@data=data;end\n def missing(key,flag);{body};end\nend");
        let emit = |value: &str| {
            let sig = format!("class Cache[K,V]\n @data: Hash[K,{value}]\n def initialize: (Hash[K,{value}] data) -> void\n def missing: (K key, bool flag) -> bool\nend");
            let classes = parse_library_with_rbs(ruby.as_bytes(), &sig, "cache.rb").unwrap();
            rust::emit_library_classes(&classes)
        };
        assert!(emit("V").unwrap_err().contains("V?"), "{body}");
        let code = emit("V?").unwrap();
        assert!(code.contains(".flatten()") && code.contains(".is_none()"), "{code}");
        program.push_str(&format!("mod case{index} {{ {code} }}\n"));
    }
    let loop_cache = |value: &str| {
        let sig = format!("class Retry[K,V]\n @data: Hash[K,{value}]\n def initialize: (Hash[K,{value}] data) -> void\n def read: (K key) -> bool\nend");
        let classes = parse_library_with_rbs(
            br#"
class Retry
  def initialize(data); @data = data; end
  def read(key)
    item = nil
    once = true
    while item.nil?
      return false unless once
      once = false
      item = @data[key]
    end
    true
  end
end
"#,
            &sig, "retry.rb",
        ).unwrap();
        rust::emit_library_classes(&classes)
    };
    assert!(loop_cache("V").unwrap_err().contains("V?"));
    program.push_str(&loop_cache("V?").unwrap());
    let classes = parse_library_with_rbs(
        br#"
class Reader
  def initialize(x); @x = x; end
  def read; @x; end
  def empty; (a = 1; self.read) == nil; end
  def present; self.read != nil; end
end
class MaybeInput
  def initialize(x); @x = x; end
  def repeated(x); (item = x; item).nil?; item.nil?; end
  def inverted(x); if !(item = x; item).nil?; item.nil?; else; true; end; end
  def saved(x); empty = (item = x; item).nil?; item.nil?; end
  def assigned(x); (item = x).nil?; item.nil?; end
  def empty(x); x == nil; end
  def present(x); x != nil; end
end
"#,
        r#"
class Reader[T]
  @x: T?
  def initialize: (T? x) -> void
  def read: () -> T?
  def empty: () -> bool
  def present: () -> bool
end
class MaybeInput[T]
  @x: T
  def initialize: (T x) -> void
  def repeated: (T? x) -> bool
  def inverted: (T? x) -> bool
  def saved: (T? x) -> bool
  def assigned: (T? x) -> bool
  def empty: (T? x) -> bool
  def present: (T? x) -> bool
end
"#,
        "input.rb",
    ).unwrap();
    program.push_str(&rust::emit_library_classes(&classes).unwrap());
    program.push_str(r#"
fn main() {
    #[derive(Clone)]
    struct Payload;
    let retry = Retry::new(std::collections::HashMap::from([(1, Some(Payload))]));
    assert!(retry.read(1) && !retry.read(2));
    let none = Reader::<Payload>::new(None);
    let some = Reader::new(Some(Payload));
    assert!(none.empty() && !none.present() && !some.empty() && some.present());
    let input = MaybeInput::new(Payload);
    assert!(input.repeated(None) && !input.repeated(Some(Payload)));
    assert!(input.inverted(None) && !input.inverted(Some(Payload)));
    assert!(input.assigned(None) && !input.assigned(Some(Payload)));
    assert!(input.saved(None) && !input.saved(Some(Payload)));
    assert!(input.empty(None) && !input.empty(Some(Payload)));
    assert!(input.present(Some(Payload)) && !input.present(None));
"#);
    for (index, (_, missing)) in cases.iter().enumerate() {
        program.push_str(&format!(r#"
    let cache = case{index}::Cache::new(std::collections::HashMap::from([(1, None), (2, Some(42))]));
    assert!(cache.missing(1, true));
    assert!(!cache.missing(2, true));
    assert!(cache.missing(3, true));
    assert_eq!(cache.missing(2, false), {missing});
"#));
    }
    program.push('}');
    let dir = scratch::dir("generic-hash-nil");
    std::fs::write(dir.join("main.rs"), program).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
fn rust_generic_index_assignment_mutates_the_receiver_and_fetch_flattens_nil() {
    let classes = parse_library_with_rbs(
        br#"
class Box
  def initialize(x); @x = x; end
  def []=(i, x); @x = x; end
  def read; @x; end
  def self.run; b = Box.new(1); b[0] = 42; b.read; end
end
class Groups
  def initialize(data); @data = data; end
  def missing(k); @data.fetch(k, nil) == nil; end
end
class Cache
  def initialize(data); @data = data; end
  def read(k); @data.fetch(k, nil); end
end
"#,
        r#"
class Box[T]
  @x: T
  def initialize: (T x) -> void
  def []=: (Integer i, T x) -> T
  def read: () -> T
  def self.run: () -> Integer
end
class Groups[K,V]
  @data: Hash[K,Array[V]]
  def initialize: (Hash[K,Array[V]] data) -> void
  def missing: (K k) -> bool
end
class Cache[K,V]
  @data: Hash[K,V?]
  def initialize: (Hash[K,V?] data) -> void
  def read: (K k) -> V?
end
"#, "box.rb",
    ).unwrap();
    let mut program = rust::emit_library_classes(&classes).unwrap();
    program.push_str(r#"
fn main() {
    assert_eq!(Box::run(), 42);
    let groups = Groups::new(std::collections::HashMap::from([(1, vec![42])]));
    assert!(!groups.missing(1) && groups.missing(2));
    let cache = Cache::new(std::collections::HashMap::from([(1, Some(42)), (2, None)]));
    assert_eq!(cache.read(1), Some(42));
    assert_eq!(cache.read(2), None);
    assert_eq!(cache.read(3), None);
}
"#);
    let dir = scratch::dir("generic-index-and-fetch");
    std::fs::write(dir.join("main.rs"), program).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}
