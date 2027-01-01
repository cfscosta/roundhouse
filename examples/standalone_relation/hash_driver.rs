// Fixed-schema SQLite host for the scalar read. The query methods above
// this driver are emitted from the original Relation class.
use serde_json::{Value, json};
use std::collections::HashMap;

mod errors_ext {
    pub struct ArgumentError;
    pub fn raise_class(name: &str, message: String) -> ! {
        panic!("{name} {message}")
    }
    pub fn raise_msg(_: ArgumentError, message: String) -> ! {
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
        read(sql.into()).into_iter().map(|n| HashMap::from([("n".into(), n.to_string())])).collect()
    }
    fn quote_column_name(&self, name: impl AsRef<str>) -> String {
        let name = name.as_ref();
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

#[derive(Clone, Default)]
pub struct ModelDescriptor<M>(Option<fn(String) -> Vec<M>>, &'static str);

impl<M> ModelDescriptor<M> {
    fn primary_key(&self) -> String {
        self.1.into()
    }
    fn _table_sql(&self) -> String {
        "entries".into()
    }
    fn _columns_sql(&self) -> String {
        "id".into()
    }
    fn _hydrate_all(&self, sql: String) -> Vec<M> {
        (self.0.unwrap())(sql)
    }
}

fn read(sql: String) -> Vec<i64> {
    let out = std::process::Command::new("sqlite3")
        .args(["-cmd", "PRAGMA reverse_unordered_selects=ON", "entries.db", &sql])
        .output()
        .unwrap();
    assert!(out.status.success(), "{sql}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().lines().map(|s| s.parse().unwrap()).collect()
}

fn main() {
    read("INSERT INTO entries VALUES (9, 'O''Hare', NULL, 1, 0)".into());
    let mut articles = Relation::new(ModelDescriptor(Some(read), "id"));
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
    let desc = articles.column_order("id", "DESC");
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
    assert!(articles.filter_hash(empty.clone(), vec![]).to_a().is_empty());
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
}
