//! Exercise the Ruby library reader before query lowering or target selection.
use roundhouse::{
    dialect::{LibraryClass, MethodDef, MethodReceiver},
    runtime_files::read_to_string,
    runtime_src::parse_library_with_rbs,
};

const ROOT: &str = "runtime/ruby/active_record";

fn opening(stem: &str) -> LibraryClass {
    let path = format!("{ROOT}/{stem}.rb");
    let source = read_to_string(&path).unwrap();
    let sig = read_to_string(&format!("{ROOT}/{stem}.rbs")).unwrap();
    parse_library_with_rbs(source.as_bytes(), &sig, &path)
        .unwrap()
        .into_iter()
        .find(|c| c.name.0.as_str() == "ActiveRecord::Relation")
        .unwrap()
}

fn method<'a>(class: &'a LibraryClass, name: &str) -> &'a MethodDef {
    class.methods().rev()
        .find(|m| m.receiver == MethodReceiver::Instance && m.name.as_str() == name)
        .unwrap_or_else(|| panic!("missing {}#{name}", class.name.0.as_str()))
}

#[test]
fn relation_reopenings_preserve_the_origin_and_order_of_definitions() {
    let mut relation = opening("relation");
    let first = method(&relation, "first_row").body.clone();
    let connection = opening("connection");
    let lock = method(&connection, "lock").body.clone();
    relation.ran.extend(connection.ran.into_statements());
    assert_eq!(method(&relation, "lock").body, lock);
    assert_eq!(method(&relation, "first_row").body, first);

    // Composite keys override first_row. Keep both definitions in run order.
    let composite = opening("composite_key");
    let replacement = method(&composite, "first_row").body.clone();
    assert_ne!(replacement, first);
    relation.ran.extend(composite.ran.into_statements());
    let definitions: Vec<_> = relation.methods()
        .filter(|m| m.name.as_str() == "first_row")
        .map(|m| &m.body).collect();
    assert_eq!(definitions, [&first, &replacement]);
}
