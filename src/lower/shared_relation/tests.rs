use super::*;
use crate::emit::rust::emit_prepared_relation;

#[test]
fn renaming_ruby_locals_preserves_the_compiled_read() {
    // Keep the sidecar unchanged. RBS arguments bind by position.
    let mut ruby = SOURCE.to_owned();
    let expected = emit_prepared_relation(prepare().unwrap()).unwrap();
    for (method, old, new) in [
        ("initialize(model", "scoped", "inherit_scope"),
        ("initialize(model", "names", "subtypes"),
        ("initialize(model", "scope", "current"),
        ("add_condition(", "empty_in", "always_false"),
        ("add_condition(", "condition", "predicate"),
        ("add_condition(", "negate", "negative"),
        ("where_args!(", "condition", "predicate"),
        ("substitute_binds(", "first", "head_bind"),
        ("substitute_binds(", "args", "binds"),
        ("substitute_binds(", "value", "item"),
        ("bound_text(", "value", "item"),
        ("from_source", "src", "origin"),
        ("load_records", "owner", "parent_record"),
        ("load_records", "name", "inverse"),
        ("copy_cols_list(", "x", "column_list"),
    ] {
        let start = ruby.find(&format!("    def {method}")).unwrap();
        let end = start + ruby[start..].find("\n    end").unwrap();
        let pattern = regex::Regex::new(&format!(r"\b{old}\b")).unwrap();
        let renamed = pattern.replace_all(&ruby[start..end], new).into_owned();
        assert_ne!(renamed, ruby[start..end]);
        ruby.replace_range(start..end, &renamed);
    }
    let mut emitted = emit_prepared_relation(prepare_source(&ruby).unwrap()).unwrap();
    // Renaming surviving Rust bindings is the only permitted difference.
    for (old, new) in [
        ("empty_in", "always_false"),
        ("condition", "predicate"),
        ("negate", "negative"),
        ("args", "binds"),
        ("value", "item"),
        ("x", "column_list"),
    ] {
        let re = regex::Regex::new(&format!(r"\b{new}\b")).unwrap();
        emitted = re.replace_all(&emitted, old).into_owned();
    }
    assert_eq!(emitted, expected);
}

#[test]
fn changed_read_assumptions_fail_during_lowering() {
    for (old, new, error) in [
        ("@readonly = false", "@readonly = true", "initialize"),
        ("@includes = []", "@includes = [1]", "_start_lists"),
        ("def load_records\n", "def load_records\n      @null = true\n", "load_records"),
        ("def load_records\n", "def load_records\n      @includes << :posts\n", "includes"),
        ("names = @model._sti_type_names", "names = @model._different_names", "initialize"),
        ("scope = scoped ?", "scope = unknown_flag ?", "initialize"),
        ("first = args[0]", "first = user_input", "substitute_binds"),
        ("first = args[0]", "args[0] = {}\n      first = args[0]", "read-only"),
        ("first = args[0]", "args << {}\n      first = args[0]", "read-only"),
    ] {
        let changed = SOURCE.replacen(old, new, 1);
        assert_ne!(changed, SOURCE);
        let err = prepare_source(&changed).unwrap_err();
        assert!(err.contains(error), "{old}: {err}");
    }
}

#[test]
fn specialization_keeps_effects_live_values_and_unrelated_branches() {
    let source = b"class Probe
  def touch; true; end
  def guard; touch && false; end
  def tail; touch; nil; end
  def store; names = touch; nil; end
  def reuse(scoped, empty_in, names, owner, src)
    touch if scoped
    touch if empty_in
    touch if names.empty?
    touch unless owner.nil?
    touch if src.nil?
    nil
  end
  def keep(args); first = args[0]; first; end
end";
    let sig = "class Probe
  def touch: () -> bool
  def guard: () -> bool
  def tail: () -> nil
  def store: () -> nil
  def reuse: (bool a, bool b, Array[String] c, String? d, String? e) -> nil
  def keep: (Array[Integer] items) -> Integer?
end";
    let mut classes = parse_library_with_rbs(source, sig, "probe.rb").unwrap();
    for method in classes[0].methods_mut() {
        let original = method.body.clone();
        specialize(method).unwrap();
        assert_eq!(method.body, original, "{}", method.name);
    }
}

#[test]
fn an_assignment_or_control_flow_can_invalidate_a_fact() {
    for code in [
        "flag = input",
        "flag = input if input",
        "flag ||= input",
        "[input].each { |item| flag = item }",
        "while input; flag = input; end",
    ] {
        let ruby =
            format!("class Probe\n  def check(input); flag = false; {code}; return 7 if flag; 3; end\nend");
        let mut classes = parse_library_with_rbs(
            ruby.as_bytes(),
            "class Probe\n  def check: (bool input) -> Integer\nend",
            "probe.rb",
        )
        .unwrap();
        let method = classes[0].methods_mut().next().unwrap();
        specialize(method).unwrap();
        let mut kept = false;
        visit(&method.body, &mut |e| kept |= matches!(&*e.node, N::Return { .. }));
        assert!(kept, "{code}");
    }
}

#[test]
fn reusing_a_probe_name_does_not_remove_a_later_guard() {
    let source = SOURCE.replacen("where!(type: names) unless names.empty?",
        "where!(type: names) unless names.empty?\n      names = @table\n      @limit = 1 unless names.empty?", 1);
    let relation = prepare_source(&source).unwrap();
    let init = relation.methods().find(|m| m.name.as_str() == "initialize").unwrap();
    let mut guards = 0;
    visit(&init.body, &mut |e| {
        if matches!(&*e.node, N::Send { method, .. } if method.as_str() == "empty?") {
            guards += 1;
        }
    });
    assert_eq!(guards, 1);
}

#[test]
fn scalar_read_uses_the_hash_and_not_bodies_after_renaming() {
    let mut relation = prepare().unwrap();
    let renamed = SOURCE.replace("condition, args, negate", "filter, args, negate");
    let start = renamed.find("    def add_condition(filter,").unwrap();
    let end = start + renamed[start..].find("\n    end").unwrap();
    let mut changed = renamed.clone();
    let pattern = regex::Regex::new(r"\bcondition\b").unwrap();
    changed.replace_range(start..end, &pattern.replace_all(&renamed[start..end], "filter"));
    hash::extend(&mut relation, &changed).unwrap();
    let rust = emit_prepared_relation(relation).unwrap();
    assert!(rust.contains("self.hash_conditions(filter"));
    assert!(rust.contains("rel.add_hash_condition("));
}

#[test]
fn scalar_read_rejects_a_reassigned_input() {
    let source = SOURCE.replacen(
        "def not(condition = nil, *args)\n",
        "def not(condition = nil, *args)\n      condition = nil\n",
        1,
    );
    let error = hash::extend(&mut prepare().unwrap(), &source).unwrap_err();
    assert!(error.contains("reassigned predicate input"), "{error}");
}

#[test]
fn write_symbol_lookup_requires_a_string_at_the_lookup_site() {
    for assignment in ["lock = nil", "lock = nil if @null"] {
        let changed = SOURCE.replacen(
            "lock = @model._lock_column\n        unless lock",
            &format!("lock = @model._lock_column\n        {assignment}\n        unless lock"),
            1,
        );
        assert_ne!(SOURCE, changed);
        let err = prepare_library(&changed, Contract::Write).unwrap_err();
        assert!(err.contains("unproven symbol lookup"), "{err}");
    }
}
