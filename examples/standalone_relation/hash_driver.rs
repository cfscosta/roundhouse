// Fixed-schema SQLite host for the scalar read. The query methods above
// this driver are emitted from the original Relation class.
use serde_json::{Value, json};
use std::collections::HashMap;

mod errors_ext {
    pub struct ArgumentError;
    pub fn raise_class(name: &str, message: String) -> ! {
        panic!("{name} {message}")
    }
    pub struct NotImplementedError;
    pub fn raise_msg<T>(_: T, message: String) -> ! {
        panic!("{message}")
    }
}

struct ActiveRecord;
impl ActiveRecord {
    fn adapter() -> Self {
        Self
    }
    fn escape_value(&self, value: impl Into<Value>) -> String {
        match value.into() {
            Value::String(s) => format!("'{}'", s.replace('\'', "''")),
            Value::Bool(v) => i64::from(v).to_string(),
            Value::Number(v) => v.as_i64().unwrap().to_string(),
            other => panic!("unexpected scalar {other}"),
        }
    }
    fn select_rows(&self, sql: impl Into<String>) -> Vec<HashMap<String, String>> {
        cells(sql.into()).into_iter().map(|n| HashMap::from([("n".into(), n)])).collect()
    }
    fn select_integer_rows(&self, sql: impl Into<String>) -> Vec<HashMap<String, Option<i64>>> {
        cells(sql.into()).into_iter().map(|n| HashMap::from([("value".into(), if n.is_empty() { None } else { Some(n.parse().unwrap()) })])).collect()
    }
    fn quote_column_name(&self, name: impl AsRef<str>) -> String {
        let name = name.as_ref();
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

#[derive(Clone, Default)]
pub struct ModelDescriptor<M> {
    hydrate: Option<fn(String) -> Vec<M>>,
    key: &'static str,
    preload: Option<fn(Vec<M>, Vec<String>) -> Vec<M>>,
    build: Option<fn(HashMap<String, Value>) -> M>,
    persist: Option<fn(M) -> M>,
}

impl<M> ModelDescriptor<M> {
    fn decode_plucked(&self, _name: impl AsRef<str>, value: Option<i64>) -> Option<i64> {
        value
    }
    // Same fixed-schema hook that generated Ruby models expose.
    fn _join_tail(&self, spec: impl AsRef<str>) -> Option<String> {
        let first = r#""notes" ON "notes"."entry_id" = "entries"."id""#;
        let second = r#""replies" ON "replies"."note_id" = "notes"."id""#;
        match spec.as_ref() {
            "notes" => Some(first.into()),
            "notes.replies" | "replies" => Some(format!("{first} INNER JOIN {second}")),
            _ => None,
        }
    }
    fn schema_columns(&self) -> Vec<String> {
        ["id", "title", "subtitle", "published", "rank", "order", "a.b"].map(String::from).to_vec()
    }
    fn primary_key(&self) -> String {
        self.key.into()
    }
    fn _table_sql(&self) -> String {
        "entries".into()
    }
    fn _columns_sql(&self) -> String {
        "id".into()
    }
    fn _hydrate_all(&self, sql: String) -> Vec<M> {
        (self.hydrate.unwrap())(sql)
    }
}

// Only the generated relation creates this opaque operand. No conversion
// from arbitrary strings or JSON can inject SQL into the predicate.
#[derive(Clone)]
pub struct Subquery(String);

impl Subquery {
    fn to_subquery_sql(&self) -> String { self.0.clone() }
}

impl<M: Clone> Relation<M> {
    fn select(&mut self, column: &str) -> Subquery {
        Subquery(self.select_symbols(vec![column.into()]).to_subquery_sql())
    }
}

fn read(sql: String) -> Vec<i64> {
    cells(sql).into_iter().map(|s| s.parse().unwrap()).collect()
}

fn cells(sql: String) -> Vec<String> {
    let out = std::process::Command::new("sqlite3")
        .args(["-cmd", "PRAGMA reverse_unordered_selects=ON", "entries.db", &sql])
        .output()
        .unwrap();
    assert!(out.status.success(), "{sql}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().lines().map(str::to_owned).collect()
}

fn main() {
    read("INSERT INTO entries VALUES (9, 'O''Hare', NULL, 1, 0)".into());
    let mut articles = Relation::new(ModelDescriptor { hydrate: Some(read), key: "id", ..Default::default() });
    let mut ranked = articles.filter_hash(HashMap::from([("rank".into(), json!(0))]), vec![]);
    let ids = ranked.select("id");
    let matches = HashMap::from([("id".into(), ids)]);
    assert_eq!(articles.filter_subquery(matches.clone(), vec![]).order_sql("id ASC").to_a(), [7, 9]);
    assert_eq!(articles.exclude_subquery(matches, vec![]).to_a(), [8]);
    assert_eq!(ranked.order_sql("id ASC").to_a(), [7, 9]);
    let id = articles.qualified_column_sql("id");
    // Two entries have rank zero. Distinct must survive the handoff and
    // further composition without affecting the original relation.
    let rank = articles.qualified_column_sql("rank");
    let order = articles.column_order("rank", "ASC");
    let mut unique = articles.distinct();
    assert_eq!(read(unique.order_sql(&order).pluck_projection_sql(vec![rank.clone()])), [0, 2]);
    assert_eq!(read(articles.order_sql(&order).pluck_projection_sql(vec![rank])), [0, 0, 2]);
    assert_eq!(unique.count(), 3);
    assert_eq!(unique.limit(2).count(), 2);
    assert!(unique.exists_pred());
    // Preserve duplicate parents, absent child keys, and join order.
    read("CREATE TABLE notes (id INTEGER PRIMARY KEY, entry_id INTEGER)".into());
    read("CREATE TABLE replies (id INTEGER PRIMARY KEY, note_id INTEGER)".into());
    read("INSERT INTO notes VALUES (10,7), (11,7), (12,8)".into());
    read("INSERT INTO replies VALUES (100,10), (101,10), (102,12)".into());
    let by_entry = articles.column_order("id", "ASC");
    let by_reply = articles.quote_qualified_ident("replies.id");
    let mut inner = articles.joins(vec!["notes".into()]).order_sql(&by_entry);
    let joined = |r: &Relation<i64>| read(r.pluck_projection_sql(vec![id.clone()]));
    assert_eq!(joined(&inner), [7, 7, 8]);
    let mut left = articles.left_outer_joins(vec!["notes".into()]).order_sql(&by_entry);
    assert_eq!(joined(&left), [7, 7, 8, 9]);
    // A repeated association takes the stronger join in either order.
    assert_eq!(joined(&left.joins(vec!["notes".into()])), [7, 7, 8]);
    assert_eq!(joined(&inner.left_joins(vec!["notes".into()])), [7, 7, 8]);
    assert_eq!(joined(&left), [7, 7, 8, 9]);
    assert_eq!(joined(&articles.where_missing("notes").order_sql(&by_entry)), [9]);
    assert_eq!(joined(&articles.where_associated("notes").order_sql(&by_entry)), [7, 7, 8]);
    let mut associated = left.where_associated("notes");
    assert_eq!(joined(&associated), [7, 7, 8]);
    // Unlike explicit joins, associated must retain the left join for OR.
    let unmatched = left.filter_hash(HashMap::from([("id".into(), json!(9))]), vec![]);
    assert_eq!(joined(&associated.or(unmatched)), [7, 7, 8, 9]);
    let key = |value| HashMap::from([("notes.id".into(), value)]);
    assert_eq!(joined(&left.filter_hash(key(json!(null)), vec![])), [9]);
    assert_eq!(joined(&left.filter_hash(key(json!(12)), vec![])), [8]);
    assert_eq!(joined(&left.exclude_hash(key(json!(null)), vec![])), [7, 7, 8]);
    assert_eq!(joined(&left), [7, 7, 8, 9]);
    let mut nested = articles.left_joins(vec!["notes.replies".into()]);
    assert_eq!(joined(&nested.joins(vec!["notes".into()]).order_sql(&by_entry)), [7, 7, 7, 8]);
    let rows = nested.order_sql(&by_entry).order_sql(&by_reply);
    assert_eq!(cells(rows.pluck_projection_sql(vec![id.clone(), by_reply])),
        ["7|", "7|100", "7|101", "8|102", "9|"]);
    let mut through = articles.joins(vec!["replies".into()]);
    assert_eq!(joined(&through.order_sql(&by_entry)), [7, 7, 8]);
    assert_eq!(joined(&through.joins(vec!["notes".into()]).order_sql(&by_entry)), [7, 7, 8]);
    assert_eq!(joined(&articles.order_sql(&by_entry)), [7, 8, 9]);

    let desc = articles.column_order("id", "DESC");
    let mut groups = articles.group(vec!["rank".into()]).order_sql(&articles.column_order("rank", "ASC"));
    let grouped = |r: &Relation<i64>| read(r.pluck_projection_sql(vec!["rank".into()]));
    let mut popular = groups.having("COUNT(*) >= ?", vec![json!(2)]);
    assert_eq!(grouped(&popular), [0]);
    assert_eq!(grouped(&groups.having("COUNT(*) >= ?", vec![json!(3)])), Vec::<i64>::new());
    assert_eq!(grouped(&groups.having("COUNT(*) >= ?", vec![json!(1)])), [0, 2]);
    assert_eq!(grouped(&groups), [0, 2]);
    assert_eq!(grouped(&popular.having("COUNT(*) < ?", vec![json!(2)])), Vec::<i64>::new());
    assert_eq!(grouped(&popular), [0]);
    assert_eq!(articles.minimum("rank"), Some(0));
    assert_eq!(articles.maximum("rank"), Some(2));
    let mut ranked_ids = articles.order_sql(&articles.column_order("id", "DESC"));
    assert_eq!(ranked_ids.minimum("id"), Some(7));
    assert_eq!(ranked_ids.maximum("id"), Some(9));
    assert_eq!(ranked_ids.to_a(), [9, 8, 7]);
    assert_eq!(articles.r#where("id = ?", vec![json!(222)]).minimum("id"), None);
    assert_eq!(articles.offset(1).maximum("id"), None);
    assert_eq!(articles.none().minimum("id"), None);
    assert_eq!(articles.sum_integer("rank"), 2);
    assert_eq!(articles.sum_integer("id"), 24);
    assert_eq!(articles.r#where("id = ?", vec![json!(222)]).sum_integer("id"), 0);
    assert_eq!(articles.limit(0).sum_integer("id"), 0);
    assert_eq!(articles.offset(1).sum_integer("id"), 0);
    assert_eq!(articles.none().sum_integer("id"), 0);
    assert_eq!(articles.count(), 3);
    assert!(groups.pluck_projection_sql(vec!["rank".into()]).contains(r#"GROUP BY "entries"."rank""#));
    let mut ranked = articles.order_sql(&articles.column_order("id", "ASC"));
    let mut replaced = ranked.reorder_sql(&desc);
    assert_eq!(read(replaced.pluck_projection_sql(vec![id.clone()])), [9, 8, 7]);
    assert_eq!(ranked.first(), Some(7));
    assert_eq!(replaced.first(), Some(9));
    let range = articles.bounds_sql(&id, Some("8".into()), None, false);
    assert_eq!(articles.r#where(&range, vec![]).order_sql(&desc).to_a(), [9, 8]);
    let range = articles.bounds_sql(&id, None, Some("8".into()), true);
    assert_eq!(articles.r#where(&range, vec![]).to_a(), [7]);
    let mut empty = articles.none();
    assert!(empty.null_relation_pred());
    assert_eq!(empty.count(), 0);
    assert!(!empty.exists_pred());
    assert!(empty.order_sql(&desc).to_a().is_empty());
    assert!(!articles.null_relation_pred());
    let filter = |pairs: &[(&str, Value)]| -> HashMap<String, Value> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    };
    let mut published = articles.filter_hash(filter(&[("published", json!(true))]), vec![]);
    assert_eq!(published.first(), Some(8));
    let mut one = published.exclude_hash(filter(&[("subtitle", Value::Null)]), vec![]);
    assert_eq!(one.first(), Some(8));
    assert_eq!(one.to_a(), [8]);
    let mut named = articles.filter_hash(filter(&[("title", json!("O'Hare"))]), vec![]);
    assert_eq!(named.first(), Some(9));
    let mut grouped =
        articles.exclude_hash(filter(&[("rank", json!(0)), ("published", json!(true))]), vec![]);
    let mut ids = grouped.to_a();
    ids.sort();
    assert_eq!(ids, [7, 8]);
    let missing = filter(&[("subtitle", Value::Null), ("published", json!(false))]);
    assert_eq!(articles.filter_hash(missing, vec![]).to_a(), [7]);
    // Lists use the same methods as scalar equality. Check both the
    // normal list and the nullable arm under positive and negated filters.
    let mut listed = articles.filter_hash(filter(&[("id", json!([8, 7, 7]))]), vec![]);
    let mut ids = listed.to_a();
    ids.sort();
    assert_eq!(ids, [7, 8]);
    let quoted = filter(&[("title", json!(["O'Hare", "absent"]))]);
    assert_eq!(articles.filter_hash(quoted, vec![]).to_a(), [9]);
    let nullable = filter(&[("subtitle", json!(["sub", null]))]);
    assert!(articles.exclude_hash(nullable.clone(), vec![]).to_a().is_empty());
    assert_eq!(articles.filter_hash(nullable, vec![]).to_a().len(), 3);
    let empty = filter(&[("id", json!([]))]);
    let mut no_ids = articles.filter_hash(empty.clone(), vec![]);
    assert!(no_ids.null_relation_pred());
    assert_eq!(no_ids.sum_integer("rank"), 0);
    assert!(no_ids.to_a().is_empty());
    assert!(!articles.exclude_hash(empty.clone(), vec![]).null_relation_pred());
    assert!(!articles.filter_hash(filter(&[("title", json!(""))]), vec![]).null_relation_pred());
    assert!(!articles.filter_hash(filter(&[("id", json!([7]))]), vec![]).null_relation_pred());
    assert!(articles.filter_hash(filter(&[("rank", json!(1)), ("id", json!([]))]), vec![]).null_relation_pred());
    assert_eq!(articles.exclude_hash(empty, vec![]).to_a().len(), 3);
    let mut ascending = articles.order_sql(&articles.key_order("ASC"));
    assert_eq!(ascending.second(), Some(8));
    assert_eq!(ascending.take(), Some(7));
    assert_eq!(ascending.last(), Some(9));
    assert_eq!(ascending.first(), Some(7));
    let mut window = ascending.offset(1).limit(1);
    assert_eq!(window.first(), Some(8));
    assert_eq!(window.second(), None);
    assert_eq!(ascending.limit(i64::MIN).second(), None);
    assert_eq!(ascending.limit(2).second(), Some(8));
    assert_eq!(window.last(), Some(8));
    assert_eq!(window.count(), 1);
    assert!(window.exists_pred());
    assert!(!ascending.limit(0).exists_pred());
    assert_eq!(ascending.offset(2).count(), 1);
    assert_eq!(ascending.limit(0).count(), 0);
    assert!(!ascending.offset(3).exists_pred());
    assert_eq!(ascending.count(), 3);
    assert_eq!(ascending.filter_hash(filter(&[("published", json!(true))]), vec![]).count(), 2);
    assert_eq!(ascending.count(), 3);
    assert_eq!(ascending.to_a(), [7, 8, 9]);
    assert_eq!(ascending.last(), Some(9));
    assert_eq!(ascending.second(), Some(8));
    assert!(
        articles.r#where("id <> ? AND title = ?", vec![json!(7), json!("O'Hare")]).exists_pred()
    );
    let mut ranked = articles.r#where("rank = ?", vec![json!(0)]);
    assert_eq!(ranked.exclude_hash(filter(&[("id", json!(7))]), vec![]).to_a(), [9]);
    assert_eq!(published.to_a().len(), 2);
    assert_eq!(articles.filter_hash(filter(&[("id", json!(13))]), vec![]).first(), None);

    let mut left = articles.filter_hash(filter(&[("published", json!(true))]), vec![]);
    let mut right = articles.filter_hash(filter(&[("id", json!(7))]), vec![]);
    let asc = articles.key_order("ASC");
    assert_eq!(left.order_sql(&asc).to_a(), [8, 9]);
    assert_eq!(right.first(), Some(7));
    // A cached relation must reload after OR. The other side stays reusable.
    assert_eq!(left.to_a().len(), 2);
    let mut both = left.or(right.clone());
    assert_eq!(both.r#where("rank = ?", vec![json!(0)]).order_sql(&asc).to_a(), [7, 9]);
    let mut missing = articles.filter_hash(filter(&[("subtitle", Value::Null)]), vec![]);
    assert_eq!(missing.or(right.clone()).order_sql(&asc).to_a(), [7, 9]);
    assert_eq!(articles.or(right.clone()).count(), 3);
    assert_eq!(right.or(articles.clone()).count(), 3);
    assert_eq!(articles.none().or(right.clone()).to_a(), [7]);
    assert_eq!(left.or(articles.none()).order_sql(&asc).to_a(), [8, 9]);
    assert_eq!(articles.none().or(articles.none()).count(), 0);
    assert_eq!(left.count(), 2);
    assert_eq!(right.count(), 1);
    assert_eq!(both.count(), 3);

    // The full Ruby body merges references and keeps only common creation seeds.
    let mut a = articles.spawn();
    let mut b = articles.spawn();
    a.references = vec!["a".into()];
    b.references = vec!["a".into(), "b".into()];
    a.scope_attributes = filter(&[("rank", json!(1)), ("title", json!("x"))]);
    b.scope_attributes = filter(&[("rank", json!(1)), ("title", json!("y"))]);
    let combined = a.or(b);
    assert_eq!(combined.references, ["a", "b"]);
    assert_eq!(a.references, ["a"]);
    assert_eq!(combined.scope_attributes, filter(&[("rank", json!(1))]));
    assert_eq!(a.scope_attributes.len(), 2);

    // A symbol can name a SQL keyword. Execute the grouped read so a
    // missing quote fails at SQLite's parser.
    read(r#"ALTER TABLE entries ADD COLUMN "order" INTEGER"#.into());
    read(r#"UPDATE entries SET "order" = rank"#.into());
    let by_order = articles.group(vec!["order".into()]).order_sql(&articles.column_order("order", "ASC"));
    let order = articles.qualified_column_sql("order");
    assert_eq!(read(by_order.pluck_projection_sql(vec![order.clone()])), [0, 2]);
    let qualified = articles.group(vec!["entries.order".into()]).order_sql(&articles.column_order("order", "ASC"));
    assert_eq!(read(qualified.pluck_projection_sql(vec![order])), [0, 2]);

    // A real column containing a dot wins over qualifier parsing.
    read(r#"ALTER TABLE entries ADD COLUMN "a.b" INTEGER"#.into());
    read(r#"UPDATE entries SET "a.b" = rank"#.into());
    let dotted = articles.group(vec!["a.b".into()]).order_sql(&articles.column_order("a.b", "ASC"));
    assert_eq!(read(dotted.pluck_projection_sql(vec![articles.qualified_column_sql("a.b")])), [0, 2]);
}
