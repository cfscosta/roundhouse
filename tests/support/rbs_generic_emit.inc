// Shared Ruby inputs for the standalone library and application execution probes.
fn generic_classes() -> Vec<roundhouse::dialect::LibraryClass> {
    let mut classes = parse_library_with_rbs(SOURCE, SIG, "box.rb").unwrap();
    classes.extend(parse_library_with_rbs(
        b"class NamedParams\n def initialize(a, b); @a=a; @b=b; end\n def first; @a; end\n def second; @b; end\n def count; 1; end\nend",
        "class NamedParams[Clone, Long]\n def initialize: (Clone a, Long b) -> void\n def first: () -> Clone\n def second: () -> Long\n def count: () -> Integer\nend",
        "named_params.rb",
    ).unwrap());
    for (name, params, key) in [("Store", "K,V", "K"), ("Labels", "V", "String")] {
        classes.extend(
            parse_library_with_rbs(
                format!(
                    r#"
class {name}
  def initialize(h); @h=h; end
  def read(k); @h[k]; end
  def again(k); read(k); end
  def maybe(k); @h[k]; end
  def explicit(k); return @h[k]; end
  def indirect(k); found = @h[k]; found; end
  def prefixed(k); other = k; found = @h[other]; found; end
  def keep(k, fallback); found = @h[k]; fallback; end
  def nullable(value); {{"key" => value}}; end
  def plain(value); {{"key" => value}}; end
  def accept(h); h; end
  def empty; accept({{}}); end
  def guard(k, flag); return @h[k] if flag; @h[k]; end
  def choose(k, other, flag)
    if flag
      @h[k]
    else
      n = other
      @h[n]
    end
  end
  def optional(k); return @h[k]; end
end
"#
                )
                .as_bytes(),
                &format!(
                    r#"
class {name}[{params}]
  def initialize: (Hash[{key},V] h) -> void
  def read: ({key} k) -> V
  def again: ({key} k) -> V
  def maybe: ({key} k) -> V?
  def explicit: ({key} k) -> V
  def indirect: ({key} k) -> V
  def prefixed: ({key} k) -> V
  def keep: ({key} k, V fallback) -> V
  def nullable: (V value) -> Hash[String, V?]
  def plain: (V value) -> Hash[String, V]
  def accept: (Hash[{key},V] h) -> Hash[{key},V]
  def empty: () -> Hash[{key},V]
  def guard: ({key} k, bool flag) -> V
  def choose: ({key} k, {key} other, bool flag) -> V
  def optional: ({key} k) -> V?
end
"#
                ),
                "store.rb",
            )
            .unwrap(),
        );
    }
    classes.extend(
        parse_library_with_rbs(
            br#"
class OptionalTuple
  def initialize(item); @item=item; end
  def item; @item; end
end
class TripleRead
  def absent; @item[-4].nil?; end
  def initialize(item); @item=item; @count=0; end
  def step; @count=@count+1; @count; end
  def read; @item[step]; end
  def at(i); @item[i]; end
  def missing; return @item[3]; end
  def discard; @item[step]; end
end
class NilPair
  def value; @item[1]; end
  def empty; @item[1].nil?; end
  def initialize(item); @item=item; end
  def item; @item; end
end
class GuardedTuple
  def initialize; @pair=nil; end
  def put(pair); @pair=pair; end
  def first
    return nil if @pair.nil?
    @pair[0]
  end
end
class SingleTuple
  def initialize(item); @item=item; end
  def first; @item[0]; end
end
class WideTuple
  def initialize(item); @item=item; end
  def first; @item[0]; end
end
class TupleBox
  def initialize(item); @item=item; end
  def first; @item[0]; end
  def item; @item; end
end
class NestedTuple
  def initialize(item); @item=item; end
  def item; @item; end
end
class TupleUser
  def self.pick_pair(text, a, b); OptionalTuple.new(text ? a : b); end
  def self.sequence_pair(flag)
    OptionalTuple.new(if flag; n=42; [n,"x"]; else; n=7; [n,"y"]; end)
  end
  def self.optional_pair(flag); OptionalTuple.new(flag ? [42,"x"] : nil); end
  def self.nil_pair; NilPair.new([42,nil]); end
  def self.single; SingleTuple.new([42]).first; end
  def self.wide; WideTuple.new([42,"x","b","z"]).first; end
  def self.pair; TupleBox.new([42,"x"]); end
  def self.assigned; TupleBox.new((n = 42; [n, "x"])); end
  def self.triple; NestedTuple.new(["a",["b",42],"c"]); end
end
class Slots
  def second_size(a,b); b.length; end
  def mutate_argument(s,t)
    s = t
    n = second_size(s, if s.empty?; s << "a"; "x"; else; "y"; end)
    n + s.length
  end
  def text_size(s); s.length; end
  def borrowed_sizes(s,t,flag,n,opt)
    s = t
    total = 0
    while n > 0
      s << "a"
      total += text_size(opt || s)
      total += text_size(flag ? s : "x")
      total += text_size(case flag; when true; s; else; "x"; end)
      n -= 1
    end
    total
  end
  def copy_sizes(s,t,n)
    size=0
    while n > 0
      if n == 1; s=t; end
      copy=s
      size += copy.length
      n -= 1
    end
    size
  end
  def initialize(x); @x=x; @items=[x]; @labels={"x"=>x}; @marker=0; end
  def marker; @marker; end
  def loop_choice(x,y,flag)
    while flag
      x=y
      flag=false
    end
    x
  end
  def temporary(x,flag)
    if flag; x=0; x+=1; @marker=x; end
    @x
  end
  def repeat_choice(x,y,n)
    while n > 0
      n -= 1
      x=y
    end
    x
  end
  def decrement(x,n); n -= 1; n; end
  def step(n); n -= 1; n; end
  def reset_step(n,flag)
    n=0.0
    if flag; n=2.0; end
    n -= 1
    n
  end
  def suffix(x,s); s += "x"; s; end
  def copy_suffix(x,s,t); s = t; s += "x"; s; end
  def change_count(n,other); n=other; return 0 if n.nil?; n+=1; n; end
  def shift_count(n,other,flag)
    return nil if n.nil?
    n = n + 1
    if flag; n = other; end
    n
  end
  def twice(n,other,x)
    n = other
    return 0 if n.nil?
    saved = n
    n = x
    return saved if n.nil?
    n += 1
    n
  end
  def replace_present(n,other)
    return 0 if n.nil?
    n = other
    n.nil? ? 0 : n
  end
  def delayed_guard(n,other)
    n = other
    fallback = 0
    return fallback if n.nil?
    n = n + 1
    n
  end
  def change_counter(n,other)
    n = other
    return 0.0 if n.nil?
    while n > 0.0
      n -= 1
    end
    n
  end
  def replace_count(n,other)
    fallback = n
    n = other
    return fallback if n.nil?
    n += 1
    n
  end
  def increment_present(x,n); return 0 if n.nil?; n += 1; n; end
  def decrement_present(n)
    if n.nil?; nil; else; n -= 1; end
    n
  end
  def guarded_step(n); return 0.0 if n.nil?; n -= 1; n; end
  def guarded_countdown(n,once)
    return 0.0 if n.nil?
    if once
      n -= 1
    else
      while n > 0.0
        n -= 1
      end
    end
    n
  end
  def guarded_choice(x,y,n)
    return x if n.nil?
    while n > 0.0
      n -= 1
      x = y
    end
    x
  end
  def select_length(x,s,t,flag)
    if x.nil?; s = flag ? s : t; end
    s.length
  end
  def after_reset(x,n,other)
    n = n.nil? ? 0 : n
    if x.nil?; n = other; end
    n
  end
  def float_choice(x,y,n)
    while n > 0.0
      n -= 1
      x=y
    end
    x
  end
  def case_choice(x,y,z,flag)
    case flag
    when true then x=y
    else x=z
    end
    x
  end
  def rescue_choice(x,y,z,flag)
    begin
      x=y if flag
    rescue
      x=z
    end
    x
  end
  def nested_choice(x,y,outer,inner)
    if outer
      if inner; x=y; @marker=9; end
      [x]
    else
      [x]
    end
  end
  def choose(x,y,flag)
    if flag
      x=y
      @marker=9
    end
    [x]
  end
  def branch_values(x,y,z,flag)
    if flag; x=y; else; x=z; end
    @marker=9
    items=[x]
    items
  end
  def items; @items; end
  def labels; @labels; end
  def copies(v); {"a"=>v, "b"=>v}; end
  def values; [@x]; end
  def accept(xs); xs; end
  def via_local; items = [@x]; accept(items); end
  def single; @x; end
  def count; self.class.count; end
  def self.count; 42; end
end
class Table
  def initialize(h); @h=h; end
  def read(k); @h[k]; end
  def wrap(x); Slots.new(x); end
  def self.unwrap(t); t.wrap(42).single; end
  def self.fetch(k); Table.new({"a"=>42,"b"=>nil}).read(k); end
  def missing(x); x.nil?; end
  def self.absent(k)
    t = Table.new({"a"=>42,"b"=>nil})
    t.missing(t.read(k))
  end
  def self.reboxed(k); Slots.new(Table.new({"a"=>42,"b"=>nil}).read(k)).single; end
end
class StoredSlots
  def initialize(slots); @items=slots.items; @labels=slots.labels; end
end
class GuardedSlot
  def initialize; @x=nil; end
  def relay(x,y); x=y; return if x.nil?; @x=x; end
  def guarded(x,y); return if y.nil?; x=y; return if x.nil?; @x=x; end
  def missing; @x.nil?; end
end
class ForwardBox
  def self.wrap(t, k); ForwardBox.new(t.read(k)); end
  def self.read_or(k); ForwardBox.new(Table.new({"a"=>42,"b"=>nil}).read(k)).or_else(0); end
  def or_else(d); @x.nil? ? d : @x; end
  def put(v); @x=v; end
  def put_present(v); return if v.nil?; @x=v; end
  def put_branch(v, other); if v.nil?; v=other; else; @x=v; end; v; end
  def self.make(item); new(item); end
  def initialize(x); @x=x; end
  def value; @x; end
end
class NestedReader
  def initialize(labels); @labels=labels; end
  def fetch; @labels.read("key"); end
end
class WrappedBox
  def initialize(box); @box=box; end
  def box; @box; end
end
class UseBox
  def self.forward(opt); ForwardBox.new(opt).value; end
  def self.wrapped; WrappedBox.new(ForwardBox.new(42)).box.value; end
end
"#,
            r#"
class OptionalTuple[T]
  def initialize: ([T, String]? item) -> void
  def item: () -> [T, String]?
end
class TripleRead[T]
  def absent: () -> bool
  def step: () -> Integer
  def read: () -> T?
  def initialize: ([T, T, T] item) -> void
  def at: (Integer i) -> T?
  def missing: () -> T?
  def discard: () -> void
end
class NilPair[T]
  def value: () -> T?
  def empty: () -> bool
  def initialize: ([T, nil] item) -> void
  def item: () -> [T, nil]
end
class GuardedTuple[T]
  @pair: [T, String]?
  def initialize: () -> void
  def put: ([T, String] pair) -> void
  def first: () -> T?
end
class SingleTuple[T]
  def initialize: ([T] item) -> void
  def first: () -> T
end
class WideTuple[T]
  def initialize: ([T, String, String, String] item) -> void
  def first: () -> T
end
class TupleBox[T]
  def first: () -> T
  def initialize: ([T, String] item) -> void
  def item: () -> [T, String]
end
class NestedTuple[T]
  def initialize: ([String, [T, Integer], String] item) -> void
  def item: () -> [String, [T, Integer], String]
end
class TupleUser
  def self.pick_pair: (String? text, [Integer, String] a, [Integer, String] b) -> OptionalTuple[Integer]
  def self.sequence_pair: (bool flag) -> OptionalTuple[Integer]
  def self.optional_pair: (bool flag) -> OptionalTuple[Integer]
  def self.nil_pair: () -> NilPair[Integer]
  def self.single: () -> Integer
  def self.wide: () -> Integer
  def self.pair: () -> TupleBox[Integer]
  def self.assigned: () -> TupleBox[Integer]
  def self.triple: () -> NestedTuple[String]
end
class Slots[T]
  def second_size: (String a, String b) -> Integer
  def mutate_argument: (String s, String t) -> Integer
  def text_size: (String s) -> Integer
  def borrowed_sizes: (String s, String t, bool flag, Integer n, String? opt) -> Integer
  def copy_sizes: (String s, String t, Integer n) -> Integer
  @items: Array[T?]
  @labels: Hash[String,T?]
  def initialize: (T x) -> void
  def items: () -> Array[T?]
  def marker: () -> Integer
  def loop_choice: (T x, T y, bool flag) -> T
  def temporary: (T x, bool flag) -> T
  def repeat_choice: (T x, T y, Integer n) -> T
  def decrement: (T x, Float n) -> Float
  def step: (Float n) -> Float
  def reset_step: (Float? n, bool flag) -> Float
  def suffix: (T x, String s) -> String
  def copy_suffix: (T x, String s, String t) -> String
  def change_count: (Float? n, Integer? other) -> Integer
  def shift_count: (Integer? n, Integer? other, bool flag) -> Integer?
  def twice: (Integer? n, Integer? other, Integer? x) -> Integer
  def replace_present: (Integer? n, Integer? other) -> Integer
  def delayed_guard: (Integer? n, Integer? other) -> Integer
  def change_counter: (Integer? n, Float? other) -> Float
  def replace_count: (Integer n, Integer? other) -> Integer
  def increment_present: (T x, Integer? n) -> Integer
  def decrement_present: (Float? n) -> Float?
  def guarded_step: (Float? n) -> Float
  def guarded_countdown: (Float? n, bool once) -> Float
  def guarded_choice: (T x, T y, Float? n) -> T
  def select_length: (T? x, String s, String t, bool flag) -> Integer
  def after_reset: (T? x, Integer? n, Integer? other) -> Integer?
  def float_choice: (T x, T y, Float n) -> T
  def case_choice: (T x, T y, T z, bool flag) -> T
  def rescue_choice: (T x, T y, T z, bool flag) -> T
  def nested_choice: (T x, T y, bool outer, bool inner) -> Array[T]
  def choose: (T x, T y, bool flag) -> Array[T]
  def branch_values: (T x, T y, T z, bool flag) -> Array[T]
  def labels: () -> Hash[String,T?]
  def copies: (T v) -> Hash[String,T]
  def values: () -> Array[T]
  def accept: (Array[T] xs) -> Array[T]
  def via_local: () -> Array[T]
  def single: () -> T
  def count: () -> Integer
  def self.count: () -> Integer
end
class Table[V]
  def initialize: (Hash[String,V] h) -> void
  def read: (String k) -> V?
  def wrap: (V? x) -> Slots[V?]
  def self.unwrap: (Table[Integer?] t) -> Integer?
  def self.fetch: (String k) -> Integer?
  def missing: (V? x) -> bool
  def self.absent: (String k) -> bool
  def self.reboxed: (String k) -> Integer?
end
class StoredSlots
  def initialize: (Slots[Integer?] slots) -> void
end
class GuardedSlot[T]
  @x: T?
  def initialize: () -> void
  def relay: (T? x, T? y) -> void
  def guarded: (T? x, T? y) -> void
  def missing: () -> bool
end
class ForwardBox[T]
  def self.wrap: (Table[Integer?] t, String k) -> ForwardBox[Integer]
  def self.read_or: (String k) -> Integer
  def or_else: (T d) -> T
  def put: ((T | nil)? v) -> void
  def put_present: (T? v) -> void
  def put_branch: (T? v, T? other) -> T?
  def self.make: (Integer item) -> instance
  def initialize: ((T | nil)? x) -> void
  def value: () -> (T | nil)?
end
class NestedReader[T]
  def initialize: (Labels[Box[T]] labels) -> void
  def fetch: () -> Box[T]
end
class WrappedBox[T]
  def initialize: (ForwardBox[T] box) -> void
  def box: () -> ForwardBox[T]
end
class UseBox
  def self.forward: (Integer? opt) -> Integer?
  def self.wrapped: () -> Integer?
end
"#,
            "forward.rb",
        )
        .unwrap(),
    );
    classes.extend(parse_library_with_rbs(
        br#"
class GenericFlow
  def initialize(item); @item = item; end
  def self.make; ::GenericFlow.new(42); end
  def item; @item; end
  def run(x, y, flag)
    out = [if flag; x = y; x; else; x; end, x]
    out
  end
end
class NullableKeys
  def initialize(x); @items = {x => "value"}; end
  def items; @items; end
end
"#,
        r#"
class GenericFlow[T]
  def initialize: (T item) -> void
  def self.make: () -> instance
  def item: () -> T
  def run: (T x, T y, bool flag) -> Array[T]
end
class NullableKeys[T]
  @items: Hash[T?, String]
  def initialize: (T x) -> void
  def items: () -> Hash[T?, String]
end
"#,
        "flow.rb",
    ).unwrap());
    classes
}

fn generic_initializers() -> Vec<roundhouse::dialect::LibraryClass> {
    let mut rb = String::new();
    let mut rbs = String::new();
    for (name, body) in [
        ("ByIf", "if flag; @value=a; else; @value=b; end"),
        ("ByCase", "case flag; when true; @value=a; else; @value=b; end"),
        ("ByBranch", "if flag; self.value=a; else; self.value=b; end"),
        ("ByExpr", "@value=flag ? a : b"),
        ("BySetter", "self.value = a"),
    ] {
        rb += &format!("class {name}\n def initialize(a,b,flag); {body}; end\n def value=(x); @value=x; end\n def value; @value; end\nend\n");
        rbs += &format!("class {name}[T]\n @value: T\n def initialize: (T a,T b,bool flag) -> void\n def value=: (T x) -> T\n def value: () -> T\nend\n");
    }
    rb += "class ByElsif\n def initialize(a,b,c,first,second); if first; @value=a; elsif second; @value=b; else; @value=c; end; end\n def value; @value; end\nend";
    rbs += "class ByElsif[T]\n @value: T\n def initialize: (T a,T b,T c,bool first,bool second) -> void\n def value: () -> T\nend";
    parse_library_with_rbs(rb.as_bytes(), &rbs, "init.rb").unwrap()
}

fn run(cmd: &mut Command) {
    let result = cmd.output().unwrap();
    assert!(
        result.status.success(),
        "{cmd:?}\n{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

// Compile the actual app-sidecar declarations and model callers in the
// existing smoke binaries, without pulling in the web server or database.
fn app_files(target: roundhouse::project::BuildTarget) -> Vec<(String, String)> {
    use roundhouse::project::target_files;
    let dir = scratch::dir("generic-calls");
    for sub in ["lib", "sig", "app/models", "db"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let mut ruby = String::new();
    let mut rbs = String::new();
    for (name, param, input, output) in [
        ("Named", "item:, label:", "label: String, item: T", "T"),
        ("Names", "item", "Array[T] item", "Array[T]"),
        ("Scores", "item", "Array[T?] item", "Array[T?]"),
        (
            "Ratings",
            "item",
            "Hash[String, T?] item",
            "Hash[String, T?]",
        ),
        (
            "IndexBox",
            "item",
            "Hash[String, T] item",
            "Hash[String, T]",
        ),
        ("Maybe", "item", "T? item", "T?"),
        ("Twin", "item", "T item", "T"),
    ] {
        ruby += &format!(
            "class {name}\n def initialize({param}); @item = item; end\n def item; @item; end\n"
        );
        rbs += &format!(
            "class {name}[T]\n def initialize: ({input}) -> void\n def item: () -> {output}\n"
        );
        if matches!(name, "Ratings" | "IndexBox") {
            ruby += " def lookup(key, fallback); @item[key] || fallback; end\n";
            rbs += " def lookup: (String key, T fallback) -> T\n";
            ruby += " def optional(key, fallback); @item[key] || fallback; end\n";
            rbs += " def optional: (String key, T? fallback) -> T?\n";
            ruby += " def or_nil(key); @item[key] || nil; end\n";
            rbs += " def or_nil: (String key) -> T?\n";
        }
        if name == "IndexBox" {
            ruby += "
 def merge(extra); extra; end
 def read(key); @item[key]; end
 def nested_read(key); @item[key]; end
 def echo(item); item; end
 def self.merge; 7; end
 def self.other; 8; end
 def self.copy_map(extra); extra; end
 def copy_map(extra); extra; end
 def self.from_self; self.copy_map({'answer' => 42}); end
 def self.from_bare; copy_map({'answer' => 17}); end
 def other(extra); extra; end
";
            rbs += "
 def merge: (Hash[String,T] extra) -> Hash[String,T]
 def read: (String key) -> T?
 def nested_read: (String key) -> (T | nil)?
 def echo: (T item) -> T
 def self.merge: () -> Integer
 def self.other: () -> Integer
 def self.copy_map: (Hash[String,Integer] extra) -> Hash[String,Integer]
 def copy_map: (Hash[String,T] extra) -> Hash[String,T]
 def self.from_self: () -> Hash[String,Integer]
 def self.from_bare: () -> Hash[String,Integer]
 def other: (Hash[String,T] extra) -> Hash[String,T]
";
        }
        if name == "Twin" {
            ruby += "
 def self.initialize(label); 7; end
 def nested; {'outer' => {'inner' => @item}}; end
 def nullable_field; return {'key' => @item}; end
 def self.make(label: \"ok\", item:); new(item); end
 def self.item; 7; end
 def answer; 42; end
 def replicate; self.class.new(@item); end
 def self.seed; number = 17; new(number); end
 def self.explicit; return self.new(23); end
 def self.wrap(x); new(x); end
 def add(n); n + 1; end
 def class_item; 9; end
 def empty?; false; end
 def self.empty?; true; end
";
            rbs += "
 def self.initialize: (String label) -> Integer
 def nested: () -> Hash[String, Hash[String,T]]
 def nullable_field: () -> Hash[String,T?]
 def self.make: (item: Integer, ?label: String) -> instance
 def self.item: () -> Integer
 def answer: () -> Integer
 def replicate: () -> Twin[T]
 def self.seed: () -> instance
 def self.explicit: () -> instance
 def self.wrap: (Integer x) -> instance
 def add: (Integer n) -> Integer
 def class_item: () -> Integer
 def empty?: () -> bool
 def self.empty?: () -> bool
";
        }
        ruby += "end\n";
        rbs += "end\n";
    }
    ruby += "class Lookup\n def initialize; end\n def echo(k); k; end\n def self.run; Lookup.new.echo(42); end\n def self.bare; new.echo(43); end\nend\n";
    rbs += "class Lookup[T]\n def initialize: () -> void\n def echo: (T k) -> T\n def self.run: () -> untyped\n def self.bare: () -> untyped\nend\n";
    ruby += "class Tagged\n def initialize(label: 'ok', code:); @label=label; @code=code; end\n def echo(k); k; end\n def self.run; Tagged.new(code: 1).echo(42); end\n def self.bare; new(code: 1).echo(43); end\nend\n";
    rbs += "class Tagged[T]\n def initialize: (code: Integer, ?label: String) -> void\n def echo: (T k) -> T\n def self.run: () -> untyped\n def self.bare: () -> untyped\nend\n";
    ruby += "class Bag\n def initialize(seed); @seed=seed; @items=[nil]; @map={'x'=>nil}; end\n def items; @items; end\n def map; @map; end\nend\n";
    rbs += "class Bag[T]\n @items: Array[T?]\n @map: Hash[String,T?]\n def initialize: (T seed) -> void\n def items: () -> Array[T?]\n def map: () -> Hash[String,T?]\nend\n";
    ruby += "class Coupled\n def initialize(items, right); @items = items; @right = right; end\n def items; @items; end\nend\n";
    rbs += "class Coupled[T]\n def initialize: (Array[T?] items, T right) -> void\n def items: () -> Array[T?]\nend\n";
    ruby += "class PairedMap\n def initialize(items:, right:); @items = items; @right = right; end\n def items; @items; end\nend\n";
    rbs += "class PairedMap[T]\n def initialize: (right: T, items: Hash[String,T?]) -> void\n def items: () -> Hash[String,T?]\nend\n";
    ruby += r#"
class NullableResult
  def initialize(item); @item = item; end
  def value; @item; end
  def items; [@item, nil]; end
  def labels; {"key" => @item}; end
  def self.list(x); b = NullableResult.new(x); b.items; end
  def self.map_values(x); NullableResult.new(x).labels; end
  def self.choose(flag); NullableResult.new(flag ? 42 : nil).value; end
  def self.reverse(flag); NullableResult.new(flag ? nil : "ok").value; end
  def self.pass(x); x; end
  def self.forward(flag); NullableResult.pass(flag ? 42 : nil); end
  def self.branch(a,b); NullableResult.pass(if a then 42 elsif b then 2 end); end
  def self.pick(flag); NullableResult.pass(case flag when true then 42 else nil end); end
  def self.select_value(flag); NullableResult.new(case flag when true then 42 else nil end).value; end
end
"#;
    rbs += r#"
class NullableResult[T]
  def initialize: (T item) -> void
  def value: () -> T
  def items: () -> Array[T?]
  def labels: () -> Hash[String, T?]
  def self.list: (Integer? x) -> Array[Integer?]
  def self.map_values: (Integer? x) -> Hash[String, Integer?]
  def self.choose: (bool flag) -> Integer?
  def self.reverse: (bool flag) -> String?
  def self.pass: (Integer? x) -> Integer?
  def self.forward: (bool flag) -> Integer?
  def self.branch: (bool a, bool b) -> Integer?
  def self.pick: (bool flag) -> Integer?
  def self.select_value: (bool flag) -> Integer?
end
"#;
    std::fs::write(dir.join("lib/boxes.rb"), ruby).unwrap();
    std::fs::write(dir.join("sig/boxes.rbs"), rbs).unwrap();
    std::fs::write(dir.join("db/schema.rb"), "ActiveRecord::Schema.define do\n create_table :articles do |t|\n t.string :title\n end\nend\n").unwrap();
    std::fs::write(
        dir.join("app/models/article.rb"),
        r#"
class Article < ActiveRecord::Base
  def self.probe_factory; Twin.make(item: 42).item; end
  def self.probe_nested_read; IndexBox.new({"a" => 42}).nested_read("a"); end
  def self.probe_nested_optional; IndexBox.new({"a" => 42, "b" => nil}).nested_read("b"); end
  def self.probe_direct_read; IndexBox.new({"a" => 42, "b" => nil}).read("a"); end
  def self.probe_read_list; [IndexBox.new({"a" => 42, "b" => nil}).read("a")]; end
  def self.probe_local_read
    table = IndexBox.new({"a" => 42, "b" => nil})
    value = table.read("b")
    value
  end
  def self.probe_nullable; IndexBox.new({"a" => 1, "b" => nil}).echo(nil); end
  def self.probe_nullable_merge; IndexBox.new({"a" => 1, "b" => nil}).merge({"c" => 2}); end
  def self.probe_string_echo; IndexBox.new({"a" => "x"}).echo("ok"); end
  def self.probe_nil_key; Twin.new({nil => 1}).item; end
  def self.probe_nested_nil; Twin.new({"x" => [nil]}).item; end
  def self.probe_paired; Coupled.new([nil], 42).items; end
  def self.probe_empty_items; Coupled.new([], 42).items; end
  def self.probe_empty_entries; PairedMap.new(right: 42, items: {}).items; end
  def self.probe_paired_map; PairedMap.new(items: {"x" => nil}, right: 42).items; end
  def self.probe_nils; Twin.new([nil]).item; end
  def self.probe_nil_map; Twin.new({"x" => nil}).item; end
  def self.probe_wrapped; Twin.wrap(17).item; end
  def self.probe_add; Twin.new(1).add(3); end
  def self.probe_self; IndexBox.from_self; end
  def self.probe_bare; IndexBox.from_bare; end
  def self.probe_other; IndexBox.new({"a" => 1}).other({"b" => 2}); end
  def self.probe_singleton; IndexBox.other; end
  def self.probe_merge; IndexBox.new({"a" => 1}).merge({"b" => 2}); end
  def self.probe_predicate; Twin.empty?; end
  def self.probe_copy; Twin.new("test").replicate.item; end
  def self.probe_explicit; Twin.explicit.item; end
  def self.probe_seed; Twin.seed.item; end
  def self.probe_keyword; Named.new(label: "id", item: 42).item; end
  def self.probe_named_map; Named.new(item: {answer: 42}, label: "id").item; end
  def self.probe_records; Twin.new([{answer: 42}]).item; end
  def self.probe_options; Twin.new(answer: 42).item; end
  def self.probe_nested; Twin.new({"outer" => {"inner" => 1}}).item; end
  def self.probe_missing; IndexBox.new({"a" => 1, "b" => nil}).item; end
  def self.probe_strings; Ratings.new({"a" => "x"}).item; end
  def self.probe_ratings; Ratings.new({"a" => 1}).item; end
  def self.probe_full; Scores.new([1]).item; end
  def self.probe_scores; Scores.new([1, nil]).item; end
  def self.probe_array; Names.new(["a", "b"]).item; end
  def self.probe_map; IndexBox.new({"a" => "x"}).item; end
  def self.probe_optional; Maybe.new(42).item; end
  def self.probe_nil; Twin.new(nil).item; end
  def self.probe_answer; Twin.new(42).answer; end
  def self.probe_instance; Twin.new("ok").item; end
  def self.probe_class; Twin.item; end
end
"#,
    )
    .unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let (files, diagnostics) =
        roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    files
}

const TUPLE_SOURCE: &[u8] = br#"
class LocalTuple
  def initialize(item); @item=item; end
  def tag(i, tag); x=@item[i]; tag; end
end
class TupleRead
  def optional(i); return @item[i]; end
  def initialize(item); @item=item; end
  def at(i); @item[i]; end
  def missing; @item[-3]; end
end
class TupleStore
  def initialize(item); @item=item; end
end
class NestedValue
  def initialize(value); @value=value; end
end
class NullableContainers
  def initialize(pair); @pair=pair; end
end
class WidenValues
  def nullable(xs,ys); NullableContainers.new([xs,ys]); end
end
class ResultOnly
  def empty; TupleRead.new([nil, "x"]); end
  def present(x); TupleRead.new([x, "x"]); end
end
class ConditionalValue
  def branch(flag,x); TupleRead.new([[flag ? x : 42], "a"]); end
  def mapping(flag,x); TupleRead.new([{"a"=>(flag ? x : 42)}, "a"]); end
  def logical(flag,x); TupleRead.new([[flag && x], "a"]); end
  def sequence(flag,x); TupleRead.new([[if flag; v=x; v; else; 42; end], "a"]); end
  def objects(xs); TupleRead.new([xs, "a"]); end
end
class TupleReturn
  def boxed(x); TupleRead.new([x, "x"]); end
  def inline_list(x); TupleRead.new([[x], "x"]); end
  def inline_map(x); TupleRead.new([{"a"=>x}, "x"]); end
  def nested(x); TupleRead.new([[{"a"=>x}, 42], "x"]); end
  def inner(x); TupleStore.new([[42,x]]); end
  def maybe(x); TupleRead.new([x, "x"]); end
  def mapping(x); TupleRead.new([x, "x"]); end
  def typed(x); TupleRead.new([x, "x"]); end
  def mixed(x); LocalTuple.new([x, "x"]); end
end
class TupleArrays
  def initialize(item); @item=item; end
end
class PairSink
  def initialize(a,b); @a=a; @b=b; end
end
class TupleSource
  def widen(xs); PairSink.new([xs,"a"], [xs,"b"]); end
  def list(xs); PairSink.new([xs,"a"], [["x"], "a"]); end
  def direct; PairSink.new(@pair, [["x"], "a"]); end
  def initialize(pair); @pair=pair; end
  def select(flag); TupleArrays.new([flag ? @pair : [["x"],"a"]]); end
end
class Sink
  def echo(value); value; end
end
module Shapes
  class Holder
    def initialize(item); @item=item; end
  end
end
class BoundCaller
  def wrap(x); Shapes::Holder.new([x, "x"]); end
  def forward(sink,x); sink.echo(x); end
  def recover(pair); TupleStore.new([pair]); end
end
class TupleMaker
  def self.assigned(sink); sink.echo((n = 42; [n, "x"])); end
  def self.mixed(pair); TupleArrays.new([pair,[["x"],"a"]]); end
  def self.variant(pair); TupleStore.new([[42,7], pair]); end
  def self.pick(pair); TupleStore.new([pair,[true,nil]]); end
end
"#;
const TUPLE_SIG: &str = r#"
class LocalTuple[T]
  def initialize: ([T, T] item) -> void
  def tag: (Integer i, untyped tag) -> untyped
end
class TupleRead[T]
  def optional: (Integer i) -> (T | String)?
  def initialize: ([T, String] item) -> void
  def at: (Integer i) -> untyped
  def missing: () -> untyped
end
class TupleStore[T,U]
  def initialize: (Array[[T,U?]] item) -> void
end
class NestedValue[T]
  def initialize: (T value) -> void
end
class NullableContainers[T]
  def initialize: ([Array[T], Hash[String,T]] pair) -> void
end
class WidenValues[U]
  def nullable: (Array[U] xs, Hash[String,U] ys) -> NullableContainers[U?]
end
class ResultOnly[U,V]
  def empty: () -> TupleRead[U?]
  def present: (V x) -> TupleRead[V?]
end
class ConditionalValue[A,B,C,D]
  def branch: (bool flag, A x) -> TupleRead[untyped]
  def mapping: (bool flag, B x) -> TupleRead[untyped]
  def logical: (bool flag, C x) -> TupleRead[untyped]
  def sequence: (bool flag, D x) -> TupleRead[untyped]
  def objects: (Hash[String,NestedValue[Integer]] xs) -> TupleRead[untyped]
end
class TupleReturn[U]
  def boxed: (NestedValue[U] x) -> TupleRead[untyped]
  def inline_list: (U x) -> TupleRead[untyped]
  def inline_map: (U x) -> TupleRead[untyped]
  def nested: (U x) -> TupleRead[untyped]
  def inner: (U? x) -> TupleStore[untyped,untyped]
  def maybe: (U? x) -> TupleRead[untyped]
  def mapping: (Hash[String,U] x) -> TupleRead[untyped]
  def typed: (U x) -> TupleRead[untyped]
  def mixed: (U x) -> LocalTuple[untyped]
end
class TupleArrays[T]
  def initialize: (Array[[Array[T], String]] item) -> void
end
class PairSink[T]
  def initialize: ([Array[T], String] a, [Array[T], String] b) -> void
end
class TupleSource[U]
  def widen: (Array[U] xs) -> PairSink[untyped]
  def list: (Array[U] xs) -> PairSink[untyped]
  def direct: () -> PairSink[untyped]
  def initialize: ([Array[U], String] pair) -> void
  def select: (bool flag) -> TupleArrays[untyped]
end
class Sink[T]
  def echo: (T value) -> T
end
module Shapes
  class Holder[T]
    def initialize: ([T, String] item) -> void
  end
end
class BoundCaller[A,B,C]
  def wrap: (A x) -> Shapes::Holder[untyped]
  def forward: (Sink[untyped] sink, B x) -> untyped
  def recover: (([Integer,C] | [String,C]) pair) -> TupleStore[untyped,C]
end
class TupleMaker
  def self.assigned: (Sink[[Integer, String]] sink) -> [Integer, String]
  def self.mixed: ([Array[Integer],String] pair) -> TupleArrays[untyped]
  def self.variant: (([Integer,Integer] | [String,Integer]) pair) -> TupleStore[untyped,Integer]
  def self.pick: ([Integer,Integer] pair) -> TupleStore[untyped,Integer]
end
"#;


fn sidecar_app() -> (roundhouse::App, std::path::PathBuf) {
    let dir = box_app("generic-sidecar");
    for sub in ["app/models", "db"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("db/schema.rb"), "ActiveRecord::Schema.define do\n  create_table :articles do |t|\n    t.string :title\n  end\nend\n").unwrap();
    std::fs::write(dir.join("app/models/article.rb"), "class Article < ActiveRecord::Base\n  def self.boxed\n    Box.new(42)\n  end\n  def self.boxed_number\n    Box.new(42).value\n  end\nend\n").unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    (app, dir)
}

fn generic_ivar_app() -> (roundhouse::App, std::path::PathBuf) {
    let dir = scratch::dir("app-generic-ivars");
    for (path, content) in [
        (
            "lib/bag.rb",
            "class Bag\n def initialize; @items = []; end\n def items; @items; end\nend\n",
        ),
        (
            "sig/bag.rbs",
            "class Bag[T]\n @items: Array[T]\n def initialize: () -> void\n def items: () -> Array[T]\nend\n",
        ),
    ] {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    (app, dir)
}

fn raw_references_app() -> (roundhouse::App, std::path::PathBuf) {
    let dir = box_app("raw-signature");
    std::fs::write(dir.join("lib/peer.rb"), r#"
class Peer
  def initialize(x); @x=x; end
  def pass(other); other; end
  def self.via(other); new(Helper.via(other)); end
  def reuse(other); other; end
  def self.reuse(peer, other); new(peer.reuse(other)); end
  def self.double_wrap(box); new(wrap(box)); end
  def self.wrap(box); new(box); end
  def value; @x; end
end
class Helper
  def initialize(item); @item=item; end
  def self.via(other); other; end
end
"#).unwrap();
    std::fs::write(dir.join("sig/peer.rbs"), r#"
class Peer[U]
  def initialize: (U x) -> void
  def pass: (Box other) -> Box
  def self.via: (Peer other) -> instance
  def reuse: (Peer other) -> Peer
  def self.reuse: (Peer[Integer] peer, Peer other) -> instance
  def self.double_wrap: (Box box) -> instance
  def self.wrap: (Box box) -> instance
  def value: () -> U
end
class Helper[V]
  def initialize: (V item) -> void
  def self.via: (Peer other) -> Peer
end
"#).unwrap();
    for sub in ["app/models", "db"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("db/schema.rb"), "ActiveRecord::Schema.define do\n create_table :articles do |t|\n t.string :title\n end\nend\n").unwrap();
    std::fs::write(dir.join("app/models/article.rb"), r#"
class Article < ActiveRecord::Base
  def self.wrapped; Peer.wrap(Box.new(42)); end
  def self.twice; Peer.double_wrap(Box.new(42)); end
  def self.reused; Peer.reuse(Peer.new(1), Peer.new(2)); end
  def self.delegated; Peer.via(Peer.new(2)); end
  def self.nested; Peer.wrap(Box.new(42)).value.value; end
end
"#).unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    (app, dir)
}

fn reopened_app() -> (roundhouse::App, std::path::PathBuf) {
    let dir = box_app("generic-reopenings");
    std::fs::write(dir.join("lib/box.rb"), r#"
class Box
  def initialize(item); @item = item; end
  def version; 13; end
  def self.version; 99; end
  def self.value; "label"; end
end
class Box
  def value; @item; end
end
class Box
  def version; 42; end
end
"#).unwrap();
    std::fs::write(dir.join("sig/box.rbs"), r#"
class Box[T]
  @item: T
  def initialize: (T item) -> void
  def value: () -> T
  def self.value: () -> String
  def version: () -> Integer
  def self.version: () -> Integer
end
"#).unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    (app, dir)
}

fn factory_classes() -> Vec<roundhouse::dialect::LibraryClass> {
    parse_library_with_rbs(
        b"class Slot\n def initialize(x); @x=x; end\n def self.load; self.new(@saved); end\nend",
        "class Slot[T]\n @x: T\n self.@saved: String\n def initialize: (T x) -> void\n def self.load: () -> Slot[String]\nend",
        "slot.rb",
    ).unwrap()
}

fn class_storage_classes() -> Vec<roundhouse::dialect::LibraryClass> {
    parse_library_with_rbs(
        b"class Slot\n def initialize(x); @x=x; end\n def self.save(x); @x=x; end\n def self.last; @x; end\nend",
        "class Slot[T]\n @x: T\n self.@x: String?\n def initialize: (T x) -> void\n def self.save: (String x) -> void\n def self.last: () -> String?\nend",
        "slot.rb",
    ).unwrap()
}

fn erased_classes() -> Vec<roundhouse::dialect::LibraryClass> {
    parse_library_with_rbs(
        b"class Slot\n def initialize(x); @value=x; end\nend",
        "class Slot[T]\n @value: T?\n def initialize: (untyped x) -> void\nend",
        "slot.rb",
    )
    .unwrap()
}

fn rigid_classes() -> Vec<roundhouse::dialect::LibraryClass> {
    parse_library_with_rbs(
        b"class Slot\n def initialize\n end\n def store(item)\n @item = item\n end\nend",
        "class Slot[T]\n def initialize: () -> void\n def store: (T item) -> void\nend",
        "slot.rb",
    )
    .unwrap()
}

fn rest_setter_classes() -> Vec<roundhouse::dialect::LibraryClass> {
    parse_library_with_rbs(
        b"class Box\n def initialize(x);self.items=x;end\n def items=(*xs);@items=xs;end\nend",
        "class Box[T]\n @items: Array[T]\n def initialize: (T x) -> void\n def items=: (*T xs) -> void\nend",
        "box.rb",
    ).unwrap()
}
