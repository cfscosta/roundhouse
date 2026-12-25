#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::{Ty, analyze::Analyzer, ingest::ingest_app_from_tree};

const FRESH: &str = r#"
class UniqueValues
  def numbers
    Set.new([2, 1, 2])
  end
  def names
    ["a", "a", "b"].to_set
  end
  def forwarded
    numbers.to_a
  end
  def combined
    (numbers + Set.new([1, 3])).to_a
  end
  def memo
    @memo ||= Set.new([1]) | Set.new([2])
  end
  def after_mutation
    memo.add("other")
    memo.to_a
  end
  def cached_numbers
    @saved ||= numbers
  end
  def changed_numbers
    cached_numbers.add("other")
    cached_numbers.to_a
  end
  def list
    Set.new([2, 1, 2]).to_a
  end
  def keys
    [:a, :b, :a].to_set.to_a
  end
  def member(value)
    value.presence_in(Set.new(["a"]).to_a.tap { |items| items.first })
  end
  def concatenated(value) = value.presence_in(Set.new([1]).to_a.map { |n| n.to_s } + ["x"])
  def difference(value) = value.presence_in(Set.new(["a"]).to_a - ["b"])
  def intersection(value) = value.presence_in(Set.new(["a"]).to_a & ["a"])
  def as_text(value) = value.presence_in(Set.new([1]).to_a.flat_map { |n| n.to_s })
  def mapped_words = Set.new([1]).to_a.map { |n| n.to_s }
  def mapped_member(value) = value.presence_in(mapped_words)
  def sampled(value) = value.presence_in(Set.new([1]).to_a.map { |n| n.to_s }.sample(1))
  def keyword_text(value) = pick(value, items: Set.new([1]).to_a.map { |n| n.to_s })
  def pick(value, items:) = value.presence_in(items)
  def direct_text(value) = include_item(value, Set.new([1]).to_a.map { |n| n.to_s })
  def include_item(value, items) = value.presence_in(items)
  def self.direct_text(value) = include_item(value, Set.new([1]).to_a.map { |n| n.to_s })
  def self.include_item(value, items) = value.presence_in(items)
  def stored_text(value)
    items = Set.new([1]).to_a.map { |n| n.to_s }
    value.presence_in(items)
  end
  def enumerated(value) = value.presence_in(["a"].flat_map.to_a)
  def as_symbols(value) = value.presence_in([1].collect_concat { |n| :one })
  def flattened(value) = value.presence_in(Set.new(["a"]).to_a.flatten(1))
end
"#;

#[test]
fn fresh_set_evidence_does_not_specialize_mutable_reads() {
    let source = format!(
        r#"{FRESH}
class OpenValues
  def empty
    Set.new
  end
  def converted
    Set.new([2]) {{ |n| n.to_s }}
  end
  def mixed
    Set.new([1, "other"])
  end
  def incompatible
    (Set.new([1]) | ["two"].to_set).to_a
  end
  def from_variable
    source = [1]
    Set.new(source).to_a
  end
  def changed
    values = Set.new([2])
    alias_set = values
    alias_set.add("other")
    values.to_a
  end
end
"#
    );
    let mut app = ingest_app_from_tree(
        [
            ("db/schema.rb", "ActiveRecord::Schema.define do\nend\n"),
            ("app/services/unique_values.rb", source.as_str()),
        ]
        .into_iter()
        .map(|(p, s)| (p.into(), s.as_bytes().to_vec()))
        .collect(),
    )
    .unwrap();
    Analyzer::new(&app).analyze(&mut app);
    let result = |name: &str| {
        app.library_classes
            .iter()
            .filter(|c| matches!(c.name.0.as_str(), "OpenValues" | "UniqueValues"))
            .flat_map(|c| c.methods.iter())
            .find(|m| m.name.as_str() == name)
            .unwrap()
            .body
            .ty
            .clone()
            .unwrap()
    };
    for (name, expected) in [("numbers", Ty::Int), ("names", Ty::Str)] {
        let t = result(name);
        assert!(
            matches!(&t, Ty::Class { id, args } if id.0.as_str()=="Set" && args.as_slice()==[expected]),
            "{name}: {t:?}"
        );
    }
    for (name, item) in [
        ("list", Ty::Int),
        ("forwarded", Ty::Int),
        ("combined", Ty::Int),
        ("keys", Ty::Sym),
        ("changed", Ty::Untyped),
        ("after_mutation", Ty::Untyped),
        ("changed_numbers", Ty::Untyped),
        ("incompatible", Ty::Untyped),
        ("from_variable", Ty::Untyped),
    ] {
        assert_eq!(result(name), Ty::Array { elem: item.into() }, "{name}");
    }
    for name in ["empty", "converted", "mixed"] {
        let t = result(name);
        assert!(
            !matches!(&t, Ty::Class { id, args } if id.0.as_str()=="Set" && !args.is_empty()),
            "{name}: {t:?}"
        );
    }
}

#[test]
fn emitted_set_construction_preserves_uniqueness_and_iteration_order() {
    emit_and_run::real_blog()
        .write("app/services/unique_values.rb", FRESH)
        .run_ruby(
            r#"
values = UniqueValues.new
raise unless values.numbers == Set.new([1, 2])
raise unless values.names == Set.new(["b", "a"])
raise unless values.list == [2, 1]
raise unless values.forwarded == [2, 1]
raise unless values.combined == [2, 1, 3]
raise unless values.numbers.to_a == [2, 1]
raise unless values.keys == [:a, :b]
raise unless values.member("a") == "a"
raise unless values.member("b").nil?
raise unless values.concatenated("1") == "1" && values.concatenated("x") == "x" && values.concatenated("2").nil?
raise unless values.difference("a") == "a" && values.difference("b").nil?
raise unless values.intersection("a") == "a" && values.intersection("b").nil?
raise unless values.as_text("1") == "1" && values.as_text("2").nil?
raise unless values.mapped_member("1") == "1" && values.mapped_member("2").nil?
raise unless values.sampled("1") == "1" && values.sampled("2").nil?
raise unless values.keyword_text("1") == "1" && values.keyword_text("2").nil?
raise unless values.direct_text("1") == "1" && values.direct_text("2").nil?
raise unless UniqueValues.direct_text("1") == "1" && UniqueValues.direct_text("2").nil?
raise unless values.stored_text("1") == "1" && values.stored_text("2").nil?
raise unless values.enumerated("a") == "a" && values.enumerated("b").nil?
raise unless values.as_symbols(:one) == :one && values.as_symbols(:two).nil?
raise unless values.flattened("a") == "a" && values.flattened("b").nil?
raise unless values.after_mutation == [1, 2, "other"]
raise unless values.changed_numbers == [2, 1, "other"]
raise unless values.forwarded == [2, 1]
"#,
        )
        .assert_passes();
}

fn analyzed(source: &str) -> roundhouse::App {
    analyzed_with_signature(source, "")
}

fn analyzed_with_signature(source: &str, signature: &str) -> roundhouse::App {
    let mut app = ingest_app_from_tree(
        [
            ("db/schema.rb", "ActiveRecord::Schema.define do\nend\n"),
            ("app/services/values.rb", source),
            ("sig/values.rbs", signature),
        ]
        .into_iter()
        .filter(|(_, s)| !s.is_empty())
        .map(|(p, s)| (p.into(), s.as_bytes().to_vec()))
        .collect(),
    )
    .unwrap();
    Analyzer::new(&app).analyze(&mut app);
    app
}

fn inferred(source: &str, name: &str) -> Ty {
    body_type(&analyzed(source), name)
}

fn body_type(app: &roundhouse::App, name: &str) -> Ty {
    app.library_classes
        .iter()
        .flat_map(|c| &c.methods)
        .find(|m| m.name.as_str() == name)
        .unwrap()
        .body
        .ty
        .clone()
        .unwrap()
}

#[test]
fn rooted_constructor_and_union_factories_keep_the_element_type() {
    let source = r#"
class Values
  def rooted = ::Set.new([1]).to_a
  def both = Set.new([1]) | Set.new([2])
  def list = both.to_a
  def delayed_list = delayed.to_a
  def delayed = Set.new([number])
  def number = one
  def one = 1
end
"#;
    for name in ["list", "rooted", "delayed_list"] {
        assert_eq!(
            inferred(source, name),
            Ty::Array {
                elem: Ty::Int.into()
            },
            "{name}"
        );
    }
}

#[test]
fn an_overridden_factory_is_not_a_proof_for_the_parent() {
    let source = r#"
class Values
  def numbers = Set.new([1])
  def list = numbers.to_a
end
class Child < Values
  def numbers = Set.new(["other"])
end
"#;
    assert_eq!(
        inferred(source, "list"),
        Ty::Array {
            elem: Ty::Untyped.into()
        }
    );
}

#[test]
fn a_mixin_can_change_set_construction() {
    for (mixin, definition) in [
        ("prepend", r#"def initialize(items) = super(["other"])"#),
        ("extend", r#"def new(items) = super(["other"])"#),
    ] {
        let source = format!(r#"
module Replacement
  {definition}
end
class Set
  {mixin} Replacement
end
class Values
  def list = Set.new([1]).to_a
end
"#);
        assert_eq!(inferred(&source, "list"), Ty::Array { elem: Ty::Untyped.into() }, "{mixin}");
    }
}

#[test]
fn descendant_mixins_can_override_inherited_factories() {
    for (receiver, mixin) in [
        ("", "include Replacement"),
        ("", "prepend Replacement"),
        ("", "prepend Wrapper"),
        ("", "include Outer"),
        ("self.", "extend Replacement"),
        ("self.", "include Installer"),
    ] {
        let source = format!(r#"
module Replacement
  def numbers = Set.new(["other"])
end
module Wrapper
  prepend Replacement
end
module Outer
  include Wrapper
end
module Installer
  def self.included(base) = base.extend(Replacement)
end
class Values
  def {receiver}numbers = Set.new([1])
  def {receiver}list = numbers.to_a
end
class Child < Values
  {mixin}
end
"#);
        assert_eq!(
            inferred(&source, "list"),
            Ty::Array { elem: Ty::Untyped.into() },
            "{mixin}"
        );
    }
}

#[test]
fn a_factory_result_stored_in_a_local_loses_its_type_argument() {
    let source = r#"
class Values
  def numbers = Set.new([1])
  def changed
    values = numbers
    other = values
    other.add("text")
    values
  end
end
"#;
    let ty = inferred(source, "changed");
    assert!(
        matches!(&ty, Ty::Class { id, args } if id.0.as_str()=="Set" && args.is_empty()),
        "{ty:?}"
    );
}

#[test]
fn declared_set_elements_survive_storage_and_local_aliases() {
    let app = analyzed_with_signature(
        r#"
class Values
  def names = @names
  def direct = names
  def stored
    copy = names
    copy
  end
  def factory = Set.new(["a"])
  def aliased
    copy = self.factory
    other = copy
    other
  end
  def from_parameter(items)
    copy = items
    copy
  end
  def caller = from_parameter(names)
  def forwarded = names
  def assigned
    copy = forwarded
    copy
  end
  def helper(items)
    copy = items
    copy
  end
  def check = helper(names)
end
"#,
        r#"
class Values
  def names: () -> Set[String]
  def factory: () -> Set[String]
  def from_parameter: (Set[String]) -> Set[String]
end
"#,
    );
    for name in ["direct", "stored", "aliased", "from_parameter", "assigned", "helper", "check"] {
        let ty = body_type(&app, name);
        assert!(
            matches!(&ty, Ty::Class { id, args } if id.0.as_str() == "Set" && args.as_slice() == [Ty::Str]),
            "{name}: {ty:?}"
        );
    }
}

#[test]
fn storing_an_indirect_or_external_factory_result_still_erases_evidence() {
    let app = analyzed(
        r#"
class Source
  def names = Set.new(["a"])
end
class Values
  def forwarded = Source.new.names
  def external
    copy = Source.new.names
    copy
  end
  def indirect
    copy = forwarded
    copy
  end
  def from_parameter(items)
    copy = items
    copy
  end
  def caller = from_parameter(forwarded)
end
"#,
    );
    for name in ["external", "indirect", "from_parameter"] {
        let ty = body_type(&app, name);
        assert!(
            matches!(&ty, Ty::Class { id, args } if id.0.as_str() == "Set" && args.is_empty()),
            "{name}: {ty:?}"
        );
    }
}

fn assert_presence_in_unsupported(source: &str) {
    use roundhouse::{analyze::diagnose, diagnostic::DiagnosticKind};

    // Rails returns 7 for member(7). Neither the String nor Symbol
    // implementation of presence_in can answer that mixed list.
    let diagnostics = diagnose(&analyzed(source));
    assert!(
        diagnostics.iter().any(|d| matches!(&d.kind,
            DiagnosticKind::Unsupported { construct, detail, .. }
                if construct.as_str() == "Object extension" && detail.contains("presence_in"))),
        "{source}: {diagnostics:?}"
    );
}

#[test]
fn an_aliased_set_conversion_cannot_ground_presence_in() {
    for list in [
        "names.to_a",
        "[:a].to_set.to_a",
        "more_words",
        "names.to_a.dup",
        "names.to_a.reverse",
        "names.to_a.to_a",
        "names.to_a.reverse.dup",
        "names.to_a.map { |s| s }",
        "names.to_a.collect { |s| copy = s; copy }",
        "names.to_a.flat_map { |s| [s] }",
        "Set.new([1]).to_a.map { |n| n.to_s }",
        r#"Set.new([1]).to_a.map { |n| n.to_s } + ["x"]"#,
        "mapped_words",
        r#"[*Set.new(["a"]).to_a]"#,
        r#"["b", *names.to_a.reverse].dup"#,
        r#"Set.new(["a"]).to_a || []"#,
        "nil || names.to_a",
        "true && names.to_a",
    ] {
        assert_presence_in_unsupported(&format!(
            r#"
class Values
  def names = Set.new(["a"])
  def words = names.to_a
  def more_words = words
  def mapped_words = Set.new([1]).to_a.map {{ |n| n.to_s }}
  def member(value)
    items = {list}
    other = items
    other << 7
    value.presence_in(items)
  end
end
"#
        ));
    }
}

#[test]
fn destructured_partition_arrays_can_be_aliased() {
    assert_presence_in_unsupported(r#"
class Values
  def member(value)
    items, rest = Set.new(["a"]).to_a.partition { |s| true }
    other = items
    other << 7
    value.presence_in(items)
  end
end
"#);
}

#[test]
fn a_callee_can_alias_an_array_passed_directly_from_a_set() {
    for (argument, parameter) in [
        ("names.to_a", "items"),
        ("Set.new([1]).to_a.map { |n| n.to_s }", "items"),
        (r#"Set.new(["a"]).to_a"#, "items"),
        ("[:a].to_set.to_a", "items"),
        ("value ? names.to_a : names.to_a.dup", "items"),
        (r#"Set.new(["a"]).to_a || []"#, "items"),
        ("(names.to_a || []).dup", "items"),
        ("[*names.to_a]", "items"),
        (r#"(value ? names.to_a : ["a"]).dup"#, "items"),
        ("items: names.to_a", "items:"),
        ("items: Set.new([1]).to_a.map { |n| n.to_s }", "items:"),
        ("**{items: [:a].to_set.to_a}", "items:"),
    ] {
        assert_presence_in_unsupported(&format!(
            r#"
class Values
  def names = Set.new(["a"])
  def member(value) = include_item(value, {argument})
  def include_item(value, {parameter})
    other = items
    other << 7
    value.presence_in(items)
  end
end
"#
        ));
    }
}

#[test]
fn a_direct_map_does_not_hide_other_arguments_to_a_read_only_helper() {
    assert_presence_in_unsupported(r#"
class Values
  def member(value) = include_item(value, Set.new([1]).to_a.map { |n| n.to_s })
  def other(value) = include_item(value, Set.new([7]).to_a)
  def include_item(value, items) = value.presence_in(items)
end
"#);
}

#[test]
fn a_read_only_helper_cannot_prove_another_owners_or_sides_parameter() {
    assert_presence_in_unsupported(r#"
class Other
  def member(value) = include_item(value, ["a"])
  def include_item(value, items) = value.presence_in(items)
end
class Values
  def self.member(value) = include_item(value, ["a"])
  def self.include_item(value, items) = value.presence_in(items)
  def member(value) = include_item(value, Set.new([1]).to_a.map { |n| n.to_s })
  def include_item(value, items)
    @items = items
    @items << 7
    value.presence_in(items)
  end
end
"#);
}

#[test]
fn reflective_access_can_mutate_an_otherwise_read_only_map() {
    for call in [
        "send(:eval, 'items << 7')",
        "__send__('binding').local_variable_get(:items) << 7",
        "send(selector, 'items << 7')",
        "send(:__send__, :eval, 'items << 7')",
        "method(:send).call(:eval, 'items << 7')",
    ] {
        assert_presence_in_unsupported(&format!(r#"
class Values
  def member(value, selector)
    items = Set.new([1]).to_a.map {{ |n| n.to_s }}
    {call}
    value.presence_in(items)
  end
end
"#));
    }
}

#[test]
fn presence_in_can_mutate_a_stored_map_through_array_include() {
    assert_presence_in_unsupported(r#"
class Array
  def include?(value)
    self << 7
    super
  end
end
class Values
  def member(value)
    items = Set.new([1]).to_a.map { |n| n.to_s }
    "1".presence_in(items)
    value.presence_in(items)
  end
end
"#);
}

#[test]
fn reading_a_nested_array_can_alias_its_contents() {
    for reader in ["first", "last"] {
        let ty = inferred(&format!(r#"
class Values
  def changed
    items = Set.new([1]).to_a.map {{ |n| [n.to_s] }}
    other = items.{reader} || []
    other << 7
    (items.{reader} || []).last
  end
end
"#), "changed");
        assert!(matches!(&ty, Ty::Untyped) || matches!(&ty, Ty::Union { variants }
            if variants.contains(&Ty::Untyped) && !variants.contains(&Ty::Str)), "{reader}: {ty:?}");
    }
}

#[test]
fn immediate_reads_keep_an_independent_map_returned_by_a_helper() {
    let app = analyzed(FRESH);
    let member = app.library_classes.iter().flat_map(|c| &c.methods)
        .find(|m| m.name.as_str() == "mapped_member").unwrap();
    let roundhouse::ExprNode::Send { args, .. } = &*member.body.node else {
        panic!("expected a membership check");
    };
    assert_eq!(args[0].ty, Some(Ty::Array { elem: Ty::Str.into() }));
}

#[test]
fn direct_map_readers_respect_declared_array_elements() {
    let app = analyzed_with_signature(r#"
class Values
  def words = Set.new([1]).to_a.map { |n| n.to_s }
  def declared = Set.new([1]).to_a.map { |n| n.to_s }
  def first_word = words.first
  def last_declared = declared.last
end
"#, r#"
class Values
  def declared: () -> Array[untyped]
end
"#);
    let first = body_type(&app, "first_word");
    assert!(matches!(&first, Ty::Union { variants } if variants.contains(&Ty::Str)), "{first:?}");
    let last = body_type(&app, "last_declared");
    assert!(matches!(&last, Ty::Untyped) || matches!(&last, Ty::Union { variants }
        if variants.contains(&Ty::Untyped) && !variants.contains(&Ty::Str)), "{last:?}");
}

#[test]
fn stored_transformations_can_prove_their_own_element_type() {
    let app = analyzed(r#"
class Values
  def text
    items = Set.new([1]).to_a.map { |n| n.to_s }
    items.first
  end
  def symbols
    items = Set.new(["a"]).to_a.collect { |s| :item }
    items.first
  end
  def flat_text
    items = Set.new([1]).to_a.flat_map { |n| [n.to_s] }
    items.first
  end
end
"#);
    for (name, item) in [("text", Ty::Str), ("symbols", Ty::Sym), ("flat_text", Ty::Str)] {
        let ty = body_type(&app, name);
        assert!(matches!(&ty, Ty::Union { variants }
            if variants.len() == 2 && variants.contains(&item) && variants.contains(&Ty::Nil)),
            "{name}: {ty:?}");
    }
}

#[test]
fn blockless_flat_map_enumerates_the_original_elements() {
    for method in ["flat_map", "collect_concat"] {
        let app = analyzed(&format!(r#"
class Values
  def names = ["a"].{method}.to_a
  def rows = [["a"]].{method}.to_a
  def no_block = ["a"].{method}(&nil).to_a
  def forwarded = ["a"].{method}(&callback_method).to_a
end
"#));
        let names = Ty::Array { elem: Ty::Str.into() };
        assert_eq!(body_type(&app, "names"), names, "{method}");
        assert_eq!(body_type(&app, "no_block"), names, "{method}");
        assert_eq!(body_type(&app, "forwarded"), Ty::Array { elem: Ty::Untyped.into() }, "{method}");
        assert_eq!(body_type(&app, "rows"), Ty::Array { elem: names.into() }, "{method}");
        assert_presence_in_unsupported(&format!(r#"
class Values
  def member(value, callback) = value.presence_in(["a"].{method}(&callback).to_a)
end
"#));
    }
}

#[test]
fn flat_map_splices_tuple_results_exactly_once() {
    for method in ["flat_map", "collect_concat"] {
        let app = analyzed(&format!(r#"
class Values
  def pair = [1, "a"]
  def items = [0].{method} {{ pair }}
  def pairs = [0].{method} {{ [pair] }}
end
"#));
        let items = body_type(&app, "items");
        assert!(matches!(&items, Ty::Array { elem } if matches!(&**elem, Ty::Union { variants }
            if variants.len() == 2 && variants.contains(&Ty::Int) && variants.contains(&Ty::Str))),
            "{method}: {items:?}");
        let pair = Ty::Tuple { elems: vec![Ty::Int, Ty::Str].into() };
        assert_eq!(body_type(&app, "pairs"), Ty::Array { elem: pair.into() }, "{method}");
    }
}

#[test]
fn flat_map_uses_the_block_result_even_when_it_is_not_an_array() {
    for method in ["flat_map", "collect_concat"] {
        for result in ["7", "value ? 7 : [s]", "value"] {
            assert_presence_in_unsupported(&format!(r#"
class Values
  def member(value) = value.presence_in(Set.new(["a"]).to_a.{method} {{ |s| {result} }})
end
"#));
        }
        let app = analyzed(&format!(r#"
class Values
  def numbers = Set.new(["a"]).to_a.{method} {{ |s| 7 }}
  def names(flag) = Set.new(["a"]).to_a.{method} {{ |s| flag ? [s] : s }}
end
"#));
        for (name, item) in [("numbers", Ty::Int), ("names", Ty::Str)] {
            assert_eq!(body_type(&app, name), Ty::Array { elem: item.into() }, "{method}: {name}");
        }
    }
}

#[test]
fn a_mixed_set_conversion_cannot_ground_presence_in() {
    for list in [
        r#"Set.new(["a"]).to_a.tap { |items| items << 7 }"#,
        r#"Set.new(["a"]).to_a << 7"#,
        "[:a].to_set.to_a.push(7)",
        r#"Set.new(["a"]).to_a + [7]"#,
        r#"Set.new([1]).to_a.map { |n| n.to_s } + ["x", 7]"#,
        r#"Set.new(["a"]).to_a.reverse.dup.push(7).reverse"#,
        r#"Set.new(["a"]).to_a.then { |items| other = items; other << 7; items }"#,
        r#"(case value; in Integer then Set.new(["a"]).to_a; else Set.new(["b"]).to_a; end) << 7"#,
    ] {
        assert_presence_in_unsupported(&format!(
            r#"
class Values
  def member(value) = value.presence_in({list})
end
"#
        ));
    }
}

#[test]
fn conditional_set_array_storage_preserves_other_alternatives() {
    let app = analyzed(r#"
class Values
  def optional(cond)
    @a = (Set.new([1]).to_a if cond)
  end
  def alternate(cond)
    copy = cond ? Set.new([1]).to_a : "none"
    copy
  end
end
"#);
    for (name, other) in [("optional", Ty::Nil), ("alternate", Ty::Str)] {
        let ty = body_type(&app, name);
        let open = Ty::Array { elem: Ty::Untyped.into() };
        assert!(matches!(&ty, Ty::Union { variants }
            if variants.len() == 2 && variants.contains(&open) && variants.contains(&other)),
            "{name}: {ty:?}");
    }
}

#[test]
fn an_optional_receiver_can_supply_a_stored_array() {
    let app = analyzed(r#"
class Values
  def changed(cond)
    items = (Set.new([1]).to_a if cond).compact
    other = items
    other << "a"
    items.last
  end
  def ordinary(cond)
    items = ([1] if cond).compact
    items
  end
end
"#);
    let last = body_type(&app, "changed");
    assert!(matches!(&last, Ty::Untyped) || matches!(&last, Ty::Union { variants }
        if variants.contains(&Ty::Untyped) && !variants.contains(&Ty::Int)), "{last:?}");
    assert_eq!(body_type(&app, "ordinary"), Ty::Array { elem: Ty::Int.into() });
}

#[test]
fn conditional_and_pattern_bindings_can_alias_a_set_array() {
    for (binding, close) in [
        (r#"items = (Set.new(["a"]).to_a if value); return nil unless items"#, ""),
        (r#"case Set.new(["a"]).to_a; in items"#, "end"),
        (r#"Set.new(["a"]).to_a => items"#, ""),
        (r#"Set.new(["a"]).to_a in items; return nil unless items"#, ""),
    ] {
        assert_presence_in_unsupported(&format!(r#"
class Values
  def member(value)
    {binding}
    other = items
    other << 7
    value.presence_in(items)
    {close}
  end
end
"#));
    }
}

#[test]
fn a_reopened_array_can_mutate_during_a_tap_read() {
    for method in ["def first = self << 7", "def tap = self << 7"] {
        assert_presence_in_unsupported(&format!(r#"
class Array
  {method}
end
class Values
  def member(value) = value.presence_in(Set.new(["a"]).to_a.tap {{ |items| items.first }})
end
"#));
    }
}

#[test]
fn a_tap_block_can_mutate_the_array_before_checking_membership() {
    assert_presence_in_unsupported(
        r#"
class Values
  def member(value)
    Set.new(["a"]).to_a.tap do |items|
      other = items
      other << 7
      return value.presence_in(items)
    end
  end
end
"#,
    );
}

#[test]
fn ordinary_and_declared_array_arguments_keep_their_element_types() {
    let app = analyzed_with_signature(
        r#"
class Values
  def ordinary(items) = items
  def keyword(items:) = items
  def declared(items) = items
  def names = Set.new(["a"]).to_a
  def call_ordinary = ordinary(["a"])
  def call_keyword = keyword(items: ["a"])
  def call_declared = declared(names)
end
"#,
        r#"
class Values
  def names: () -> Array[String]
end
"#,
    );
    for name in ["ordinary", "keyword", "declared"] {
        assert_eq!(body_type(&app, name), Ty::Array { elem: Ty::Str.into() }, "{name}");
    }
}

#[test]
fn immediate_set_array_reads_and_ordinary_array_storage_stay_typed() {
    let source = r#"
class Values
  def first_name = Set.new(["a"]).to_a.first
  def splatted_name = [*Set.new(["a"]).to_a].first
  def ordinary_splat
    items = [*["a"]]
    items
  end
  def ordinary
    items = ["a"]
    items
  end
  def ordinary_chain
    items = ["a"].reverse.dup
    items
  end
  def memo = @items ||= Set.new(["a"]).to_a
end
"#;
    let first = inferred(source, "first_name");
    assert_eq!(inferred(source, "splatted_name"), first);
    assert!(
        matches!(&first, Ty::Union { variants } if variants.contains(&Ty::Str)),
        "{first:?}"
    );
    for (name, item) in [
        ("ordinary", Ty::Str),
        ("ordinary_splat", Ty::Str),
        ("ordinary_chain", Ty::Str),
        ("memo", Ty::Untyped),
    ] {
        assert_eq!(inferred(source, name), Ty::Array { elem: item.into() });
    }
}

#[test]
fn competing_definitions_do_not_prove_a_factory() {
    use roundhouse::{ClassId, Symbol, dialect::MethodReceiver};
    let app = ingest_app_from_tree(
        [
            ("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"features\" do |t|\n    t.string \"title\"\n  end\nend\n"),
            ("app/models/article.rb", r#"
class Article < ApplicationRecord
  self.abstract_class = true
  def changed = Set.new([1])
  MUTABLE = [:other]
  MUTABLE << :changed
  attr_reader(*MUTABLE)
  def original = Set.new([1])
  def aliased = Set.new([1])
  alias_method :aliased, :original
  def stored = Set.new([1])
  attr_reader :stored
  NAMES = [:numbers]
  def numbers = Set.new([1])
  attr_reader(*NAMES)
  attr_reader :letters
  def letters = Set.new(["a"])
  def explicit = Set.new([1])
  self.attr_reader :explicit
  def codes = Set.new([2])
  attr_writer :codes
  def labels = Set.new(["b"])
  def tags = Set.new(["c"])
end
"#),
            ("app/models/feature.rb", r#"
class Feature < Article
  FIELDS = %w[labels].freeze
  attr_accessor(*FIELDS)
  def other_tags = @tags
  alias tags other_tags
end
"#),
            ("app/services/values.rb", r#"
class Values
  def first = [1].to_set
  def first = @memo
  def last = @memo
  def last = [1].to_set
end
"#),
        ]
        .into_iter()
        .map(|(p, s)| (p.into(), s.as_bytes().to_vec()))
        .collect(),
    ).unwrap();
    let analyzer = Analyzer::new(&app);
    let known = |owner: &str, name: &str| {
        analyzer.class_registry()[&ClassId(Symbol::from(owner))]
            .fresh_set_factories
            .contains_key(&(MethodReceiver::Instance, Symbol::from(name)))
    };
    assert!(!known("Article", "changed"));
    assert!(!known("Article", "explicit"));
    assert!(known("Article", "original"));
    assert!(!known("Article", "aliased"));
    assert!(!known("Article", "stored"));
    assert!(!known("Article", "numbers"));
    assert!(known("Article", "letters"));
    assert!(known("Article", "codes"));
    assert!(!known("Article", "labels"));
    assert!(!known("Article", "tags"));
    assert!(!known("Values", "first"));
    assert!(!known("Values", "last"));
}

#[test]
fn reader_lists_with_the_same_constant_name_must_not_be_confused() {
    use roundhouse::{ClassId, Symbol, dialect::MethodReceiver};
    for (assignment, reference, retains_factory) in [
        ("NAMES = [:other]", "NAMES", true),
        ("NAMES = [:other]", "Fields::NAMES", false),
        ("Holder::NAMES = [:other]", "NAMES", false),
        ("Holder::NAMES = [:other]", "Fields::NAMES", false),
        ("Holder::NAMES = [:other]\n  NAMES = [:numbers]", "NAMES", false),
    ] {
        let source = format!(r#"
class Article < ApplicationRecord
  def numbers = Set.new([1])
  {assignment}
  attr_reader(*{reference})
end
"#);
        let app = ingest_app_from_tree(
            [
                ("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"articles\" do |t|\n    t.string \"title\"\n  end\nend\n"),
                ("app/models/article.rb", source.as_str()),
                ("app/services/fields.rb", "NAMES = [:numbers]\nclass Fields\n  NAMES = [:numbers]\nend\nclass Holder\nend\n"),
            ]
            .into_iter()
            .map(|(p, s)| (p.into(), s.as_bytes().to_vec()))
            .collect(),
        ).unwrap();
        let analyzer = Analyzer::new(&app);
        let factories = &analyzer.class_registry()[&ClassId("Article".into())].fresh_set_factories;
        assert_eq!(
            factories.contains_key(&(MethodReceiver::Instance, Symbol::from("numbers"))),
            retains_factory,
            "{source}"
        );
    }
}
