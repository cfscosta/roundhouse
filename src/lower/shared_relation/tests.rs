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
fn copying_lists_must_preserve_empty_preloads() {
    for (old, new) in [
        ("def copy_symbol_list(xs)\n      out = []", "def copy_symbol_list(xs)\n      out = [:posts]"),
        ("@includes = copy_symbol_list(includes)", "@includes = copy_symbol_list(orders)"),
        ("          @includes,\n          @references,", "          @orders,\n          @references,"),
        ("@includes = copy_symbol_list(includes)", "@includes = copy_symbol_list(includes)\n      includes << :posts"),
        ("@includes = []", "@includes = [:posts]"),
        ("          @includes,\n          @references,", "          @includes,\n          @references,\n          @references,"),
        ("def or!(other)\n", "def or!(other)\n      @includes << :posts\n"),
    ] {
        let changed = SOURCE.replacen(old, new, 1);
        assert_ne!(changed, SOURCE, "{old}");
        let err = prepare_read(&changed, true).unwrap_err();
        assert!(err.contains("includes"), "{old}: {err}");
    }
}

#[test]
fn copied_fields_must_stay_initialized() {
    for (old, new) in [
        ("@shared_wheres = false", "@shared_wheres = nil"),
        ("@scope_attributes = {}", "@scope_attributes = nil"),
        ("@shared_wheres = true", "@shared_wheres = nil"),
        ("@scope_attributes = copy_scope_attributes(attrs)", "@scope_attributes = nil"),
        ("def _start_lists\n", "def _start_lists\n      return if @null\n"),
    ] {
        let changed = SOURCE.replacen(old, new, 1);
        assert_ne!(changed, SOURCE);
        assert!(prepare_read(&changed, true).is_err(), "{old}");
    }
}

#[test]
fn group_only_folds_symbol_guards_on_a_read_only_list() {
    for (old, new) in [
        ("def group_parts!(parts)\n", "def group_parts!(parts)\n      parts << \"x\"\n"),
        ("def group_parts!(parts)\n", "def group_parts!(parts)\n      parts = []\n"),
        ("parts.each do |p|\n        @groups", "parts.each do |p|\n        p = \"x\"\n        @groups"),
        ("@groups << (p.is_a?(Symbol)", "@groups << (p.is_a?(String)"),
        ("def group_parts!(parts)", "def group_parts!(*parts)"),
        ("def group_parts!(parts)", "def group_parts!(parts = [:id])"),
        ("p.is_a?(Symbol) ? group_column_sql(p.to_s) : p.to_s",
         "p.is_a?(Symbol) ? ->(p) { p.is_a?(Symbol) ? 1 : 0 } : nil"),
    ] {
        let changed = SOURCE.replacen(old, new, 1);
        assert_ne!(changed, SOURCE, "{old}");
        let err = prepare_read(&changed, true).unwrap_err();
        assert!(err.contains("group_parts!") && err.contains("is_a?"), "{err}");
    }
}

#[test]
fn a_symbol_aggregate_skips_the_string_guard_even_when_distinct() {
    // Exercise the right side even in a contract that fixes @distinct to false.
    let ruby = SOURCE.replacen("dist = @distinct && !(expr.is_a?(String)", "dist = !(expr.is_a?(String)", 1);
    assert_ne!(ruby, SOURCE);
    prepare_read(&ruby, true).unwrap();

    let other = ruby.replacen("dist = !(expr.is_a?(String)", "dist = !(expr.is_a?(Object)", 1);
    let error = prepare_read(&other, true).unwrap_err();
    assert!(error.contains("sum_sql") && error.contains("is_a?"), "{error}");
}

#[test]
fn aggregate_only_folds_a_required_symbol_argument() {
    for new in [
        "def sum_sql(expr = \"id\", function = \"SUM\")",
        "def sum_sql(expr, function = \"SUM\")\n      expr = \"id\"",
        "def sum_sql(expr, function = \"SUM\")\n      expr = \"id\" if @null",
    ] {
        let changed = SOURCE.replacen("def sum_sql(expr, function = \"SUM\")", new, 1);
        assert_ne!(changed, SOURCE);
        let err = prepare_read(&changed, true).unwrap_err();
        assert!(err.contains("sum_sql") && err.contains("is_a?"), "{err}");
    }
}

#[test]
fn the_private_reselection_preserves_the_full_row_read_contract() {
    for (old,new) in [
        ("@select_sql = nil", "@select_sql = \"id\""),
        ("def clear_ordering\n", "def clear_ordering\n      @select_sql = \"id\"\n"),
        ("@select_sql = format_select_specs(specs)", "@select_sql = specs.first"),
        ("@select_sql = format_select_specs(specs)", "@select_sql = format_select_specs(specs)\n      @select_sql = nil"),
    ] {
        let changed = SOURCE.replacen(old, new, 1);
        assert_ne!(changed, SOURCE, "{old}");
        assert!(prepare_read(&changed,true).unwrap_err().contains("select_sql"), "{old}");
    }
}

#[test]
fn integer_projections_require_the_original_column_and_guarded_cell() {
    for (old, new) in [
        ("raw = expr.to_s", "expr = :other\n      raw = expr.to_s"),
        ("raw = expr.to_s", "raw = function.to_s"),
        ("raw = expr.to_s", "raw = expr.to_s\n      raw = function if @null"),
        ("def extreme_cast_column(column)", "def extreme_cast_column(column = :id)"),
        ("@model.schema_columns.include?(column)\n        return grouped_extreme", "@model.schema_columns.include?(function)\n        return grouped_extreme"),
        ("return nil if rows.length == 0", "return nil if rows.length == 1"),
        ("return nil if rows.length == 0", "nil if rows.length == 0"),
        (r#"value = rows[0]["value"]"#, r#"value = rows[1]["value"]"#),
        (r#"raise ArgumentError, "The method .reselect() must contain arguments." if specs.empty?"#, "self.select_specs!(specs)"),
        ("scoped = reselect(projection)", "alternate = reselect(projection)"),
        ("scoped.clear_ordering\n      rows = ActiveRecord.adapter.select_rows(scoped.bound_sql)", "scoped.clear_ordering\n      rows = ActiveRecord.adapter.select_rows(bound_sql)"),
        ("cast_col.nil? ? value : cast_schema_value", "value.nil? ? value : cast_schema_value"),
        ("cast_schema_value(@model.decode_plucked(cast_col, value), cast_col)", "cast_schema_value(@model.decode_plucked(cast_col, value), raw)"),
        ("spawn.select_specs!(specs)", "self.select_specs!(specs)"),
        ("spawn.select_specs!(specs)", "spawn.select_specs!([])"),
        ("@select_sql = format_select_specs(specs)", "@select_sql = other.format_select_specs(specs)"),
        ("@select_sql = format_select_specs(specs)", "@select_sql = format_select_specs([])"),
        ("unload_records\n      @select_sql = format_select_specs(specs)", "spawn\n      @select_sql = format_select_specs(specs)"),
        ("def clear_ordering\n", "def clear_ordering\n      reselect(:id)\n"),
    ] {
        let changed = SOURCE.replacen(old, new, 1);
        assert_ne!(changed, SOURCE, "{old}");
        assert!(prepare_read(&changed, true).is_err(), "{new}");
    }
}

#[test]
fn subquery_projection_must_stay_on_a_fresh_relation() {
    for (old, new) in [
        ("spawn.append_select_specs!(specs)", "self.append_select_specs!(specs)"),
        ("spawn.append_select_specs!(specs)", "spawn.append_select_specs!([])"),
        ("joined = format_select_specs(specs)", "joined = other.format_select_specs(specs)"),
        ("joined = format_select_specs(specs)", "joined = format_select_specs([])"),
        ("def append_select_specs!(specs)", "def append_select_specs!(specs = [])"),
    ] {
        let start = SOURCE.find("    def select(*specs)").unwrap();
        let ruby = format!("{}{}", &SOURCE[..start], SOURCE[start..].replacen(old, new, 1));
        assert_ne!(ruby, SOURCE, "{old}");
        assert!(hash::extend(&mut prepare_read(SOURCE, true).unwrap(), &ruby).is_err(), "{new}");
    }
}
