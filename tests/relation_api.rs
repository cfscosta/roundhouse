//! Exercise the binding independently of a target, SQL optimization or a database.
use roundhouse::{
    ClassId, Ty,
    expr::{Expr, ExprNode as N},
    lower::relation_api::{Form, RelationApi},
    rbs::print_ty,
    runtime_src::parse_library_with_rbs,
};

const READS: &str = include_str!("../runtime/contracts/active_record.rbs");

fn call(body: &str) -> Expr {
    let source = format!("class Feed\n  def read(rows, key); {body}; end\nend");
    let rbs = "class Feed\n  def read: (ActiveRecord::Relation[Article] rows, Integer key) -> untyped\nend";
    let classes = parse_library_with_rbs(source.as_bytes(), rbs, "feed.rb").unwrap();
    let expr = classes[0].methods().next().unwrap().body.clone();
    assert!(matches!(&*expr.node, N::Send { .. } | N::BoolOp { .. }), "{body}: {expr:?}");
    expr
}

#[test]
fn binds_each_link_using_the_declared_result_for_the_model() {
    let api = RelationApi::parse(READS).unwrap();
    let chain = call("rows.where(active: true).where.not(id: key).first");
    let article = ClassId("Article".into());
    let first = api.bind(&chain, &article).unwrap();
    assert_eq!(first.name.as_str(), "first");
    assert_eq!(first.form, Form::NoArgs);
    assert_eq!(print_ty(&first.result), "Article?");
    let except = api.bind(first.receiver, &article).unwrap();
    assert_eq!(except.message.as_str(), "not");
    assert_eq!(except.name.as_str(), "where_not");
    assert_eq!(except.form, Form::Map);
    assert_eq!(print_ty(&except.result), "ActiveRecord::Relation[Article]");
    let filter = api.bind(except.receiver, &article).unwrap();
    assert_eq!(filter.name.as_str(), "where");
    assert_eq!(filter.form, Form::Map);
    assert!(matches!(&*filter.receiver.node, N::Var { name, .. } if name.as_str() == "rows"));
    assert_eq!(print_ty(&filter.result), "ActiveRecord::Relation[Article]");
    let named = call(r#"rows.where("id" => key)"#);
    assert_eq!(api.bind(&named, &article).unwrap().form, Form::Map);
    let all = call("rows.to_a");
    for name in ["Article", "Comment"] {
        let read = api.bind(&all, &ClassId(name.into())).unwrap();
        assert_eq!(print_ty(&read.result), format!("Array[{name}]"));
    }
}

#[test]
fn selects_a_separate_call_form_for_sql() {
    let api = RelationApi::parse(READS).unwrap();
    for ruby in [
        r#"rows.where("id = 4")"#,
        r#"rows.where("id = ?", key)"#,
        r#"rows.where("id BETWEEN ? AND ?", 1, key)"#,
        r#"rows.where("id BETWEEN ? AND ?", key, "2")"#,
        r#"rows.where("id = ?", "1")"#,
    ] {
        let expr = call(ruby);
        let bound = api.bind(&expr, &ClassId("Article".into())).unwrap();
        assert_eq!(bound.name.as_str(), "where_sql");
        assert_eq!(bound.message.as_str(), "where");
        assert_eq!(bound.form, Form::Bound);
        assert_eq!(print_ty(&bound.result), "ActiveRecord::Relation[Article]");
    }
}

#[test]
fn new_names_and_dotted_paths_come_from_the_contract() {
    let custom = READS
        .replace("def first:", "def earliest:")
        .replace("where.not map", "filter.except map")
        .replace("def not:", "def except:")
        .replace("where_sql bound", "by_sql bound");
    let api = RelationApi::parse(&custom).unwrap();
    let article = ClassId("Article".into());
    let expr = call(r#"rows.where("id = ?", key).filter.except(id: 1).earliest"#);
    let read = api.bind(&expr, &article).unwrap();
    assert_eq!(print_ty(&read.result), "Article?");
    let exclude = api.bind(read.receiver, &article).unwrap();
    assert_eq!(exclude.name.as_str(), "filter_except");
    assert_eq!(api.bind(exclude.receiver, &article).unwrap().name.as_str(), "by_sql");
    assert!(api.bind(&call("rows.first"), &article).is_none());
}

#[test]
fn no_binding_for_helpers_wrong_shapes_or_nonempty_markers() {
    let api = RelationApi::parse(READS).unwrap();
    for ruby in [
        "rows.model",
        "rows.klass",
        "rows.first(2)",
        "rows.to_a { 1 }",
        "rows.where",
        "rows.where({})",
        "rows.where(key)",
        "rows.where(1 => 2)",
        "rows.where(key => 1)",
        "rows.where(id: 1, **key)",
        "rows.where(**key)",
        "rows.first(&key)",
        "rows&.first",
        "rows.where&.not(id: 1)",
        r#"rows.where("id = #{key}")"#,
        r#"rows.where("id = ?", key) { 1 }"#,
        "rows.or",
        "rows.or(key)",
        "rows.minimum(:id)",
        "rows.sum_integer(:id)",
        "rows.or(rows, rows)",
        "rows.or(rows) { 1 }",
        "rows.order(:id, key)",
        "rows.order(id: :sideways)",
        "rows.order(id: :asc, title: :bad)",
        "rows.order({})",
        "rows.reorder(:id, :title, key)",
        "rows.order(key)",
        "rows.limit(:id)",
        "rows.offset(nil)",
        "rows.count(:id)",
        "rows.count { true }",
        "rows.exists?(1)",
        "rows.find_by({})",
        r#"rows.find_by("id" => key)"#,
        "rows.where(id: 1) { 2 }",
        r#"rows.where("id = ?", [1])"#,
        "rows.not(id: 1)",
        "rows.other.not(id: 1)",
        "rows.where(id: 1).not(id: 2)",
        "rows.where { 1 }.not(id: 2)",
        "rows.where.not(id: 1) { 2 }",
    ] {
        assert!(api.bind(&call(ruby), &ClassId("Article".into())).is_none(), "{ruby}");
    }
}

#[test]
fn incompatible_or_ambiguous_exports_are_rejected() {
    for decl in [
        "%a{roundhouse:public}\n def self.one: () -> M",
        "%a{roundhouse:public}\n def self?.one: () -> M",
        "%a{roundhouse:public}\n def one: [M] () -> M?",
        "%a{roundhouse:public}\n def one: () -> M | (Integer) -> M",
        "%a{roundhouse:public}\n def one: (Integer n) -> M",
        "%a{roundhouse:public}\n def one: () { () -> bool } -> M",
        "%a{roundhouse:public map}\n def by: (Integer n) -> M",
        "%a{roundhouse:public map}\n def by: (Hash[Integer, untyped]) -> M",
        "%a{roundhouse:call by_sql bound}\n def by: (String query) -> M",
        "%a{roundhouse:call by_sql bound}\n def by: (String query, *Integer args) -> M",
        "%a{roundhouse:public bad.path.not map}\n def not: (Hash[String | Symbol, untyped]) -> M",
        "%a{roundhouse:public}\n def one: () -> M\n def one: () -> Integer",
        "%a{roundhouse:public}\n %a{roundhouse:public}\n def one: () -> M",
        "%a{roundhouse:public zero}\n def one: () { () -> bool } -> M",
        "%a{roundhouse:public zero}\n def one: (Integer) -> M",
        "%a{roundhouse:public order}\n def one: (*Integer) -> M",
        "%a{roundhouse:public integer}\n def one: (String) -> M",
        "%a{roundhouse:public integer}\n def one: (n: Integer) -> M",
        "%a{roundhouse:public projection}\n def one: (*Integer) -> Array[untyped]",
        "%a{roundhouse:public projection}\n def one: (*(String | Symbol)) -> untyped",
        "%a{roundhouse:public relation}\n def one: (Relation) -> Relation[M]",
        "%a{roundhouse:public relation}\n def one: (?Relation[M]) -> Relation[M]",
        "%a{roundhouse:public relation}\n def one: (Relation[Article]) -> Relation[Article]",
        "%a{roundhouse:public relation}\n def one: (Relation[M]) -> M",
        "%a{roundhouse:public column}\n def one: (*String) -> Relation[M]",
        "%a{roundhouse:public column}\n def one: (*Symbol) -> Array[M]",
        "%a{roundhouse:public integer_column}\n def one: (String) -> Integer",
        "%a{roundhouse:public integer_column}\n def one: (*Symbol) -> Integer",
        "%a{roundhouse:public integer_column}\n def one: (Symbol) -> String",
        "%a{roundhouse:public unknown}\n def one: () -> M",
    ] {
        let source = format!("class ActiveRecord::Relation[M]\n {decl}\nend");
        assert!(RelationApi::parse(&source).is_err(), "{decl}");
    }
    assert!(
        RelationApi::parse(&READS.replace("Relation[M < Base]", "Relation[M < Base, U]")).is_err()
    );
    assert!(RelationApi::parse(&READS.replace("where_sql bound", "first bound")).is_err());
}

#[test]
fn read_shapes_preserve_the_model_until_a_terminal() {
    let api = RelationApi::parse(READS).unwrap();
    let article = ClassId("Article".into());
    for (ruby, ty) in [
        ("rows.order(:id, :title)", "ActiveRecord::Relation[Article]"),
        ("rows.reorder(id: :asc, title: :desc)", "ActiveRecord::Relation[Article]"),
        ("rows.none", "ActiveRecord::Relation[Article]"),
        ("rows.distinct", "ActiveRecord::Relation[Article]"),
        ("rows.order(:id)", "ActiveRecord::Relation[Article]"),
        ("rows.order(id: :desc)", "ActiveRecord::Relation[Article]"),
        ("rows.limit(key)", "ActiveRecord::Relation[Article]"),
        ("rows.offset(1)", "ActiveRecord::Relation[Article]"),
        ("rows.take", "Article?"),
        ("rows.second", "Article?"),
        ("rows.last", "Article?"),
        ("rows.find_by(id: key)", "Article?"),
        ("rows.count", "Integer"),
        ("rows.exists?", "bool"),
    ] {
        let expr = call(ruby);
        let bound = api.bind(&expr, &article).unwrap_or_else(|| panic!("{ruby}"));
        assert_eq!(print_ty(&bound.result), ty, "{ruby}");
    }
}

#[test]
fn bound_locals_must_be_scalar_on_every_branch() {
    let api = RelationApi::parse(READS).unwrap();
    let article = ClassId("Article".into());
    for (ty, accepted) in [
        (Ty::Union { variants: vec![Ty::Int, Ty::Str].into() }, true),
        (Ty::Union { variants: vec![Ty::Int, Ty::Nil].into() }, false),
        (Ty::Untyped, false),
        (Ty::Array { elem: Ty::Int.into() }, false),
    ] {
        for ruby in [r#"rows.where("id = ?", key)"#, r#"rows.having("COUNT(*) >= ?", key)"#] {
            let mut expr = call(ruby);
            let N::Send { args, .. } = &mut *expr.node else { unreachable!() };
            args[1].ty = Some(ty.clone());
            assert_eq!(api.bind(&expr, &article).is_some(), accepted, "{ruby}");
        }
    }
}

#[test]
fn update_contract_needs_a_required_map_and_affected_row_count() {
    for decl in [
        "def update_all: (Integer) -> Integer",
        "def update_all: (?Hash[Symbol, untyped]) -> Integer",
        "def update_all: (Hash[Symbol, untyped]) -> Relation[M]",
    ] {
        let source = format!(
            "class ActiveRecord::Relation[M]\n %a{{roundhouse:public update}}\n {decl}\nend"
        );
        assert!(RelationApi::parse(&source).is_err(), "{decl}");
    }
    let api = RelationApi::parse(READS).unwrap();
    // Without a model schema a literal key alone is insufficient.
    assert!(
        api.bind(
            &call("rows.update_all(lol: true)"),
            &ClassId("Article".into())
        )
        .is_none()
    );
}

#[test]
fn batches_require_the_optional_size_and_order_and_the_same_row_type() {
    for decl in [
        "(?of: String, ?order: Symbol) ?{ (Relation[M]) -> void } -> Relation[M]",
        "(?of: Integer, ?order: Symbol) ?{ (Integer) -> void } -> Relation[M]",
        "(?of: Integer, ?order: Symbol) ?{ (Relation[M]) -> void } -> Relation[Integer]",
        "(of: Integer, ?order: Symbol) ?{ (Relation[M]) -> void } -> Relation[M]",
    ] {
        let source = format!(
            "class ActiveRecord::Relation[M]\n %a{{roundhouse:public batch}}\n def in_batches: {decl}\nend"
        );
        assert!(RelationApi::parse(&source).is_err(), "{decl}");
    }
}

#[test]
fn create_terminal_uses_the_child_model_and_rejects_explicit_attributes_and_blocks() {
    let api = RelationApi::parse(READS).unwrap();
    let note = ClassId("Note".into());
    let expr = call("rows.first_or_create");
    let terminal = api.bind(&expr, &note).unwrap();
    assert_eq!(print_ty(&terminal.result), "Note");
    for method in ["rows.first_or_create(flagged: true)", "rows.first_or_create { |item| item }", "rows.first_or_create!"] {
        assert!(api.bind(&call(method), &note).is_none());
    }
}
