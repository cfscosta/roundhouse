// Extension of the read fixture. The SQLite subprocess must fetch the
// affected count on the same connection as the statement.
thread_local! { static LAST_CHANGE: std::cell::Cell<i64> = const { std::cell::Cell::new(0) }; }
impl ActiveRecord {
    fn execute_ddl(&self, sql: impl AsRef<str>) {
        let changes = read(format!("{}; SELECT changes();", sql.as_ref()));
        assert_eq!(changes.len(), 1);
        LAST_CHANGE.with(|slot| slot.set(changes[0]));
    }
    fn changes(&self) -> i64 {
        LAST_CHANGE.with(|slot| slot.get())
    }
}
impl<M> ModelDescriptor<M> {
    fn table_name(&self) -> String {
        "entries".into()
    }
    fn _lock_column(&self) -> String {
        String::new()
    }
    fn _lock_bump_sql(&self) -> String {
        panic!("fixture has no locking column")
    }
    fn _written_sql(&self, key: impl AsRef<str>, value: impl Into<Value>) -> String {
        let v = value.into();
        match (key.as_ref(), &v) {
            ("rank", Value::Number(_))
            | ("title" | "subtitle", Value::String(_))
            | ("published", Value::Bool(_)) => ActiveRecord::adapter().escape_value(v),
            ("subtitle", Value::Null) => "NULL".into(),
            _ => panic!("unsupported write"),
        }
    }
}
#[test]
fn bulk_write_counts_and_windowed_delete() {
    read("INSERT INTO entries VALUES (9, 'Other', NULL, 1, 0)".into());
    let mut articles = Relation::new(ModelDescriptor { hydrate: Some(read), key: "id", ..Default::default() });
    let mut chosen = articles.filter_hash(HashMap::from([("id".into(), json!([8, 7]))]), vec![]);
    assert_eq!(chosen.to_a().len(), 2);
    let count = chosen.update_all(HashMap::from([
        ("title".into(), json!("Editor's pick")),
        ("rank".into(), json!(21)),
    ]));
    assert!(chosen.records.is_none());
    let updated = read(
        "SELECT id FROM entries WHERE title = 'Editor''s pick' AND rank = 21 ORDER BY id".into(),
    );
    let first = chosen.limit(1).order_sql("id ASC").delete_all();
    let remaining = chosen.to_a();
    let last = chosen.delete_all();
    assert!(chosen.to_a().is_empty());
    let repeated = chosen.delete_all();
    let final_ids = read("SELECT id FROM entries".into());
    let values = json!([count, updated, first, remaining, last, repeated, final_ids]);

    assert_eq!(values, json!([2, [7, 8], 1, [8], 1, 0, [9]]));
    // Reuse this test's private database. The cursor must pass negative
    // and zero keys, even when changed rows disappear from the filter.
    read("DELETE FROM entries; INSERT INTO entries VALUES (-3,'a',NULL,1,1),(0,'b',NULL,1,2),(4,'c',NULL,0,3),(7,'d',NULL,1,4),(9,'e',NULL,1,5)".into());
    let mut selected =
        articles.filter_hash(HashMap::from([("published".into(), json!(true))]), vec![]);
    assert_eq!(selected.to_a().len(), 4);
    let count = selected.write_in_batches(
        2,
        HashMap::from([("published".into(), json!(false))]),
        false,
    );
    assert_eq!(count, 4);
    assert!(selected.to_a().is_empty());
    assert_eq!(articles.to_a().len(), 5);
    assert_eq!(articles.write_in_batches(2, HashMap::new(), true), 5);
    assert!(articles.to_a().is_empty());
    assert_eq!(articles.write_in_batches(2, HashMap::new(), true), 0);

    // Exercise the projection, IN predicate and cursor with a reserved key.
    read(
        r#"ALTER TABLE entries RENAME COLUMN id TO "order";
        INSERT INTO entries VALUES (1,'a',NULL,1,1),(2,'b',NULL,1,2),(3,'c',NULL,1,3)"#
            .into(),
    );
    let mut reserved = Relation::new(ModelDescriptor { hydrate: Some(read), key: "order", ..Default::default() });
    let mut limited = reserved
        .filter_hash(HashMap::from([("published".into(), json!(true))]), vec![])
        .order_sql(r#""order" ASC"#)
        .limit(1);
    assert_eq!(
        limited.update_all(HashMap::from([("rank".into(), json!(8))])),
        1
    );
    assert_eq!(
        read(r#"SELECT "order" FROM entries WHERE rank=8"#.into()),
        [1]
    );
    assert_eq!(limited.delete_all(), 1);
    assert_eq!(
        read(r#"SELECT "order" FROM entries ORDER BY "order""#.into()),
        [2, 3]
    );
    assert_eq!(reserved.write_in_batches(1, HashMap::new(), true), 2);
    assert!(reserved.ids().is_empty());
}

impl<M: Clone> Relation<M> {
    fn ids(&self) -> Vec<i64> {
        read(self.pluck_projection_sql(vec![self.key_sql()]))
    }
}
