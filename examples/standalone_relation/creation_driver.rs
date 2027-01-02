use hash_ext::merge_attrs;

impl<M> ModelDescriptor<M> {
    fn build(&self, attrs: HashMap<String, Value>) -> M {
        (self.build.unwrap())(attrs)
    }

    fn persist(&self, record: M) -> M {
        (self.persist.unwrap())(record)
    }
}

#[test]
fn scoped_creation() {
    let mut entries = entries();
    let mut scoped = entries.filter_hash(HashMap::from([("rank".into(), json!(42))]), vec![]);
    let created = scoped.first_or_create();
    assert_eq!(created.id, 9);
    assert_eq!(scoped.first_or_create().id, created.id);
    assert_eq!(read("SELECT id FROM entries WHERE rank=42".into()), [9]);
}
