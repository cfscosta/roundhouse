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
