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
raise unless values.after_mutation == [1, 2, "other"]
raise unless values.changed_numbers == [2, 1, "other"]
raise unless values.forwarded == [2, 1]
"#,
        )
        .assert_passes();
}

fn inferred(source: &str, name: &str) -> Ty {
    let mut app = ingest_app_from_tree(
        [
            ("db/schema.rb", "ActiveRecord::Schema.define do\nend\n"),
            ("app/services/values.rb", source),
        ]
        .into_iter()
        .map(|(p, s)| (p.into(), s.as_bytes().to_vec()))
        .collect(),
    )
    .unwrap();
    Analyzer::new(&app).analyze(&mut app);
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
end
"#;
    for name in ["list", "rooted"] {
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
fn competing_definitions_do_not_prove_a_factory() {
    use roundhouse::{ClassId, Symbol, dialect::MethodReceiver};
    let app = ingest_app_from_tree(
        [
            ("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"articles\" do |t|\n    t.string \"title\"\n  end\nend\n"),
            ("app/models/article.rb", r#"
class Article < ApplicationRecord
  def original = Set.new([1])
  def aliased = Set.new([1])
  alias_method :aliased, :original
  def stored = Set.new([1])
  attr_reader :stored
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
            .contains(&(MethodReceiver::Instance, Symbol::from(name)))
    };
    assert!(known("Article", "original"));
    assert!(!known("Article", "aliased"));
    assert!(!known("Article", "stored"));
    assert!(!known("Values", "first"));
    assert!(!known("Values", "last"));
}
