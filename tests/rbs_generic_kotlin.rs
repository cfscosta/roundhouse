//! Kotlin emission and execution of generic RBS libraries.
use roundhouse::emit::kotlin;
use roundhouse::runtime_src::parse_library_with_rbs;
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

include!("support/rbs_generic_box.inc");
include!("support/rbs_generic_emit.inc");

fn generated() -> String {
    let classes = generic_classes();
    let (kt, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        classes.iter().map(|class| kotlin::emit_library_class_result(class).unwrap()).collect()
    });
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    kt
}

#[test]
fn declarations_keep_type_parameters() {
    let kt = generated();
    assert!(kt.contains("class Box<T>(item: T)"), "{kt}");
    assert!(kt.contains("fun value(): T"), "{kt}");
}

fn app_calls() -> String {
    let files = app_files(roundhouse::project::BuildTarget::Kotlin);
    let mut code = String::new();
    for (path, body) in files {
        if path.ends_with("/Article.kt") {
            let (start, end) = ("fun probe", "\n        }");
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
            let start = "open class ";
            let class = &body[body.find(start).unwrap()..];
            code += class;
            code += "\n";
        }
    }
    code
}

#[test]
fn kotlin_app_emits_typed_constructors_without_a_jvm() {
    let code = app_calls();
    assert!(code.contains("Lookup<Any?>().echo(42L)"), "{code}");
    assert!(code.contains("Lookup<Any?>().echo(43L)"), "{code}");
    assert!(code.contains(r#"Tagged<Any?>(code = 1L).echo(42L)"#), "{code}");
    assert!(code.contains(r#"Tagged<Any?>(code = 1L).echo(43L)"#), "{code}");
    assert!(code.contains("fun probeFactory(): Long"), "{code}");
}

#[test]
#[ignore = "requires kotlinc and java"]
fn kotlin_box_runs() {
    let dir = scratch::dir("kotlin-box");
    let mut kt = generated();
    let extra = parse_library_with_rbs(
        br#"
class Selection
  def initialize(item, fallback, flag)
    if flag; @value = item; else; @value = fallback; end
  end
  def value; @value; end
  def self.empty; return {}; end
  def self.list; return []; end
end
"#,
        "class Selection[T]\n @value: T\n def initialize: (T item, T fallback, bool flag) -> void\n def value: () -> T\n def self.empty: () -> untyped\n def self.list: () -> untyped\nend",
        "selection.rb",
    ).unwrap();
    kt.push_str(&kotlin::emit_library_class_result(&extra[0]).unwrap());
    // This single-class entry point registers each signature as it emits.
    // Feed dependencies first, as the project emitter does in its pre-scan.
    for class in parse_library_with_rbs(TUPLE_SOURCE, TUPLE_SIG, "read.rb").unwrap() {
        kt.push_str(&kotlin::emit_library_class_result(&class).unwrap());
    }
    let source = parse_library_with_rbs(
        b"class Choice\n def self.choose(flag); flag ? [42, 7] : [\"x\", 7]; end\nend",
        "class Choice\n def self.choose: (bool flag) -> ([Integer,Integer] | [String,Integer])\nend",
        "choice.rb",
    ).unwrap();
    kt.push_str(&kotlin::emit_library_class_result(&source[0]).unwrap());
    // A shadowed loop condition would make the JVM smoke test hang.
    assert!(!kt.contains("val flag = false"), "{kt}");
    assert!(!kt.contains("var n = n -"), "{kt}");
    kt.push_str(&app_calls());
    let guarded = parse_library_with_rbs(
        br#"
class Guarded
  def initialize(item)
    @value = item
  end
  def value
    @value
  end
  def required
    if @value.nil? then "" else @value end
  end
end
"#,
        "class Guarded\n  def initialize: (String? item) -> void\n  def value: () -> String?\n  def required: () -> String\nend",
        "guarded.rb",
    ).unwrap();
    kt.push_str(&kotlin::emit_library_class_result(&guarded[0]).unwrap());
    let by_case = parse_library_with_rbs(
        br#"
class ByCase
  def initialize(h); @h=h; end
  def lookup(k, fallback, mode)
    case mode
    when 1 then @h[k]
    else
      n = fallback
      @h[n]
    end
  end
end
"#,
        "class ByCase[K,V]\n def initialize: (Hash[K,V] h) -> void\n def lookup: (K k, K fallback, Integer mode) -> V\nend",
        "by_case.rb",
    ).unwrap();
    kt.push_str(&kotlin::emit_library_class_result(&by_case[0]).unwrap());
    kt.push_str(
        r#"
class Article(val id: Long)
fun main() {
    val named = NamedParams(true, "x")
    check(named.first() && named.second() == "x" && named.count() == 1L)
    check(Selection(1L, 2L, true).value() == 1L)
    check(Selection(1L, 2L, false).value() == 2L)
    check(Selection.empty() == emptyMap<String, Any?>())
    check(Selection.list() == emptyList<Any?>())
    check(GenericFlow.make().item() == 42L)
    val flow = GenericFlow(1L)
    check(flow.run(1L, 2L, true) == listOf(2L, 2L))
    check(flow.run(1L, 2L, false) == listOf(1L, 1L))
    check(NullableKeys(42L).items()[42L] == "value")
    check(ForwardBox.make(42L).value() == 42L)
    check(probeFactory() == 42L)
    for (x in listOf(42L, null)) {
        check(NullableResult.list(x) == listOf(x, null))
        check(NullableResult.mapValues(x) == mapOf("key" to x))
        check(NullableResult.choose(x != null) == x)
        check(NullableResult.forward(x != null) == x)
        check(NullableResult.branch(x != null, false) == x)
        check(NullableResult.pick(x != null) == x)
        check(NullableResult.selectValue(x != null) == x)
    }
    check(NullableResult.branch(false, true) == 2L)
    check(NullableResult.reverse(true) == null)
    check(NullableResult.reverse(false) == "ok")
    val ratings = Ratings<Long>(mutableMapOf("ok" to 42L, "nil" to null))
    check(ratings.lookup("ok", 1L) == 42L)
    check(Ratings<Boolean>(mutableMapOf("no" to false)).lookup("no", true))
    check(ratings.orNil("ok") == 42L)
    for (key in listOf("nil", "absent")) {
        check(ratings.lookup(key, 1L) == 1L)
        check(ratings.optional(key, 2L) == 2L)
        check(ratings.optional(key, null) == null)
    }
    val index = IndexBox<Long>(mutableMapOf())
    check(index.lookup("absent", 1L) == 1L)
    check(index.optional("absent", 2L) == 2L)
    check(index.optional("absent", null) == null)
    check(index.orNil("absent") == null)
    check(Bag(42L).items() == listOf(null))
    check(Bag(42L).map() == mapOf("x" to null))
    for ((flag, expected) in mapOf(true to "y", false to "z")) {
        val slots = Slots("x")
        val selected = if (flag) "y" else "x"
        check(slots.loopChoice("x", "y", flag) == selected)
        check(slots.caseChoice("x", "y", "z", flag) == expected)
        check(slots.rescueChoice("x", "y", "z", flag) == selected)
        check(slots.marker() == 0L)
        check(slots.branchValues("x", "y", "z", flag) == listOf(expected))
        check(slots.marker() == 9L)
        check(slots.temporary("unused", flag) == "x")
        check(slots.marker() == if (flag) 1L else 9L)
        val probe = Slots(0L)
        check(probe.choose(1L, 2L, flag) == listOf(if (flag) 2L else 1L))
        check(probe.marker() == if (flag) 9L else 0L)
        check(probe.nestedChoice(1L, 2L, true, flag) == listOf(if (flag) 2L else 1L))
        check(probe.nestedChoice(1L, 2L, false, flag) == listOf(1L))
    }
    val guarded = GuardedSlot<Long>()
    guarded.relay(1L, null)
    check(guarded.missing())
    guarded.relay(null, 2L)
    check(!guarded.missing() && guarded.x == 2L)
    guarded.guarded(null, 3L)
    guarded.guarded(4L, null)
    check(guarded.x == 3L)
    check(probeReadList() == listOf(42L))
    check(probeNestedRead() == 42L)
    check(probeNestedOptional() == null)
    check(probeDirectRead() == 42L)
    check(probeLocalRead() == null)
    val slots = Slots("x")
    check(slots.mutateArgument("", "") == 2L)
    check(slots.mutateArgument("", "abc") == 4L)
    check(slots.borrowedSizes("", "abc", true, 3L, null) == 45L)
    check(slots.borrowedSizes("", "abc", false, 3L, "ok") == 12L)
    check(slots.copySizes("abc", "x", 3L) == 7L)
    check(slots.copySizes("abc", "x", 0L) == 0L)
    val values = WidenValues<Long>().nullable(mutableListOf(7L), mutableMapOf("a" to 8L))
    check(values.pair == Pair(listOf(7L), mapOf("a" to 8L)))
    val resultOnly = ResultOnly<Long, Long>()
    check(resultOnly.empty().item == Pair(null, "x"))
    check(resultOnly.present(7L).item == Pair(7L, "x"))
    val cond = ConditionalValue<Long,Long,Long,Long>()
    for (flag in listOf(true, false)) {
        val expected = if (flag) 7L else 42L
        check(cond.branch(flag, 7L).item?.first == listOf(expected))
        check(cond.mapping(flag, 7L).item?.first == mapOf("a" to expected))
        check(cond.sequence(flag, 7L).item?.first == listOf(expected))
        check(cond.logical(flag, 7L).item?.first == listOf(if (flag) 7L else false))
    }
    val tupleReturn = TupleReturn<Long>()
    val nestedValue = NestedValue(8L)
    check(tupleReturn.boxed(nestedValue).item?.first === nestedValue)
    check(tupleReturn.inlineList(7L).item?.first == listOf(7L))
    check(tupleReturn.inlineMap(7L).item?.first == mapOf("a" to 7L))
    check(tupleReturn.nested(7L).item?.first == listOf(mapOf("a" to 7L), 42L))
    val tupleRead = TupleRead(Pair(42L, "x"))
    check(tupleRead.at(-2) == 42L && tupleRead.at(1) == "x")
    check(tupleRead.at(2) == null && tupleRead.missing() == null)
    val source = TupleSource(Pair(mutableListOf(7L), "a"))
    check(source.widen(mutableListOf(5L)).a.first[0] == 5L)
    check(source.list(mutableListOf(9L)).a.first[0] == 9L)
    check(source.direct().a.first[0] == 7L && source.direct().b.first[0] == "x")
    check(source.select(true).item[0].first[0] == 7L)
    check(source.select(false).item[0].first[0] == "x")
    val arrays = TupleMaker.mixed(Pair(mutableListOf(42L), "a"))
    check(arrays.item[0].first[0] == 42L && arrays.item[1].first[0] == "x")
    check(TupleMaker.variant(Pair("x", 5L)).item[1] == Pair("x", 5L))
    check(TupleMaker.variant(Choice.choose(false)).item[1] == Pair("x", 7L))
    check(TupleMaker.assigned(Sink()) == Pair(42L, "x"))
    check(TupleMaker.pick(Pair(42L, 7L)).item == listOf(Pair(42L, 7L), Pair(true, null)))
    val tripleRead = TripleRead(Triple(1L, 2L, 3L))
    check(tripleRead.read() == 2L)
    check(tripleRead.read() == 3L)
    check(TupleUser.nilPair().value() == null)
    check(TupleUser.nilPair().empty())
    check(tripleRead.at(1) == 2L)
    check(tripleRead.at(-1) == 3L)
    check(tripleRead.at(-4) == null)
    check(tripleRead.missing() == null)
    check(tripleRead.absent())
    check(TupleUser.pickPair(null, Pair(1L, "a"), Pair(2L, "b")).item()?.first == 2L)
    check(TupleUser.pickPair("", Pair(1L, "a"), Pair(2L, "b")).item()?.first == 1L)
    check(TupleUser.sequencePair(true).item() == Pair(42L, "x"))
    check(TupleUser.sequencePair(false).item() == Pair(7L, "y"))
    check(TupleUser.optionalPair(true).item() == Pair(42L, "x"))
    check(TupleUser.optionalPair(false).item() == null)
    check(TupleUser.nilPair().item() == Pair(42L, null))
    val guardedTuple = GuardedTuple<Long>()
    check(guardedTuple.first() == null)
    guardedTuple.put(Pair(42L, "x"))
    check(guardedTuple.first() == 42L)
    check(TupleUser.single() == 42L)
    check(TupleUser.wide() == 42L)
    check(TupleUser.pair().first() == 42L)
    check(TupleUser.assigned().first() == 42L)
    check(TupleUser.pair().item() == Pair(42L, "x"))
    check(TupleUser.triple().item() == Triple("a", Pair("b", 42L), "c"))
    check(slots.items() == listOf("x"))
    check(slots.labels()["x"] == "x")
    check(slots.values() == listOf("x"))
    check(slots.viaLocal() == listOf("x"))
    check(slots.copies("ok") == mapOf("a" to "ok", "b" to "ok"))
    check(slots.count() == 42L)
    for ((key, expected) in mapOf("a" to 42L, "b" to null, "missing" to null)) {
        check(Table.fetch(key) == expected)
        check(Table.absent(key) == (expected == null))
        check(Table.reboxed(key) == expected)
        val table = Table(mutableMapOf("a" to 42L, "b" to null))
        check(ForwardBox.wrap(table, key).value() == expected)
        check(ForwardBox.readOr(key) == (expected ?: 0L))
    }
    check(Table.unwrap(Table(mutableMapOf())) == 42L)
    check(slots.repeatChoice("x", "y", 2L) == "y")
    check(slots.decrement("x", 2.5) == 1.5)
    check(slots.step(2.5) == 1.5)
    check(slots.resetStep(null, false) == -1.0)
    check(slots.resetStep(5.0, true) == 1.0)
    check(slots.suffix("x", "abc") == "abcx")
    check(slots.copySuffix("x", "abc", "def") == "defx")
    check(slots.changeCount(1.5, null) == 0L)
    check(slots.changeCount(null, 3L) == 4L)
    check(slots.shiftCount(null, 2L, true) == null)
    check(slots.shiftCount(4L, null, true) == null)
    check(slots.shiftCount(4L, null, false) == 5L)
    check(slots.twice(null, 3L, null) == 3L)
    check(slots.twice(null, 3L, 5L) == 6L)
    check(slots.replacePresent(4L, null) == 0L)
    check(slots.replacePresent(4L, 3L) == 3L)
    check(slots.delayedGuard(4L, null) == 0L)
    check(slots.delayedGuard(null, 3L) == 4L)
    check(slots.changeCounter(4L, null) == 0.0)
    check(slots.changeCounter(null, 2.5) == -0.5)
    check(slots.replaceCount(4L, null) == 4L)
    check(slots.replaceCount(4L, 8L) == 9L)
    check(slots.incrementPresent("x", null) == 0L)
    check(slots.incrementPresent("x", 9L) == 10L)
    check(slots.decrementPresent(null) == null)
    check(slots.decrementPresent(2.5) == 1.5)
    check(slots.guardedStep(null) == 0.0)
    check(slots.guardedStep(2.5) == 1.5)
    check(slots.guardedCountdown(null, true) == 0.0)
    check(slots.guardedCountdown(2.5, true) == 1.5)
    check(slots.guardedCountdown(2.5, false) == -0.5)
    check(slots.guardedChoice("x", "y", null) == "x")
    check(slots.guardedChoice("x", "y", 2.5) == "y")
    check(slots.selectLength(null, "aa", "b", true) == 2L)
    check(slots.selectLength(null, "aa", "b", false) == 1L)
    check(slots.selectLength("x", "aa", "b", false) == 2L)
    check(slots.afterReset(null, 1L, null) == null)
    check(slots.afterReset(null, null, 2L) == 2L)
    check(slots.afterReset("x", null, null) == 0L)
    check(slots.floatChoice("x", "y", 2.0) == "y")
    check(slots.floatChoice("x", "y", 0.0) == "x")
    val slot = ForwardBox(1L)
    slot.putPresent(2L)
    slot.putPresent(null)
    check(slot.orElse(42L) == 2L)
    check(slot.putBranch(3L, null) == 3L)
    check(slot.putBranch(null, 4L) == 4L)
    check(slot.orElse(42L) == 3L)
    slot.put(null)
    check(slot.orElse(42L) == 42L)
    check(Lookup.run() == 42L)
    check(Lookup.bare() == 43L)
    check(Tagged.run() == 42L)
    check(Tagged.bare() == 43L)
    check(Twin.initialize("label") == 7L)
    check(Twin(42L).nested()["outer"]?.get("inner") == 42L)
    check(Twin(42L).nullableField()["key"] == 42L)
    val empty: MutableList<Long?> = probeEmptyItems()
    val entries: MutableMap<String, Long?> = probeEmptyEntries()
    check(empty.isEmpty() && entries.isEmpty())
    check(probeNullable() == null)
    check(probeNullableMerge()["c"] == 2L)
    check(probeStringEcho() == "ok")
    check(probeNilKey()[null] == 1L)
    check(probeNestedNil()["x"] == listOf(null))
    val paired: MutableList<Long?> = probePaired()
    val pairedMap: MutableMap<String, Long?> = probePairedMap()
    check(paired == listOf(null))
    check(pairedMap == mapOf("x" to null))
    check(probeNils() == listOf(null))
    check(probeNilMap() == mapOf("x" to null))
    check(probeWrapped() == 17L)
    check(probeAdd() == 4L)
    check(probeSelf()["answer"] == 42L)
    check(probeBare()["answer"] == 17L)
    check(probeOther()["b"] == 2L)
    check(probeSingleton() == 8L)
    check(probeMerge()["b"] == 2L)
    check(probePredicate())
    check(probeCopy() == "test")
    check(probeExplicit() == 23L)
    check(probeSeed() == 17L)
    check(probeKeyword() == 42L)
    val byCase = ByCase(mutableMapOf(1L to "one"))
    check(byCase.lookup(1L, 2L, 1L) == "one")
    check(byCase.lookup(2L, 1L, 0L) == "one")
    val store = Store(mutableMapOf(1L to "one"))
    check(store.read(1L) == "one")
    check(store.maybe(2L) == null)
    check(store.explicit(1L) == "one")
    check(store.indirect(1L) == "one")
    check(store.prefixed(1L) == "one")
    check(store.empty().isEmpty())
    check(store.guard(1L, true) == "one")
    check(store.guard(1L, false) == "one")
    check(store.choose(1L, 2L, true) == "one")
    check(store.choose(2L, 1L, false) == "one")
    check(store.optional(2L) == null)
    val nullable = Store(mutableMapOf<Long, String?>(1L to null))
    check(nullable.explicit(1L) == null)
    check(nullable.explicit(2L) == null)
    check(nullable.read(2L) == null)
    check(nullable.again(2L) == null)
    check(NestedReader(Labels(mutableMapOf("key" to Box(42L)))).fetch().value() == 42L)
    val labels = Labels(mutableMapOf("one" to 1L))
    check(labels.keep("one", 42L) == 42L)
    check(labels.nullable(42L)["key"] == 42L)
    check(labels.plain(42L)["key"] == 42L)
    check(labels.read("one") == 1L)
    check(labels.maybe("two") == null)
    check(probeNamedMap()["answer"] == 42L)
    check(probeRecords()[0]["answer"] == 42L)
    check(probeOptions()["answer"] == 42L)
    check(probeNested()["outer"]?.get("inner") == 1L)
    check(probeMissing() == mapOf("a" to 1L, "b" to null))
    check(probeStrings()["a"] == "x")
    check(probeRatings()["a"] == 1L)
    check(probeFull() == listOf(1L))
    check(probeScores() == listOf(1L, null))
    check(probeArray() == listOf("a", "b"))
    check(probeMap()["a"] == "x")
    check(probeOptional() == 42L)
    probeNil()
    check(probeAnswer() == 42L)
    check(probeInstance() == "ok")
    check(probeClass() == 7L)
    check(Box.defaultValue() == 42L)
    check(Box.number().getValue() == 42L)
    check(Box.text().read() == "ok")
    check(Consumer.mapping()["a"] == "b")
    val number: Long = Box(42L).value()
    check(number == 42L)
    val text: String = Box("hello").value()
    check(text == "hello")
    val article = Article(7L)
    val same: Article = Box(article).value()
    check(same === article)
    check(Consumer.labels() == listOf("left", "right"))
    check(Consumer.optionalNumbers() == listOf(1L, null))
    check(UseBox.forward(null) == null)
    check(UseBox.forward(42L) == 42L)
    check(UseBox.wrapped() == 42L)
    check(Guarded(null).required() == "")
    check(Guarded("ok").required() == "ok")
    check(Consumer.number() == 42L)
    check(Consumer.text() == "hello")
    check(Consumer.nilSlot(Pair(1L, null)).value() == null)
    check(Consumer.pastEnd(Pair(1L, 2L)).value() == null)
    check(Consumer.optionalSlot(Pair(1L, null)).value() == null)
    check(Consumer.optionalMiss(Pair(1L, 2L)).value() == null)
    check(Consumer.savedNil(Pair(1L, 2L)))
    check(Consumer.boxedNil(Pair(1L, 2L)))
    check(Consumer.article(article) === article)
}
"#,
    );
    std::fs::write(dir.join("Main.kt"), kt).unwrap();
    run(Command::new("kotlinc").current_dir(&dir).args([
        "Main.kt",
        "-include-runtime",
        "-d",
        "probe.jar",
    ]));
    run(Command::new("java")
        .current_dir(&dir)
        .args(["-jar", "probe.jar"]));
}

#[test]
fn application_sidecar_supplies_the_generic_library_and_model_call() {
    let (app, dir) = sidecar_app();
    use roundhouse::project::{BuildTarget, target_files};
    let (target, path, declaration, caller, signature) = (
            BuildTarget::Kotlin,
            "src/main/kotlin/app/models/Box.kt",
            "class Box<T>",
            "src/main/kotlin/app/models/Article.kt",
            "fun boxedNumber(): Long",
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
        "this.value()",
        "fun number(): Box<Long>",
        "fun text(): Box<String>",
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
    let files =
        roundhouse::project::target_files(&app, &dir, roundhouse::project::BuildTarget::Kotlin)
            .unwrap();
    let bag = &files
        .iter()
        .find(|(name, _)| name.ends_with("Bag.kt"))
        .unwrap()
        .1;
    assert!(bag.contains("MutableList<T>"), "{bag}");
    assert!(!bag.contains("MutableList<Any?>"), "{bag}");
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
        kotlin::emit_library_class_result(&factory[0])
            .unwrap()
            .contains("fun text(): Box<String>")
    );
}

#[test]
fn generic_factory_cannot_pass_a_class_ivar_to_new() {
    let classes = factory_classes();
    let (_, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_class_result(&classes[0]).unwrap()
    });
    assert!(format!("{diagnostics:?}").contains("generic class storage"));
}

#[test]
fn generic_class_storage_never_aliases_an_instance_field() {
    let classes = class_storage_classes();
    let (_, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_class_result(&classes[0]).unwrap()
    });
    assert!(format!("{diagnostics:?}").contains("generic class storage"));
}

#[test]
fn an_ivar_alone_does_not_leak_a_free_parameter_into_an_erased_class() {
    let classes = erased_classes();
    let kotlin = kotlin::emit_library_class_result(&classes[0]).unwrap();
    assert!(kotlin.contains("var value: Any?"), "{kotlin}");
}

#[test]
fn a_rigid_parameter_has_no_implicit_default() {
    let classes = rigid_classes();
    let (_, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_class_result(&classes[0]).unwrap()
    });
    assert!(format!("{diagnostics:?}").contains("uninitialized generic property"));
}

#[test]
fn generic_rest_setter_is_not_a_direct_field_initializer() {
    let classes = rest_setter_classes();
    let (_, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_classes(&classes).unwrap()
    });
    assert!(format!("{diagnostics:?}").contains("rest-parameter writer"));
}

#[test]
fn raw_generic_references_use_the_emitted_arity() {
    let (app, dir) = raw_references_app();
    use roundhouse::project::{BuildTarget, target_files};
    let (target, path, expected, model, caller, read) = (BuildTarget::Kotlin, "/Peer.kt", "other: Box<*>): Box<*>",
            "/Article.kt", "fun wrapped(): Peer<Box<*>>", ".value().value()");
    let files = target_files(&app, &dir, target).unwrap();
    let body = &files.iter().find(|f| f.0.ends_with(path)).unwrap().1;
    assert!(body.contains(expected), "{body}");
    let calls = &files.iter().find(|f| f.0.ends_with(model)).unwrap().1;
    assert!(calls.contains(caller) && calls.contains(read), "{calls}");
    let twice = "fun twice(): Peer<Peer<Box<*>>>";
    assert!(calls.contains(twice), "{calls}");
    let reused = "fun reused(): Peer<Peer<*>>";
    assert!(calls.contains(reused) && calls.contains(&reused.replace("reused", "delegated")), "{calls}");
}

#[test]
fn generic_reopenings_emit_one_class_with_the_last_definition_on_each_receiver() {
    use roundhouse::project::{BuildTarget, target_files};

    let (app, dir) = reopened_app();
    let (target, path, constructor, getter, version) = (BuildTarget::Kotlin, "/Box.kt", "class Box<T>(item: T)", "fun value(): T", "fun version()");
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
    assert!(code.contains("fun value(): String"), "{code}");
}

include!("support/rbs_generic_kotlin_review.inc");
