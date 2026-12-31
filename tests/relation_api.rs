//! Exercise the binding independently of a target, SQL optimization or a database.
use roundhouse::{
    ClassId,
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
        r#"rows.where("id BETWEEN ? AND ?", key, "2")"#,
        "rows.where(id: 1) { 2 }",
        r#"rows.where("id = ?", "1")"#,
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
        "%a{roundhouse:public bad.path.not map}\n def not: (Hash[String | Symbol, untyped]) -> M",
        "%a{roundhouse:public}\n def one: () -> M\n def one: () -> Integer",
        "%a{roundhouse:public}\n %a{roundhouse:public}\n def one: () -> M",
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
