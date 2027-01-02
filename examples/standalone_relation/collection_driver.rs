impl<M> ModelDescriptor<M> {
    fn preload_associations(&self, rows: Vec<M>, names: Vec<String>) -> Vec<M> {
        (self.preload.unwrap())(rows, names)
    }
}

#[derive(Clone, Default)]
struct Entry {
    id: i64,
    rank: i64,
    notes: Vec<i64>,
}

fn entries() -> Relation<Entry> {
    Relation::new(ModelDescriptor {
        key: "id",
        hydrate: Some(|sql| {
            read(sql)
                .into_iter()
                .map(|id| Entry {
                    id,
                    ..Default::default()
                })
                .collect()
        }),
        preload: Some(|mut rows: Vec<Entry>, names| {
            assert_eq!(names, ["notes"]);
            assert_eq!(rows.len(), 1);
            let owner = &mut rows[0];
            owner.notes = read(format!(
                "SELECT id FROM notes WHERE entry_id = {}",
                owner.id
            ));
            rows
        }),
        build: Some(|attrs| Entry {
            rank: attrs["rank"].as_i64().unwrap(),
            ..Default::default()
        }),
        persist: Some(|mut row| {
            row.id = read(format!(
                "INSERT INTO entries(title, published, rank) VALUES ('new', 1, {}) RETURNING id",
                row.rank
            ))[0];
            row
        }),
    })
}

#[test]
fn collection_records() {
    read(
        "CREATE TABLE notes (id INTEGER PRIMARY KEY, entry_id INTEGER);
          INSERT INTO notes VALUES (1, 8), (2, 7)"
            .into(),
    );
    let mut entries = entries();
    let mut page = entries.order_sql("id DESC").limit(1);
    let mut loaded = page.includes(vec!["notes".into()]);
    assert_eq!(loaded.to_a()[0].notes, [1]);
    assert_eq!(page.preload(vec!["notes".into()]).to_a()[0].notes, [1]);
    read("DELETE FROM notes".into());
    assert_eq!(loaded.to_a()[0].notes, [1]);
    assert!(page.to_a()[0].notes.is_empty());

    assert!(
        page.limit(0)
            .includes(vec!["notes".into()])
            .to_a()
            .is_empty()
    );
}
