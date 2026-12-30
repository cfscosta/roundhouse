//! Exercise the Ruby library reader before query lowering or target selection.
use roundhouse::{
    Ty,
    dialect::{LibraryClass, MethodDef, MethodReceiver, MethodVisibility},
    rbs::{parse_signatures_on, print_ty},
    runtime_files::read_to_string,
    runtime_src::parse_library_with_rbs,
    ty::ParamKind,
};

const READS: &str = include_str!("../runtime/contracts/active_record.rbs");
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
    class
        .methods()
        .rev()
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
    let definitions: Vec<_> =
        relation.methods().filter(|m| m.name.as_str() == "first_row").map(|m| &m.body).collect();
    assert_eq!(definitions, [&first, &replacement]);
}

// Check the public signatures against the original, independently parsed
// sidecar. A second declaration must not silently change a call's inputs.
fn check_reads(exports: &str) -> Result<(), String> {
    let class = opening("relation");
    let table = parse_signatures_on(exports, Some(MethodReceiver::Instance))?;
    let methods = table.get(&class.name).ok_or("missing Relation")?;
    let reads = ["where", "not", "first", "to_a"];
    assert_eq!(methods.len(), reads.len());
    for name in reads {
        let m = method(&class, name);
        let Some(Ty::Fn(original)) = m.signature.as_ref() else { panic!("{name}") };
        let Some(Ty::Fn(sig)) = methods.get(&m.name) else { return Err(format!("missing {name}")) };
        let ruby: Vec<_> = m
            .params
            .iter()
            .map(|p| {
                assert!(!p.keyword);
                if p.rest {
                    ParamKind::Rest
                } else if p.default.is_some() {
                    ParamKind::Optional
                } else {
                    ParamKind::Required
                }
            })
            .collect();
        if m.visibility != MethodVisibility::Public
            || sig.params != original.params
            || sig.block != original.block
            || m.block_param.is_some()
            || !sig.params.iter().map(|p| &p.kind).eq(&ruby)
        {
            return Err(format!("arguments of {name}"));
        }
        let (raw, applied) = match name {
            "first" => ("ActiveRecord::Base?", "M?"),
            "to_a" => ("Array[ActiveRecord::Base]", "Array[M]"),
            _ => ("ActiveRecord::Relation", "ActiveRecord::Relation[M]"),
        };
        if print_ty(&original.ret) != raw || print_ty(&sig.ret) != applied {
            return Err(format!("result of {name}"));
        }
    }
    Ok(())
}

#[test]
fn the_read_contract_matches_ruby_and_rejects_signature_drift() {
    check_reads(READS).unwrap();
    let wrong = READS.replace("def first: ()", "def first: (Integer n)");
    assert_eq!(check_reads(&wrong).unwrap_err(), "arguments of first");
    let changed = READS.replace("*untyped args", "*Integer args");
    assert_eq!(check_reads(&changed).unwrap_err(), "arguments of where");
    let required = READS.replace("-> M?", "-> M");
    assert_eq!(check_reads(&required).unwrap_err(), "result of first");
}

// Append a caller with untyped results. Only the actual runtime signatures
// can supply a model type to the body typer.
fn read_types(contract: &str, article: &str, comment: &str) -> Vec<String> {
    let mut source = read_to_string(&format!("{ROOT}/relation.rb")).unwrap();
    source.push_str(
        r#"
class Feed
  def matching(rows); rows.where(active: true); end
  def visible(rows); rows.where.not(hidden: true); end
  def latest(rows); rows.where(active: true).where.not(hidden: true).first; end
  def replies(rows); rows.where(article_id: 1).to_a; end
end
"#,
    );
    let rbs = read_to_string(&format!("{ROOT}/relation.rbs")).unwrap();
    let signatures = format!(
        r#"{rbs}
{contract}
class Feed
  def matching: (ActiveRecord::Relation{article} rows) -> untyped
  def visible: (ActiveRecord::Relation{article} rows) -> untyped
  def latest: (ActiveRecord::Relation{article} rows) -> untyped
  def replies: (ActiveRecord::Relation{comment} rows) -> untyped
end
"#
    );
    let classes = parse_library_with_rbs(source.as_bytes(), &signatures, "feed.rb").unwrap();
    let find = |name| classes.iter().find(|c| c.name.0.as_str() == name).unwrap();
    let relation = find("ActiveRecord::Relation");
    if !contract.is_empty() {
        let binder = relation.class_params().unwrap();
        assert_eq!(binder.upper_bounds.len(), 1);
        assert_eq!(binder.upper_bounds[0].as_ref().unwrap().0.as_str(), "ActiveRecord::Base");
    }
    let feed = find("Feed");
    ["matching", "visible", "latest", "replies"]
        .iter()
        .map(|name| print_ty(method(feed, name).body.ty.as_ref().unwrap()))
        .collect()
}

#[test]
fn applied_reads_keep_the_model_through_filters() {
    assert_eq!(
        read_types(READS, "[Article]", "[Comment]"),
        ["ActiveRecord::Relation[Article]", "ActiveRecord::Relation[Article]", "Article?", "Array[Comment]"]
    );
}

#[test]
fn raw_runtime_reads_still_return_base() {
    assert_eq!(
        read_types("", "", ""),
        [
            "ActiveRecord::Relation",
            "ActiveRecord::Relation",
            "ActiveRecord::Base?",
            "Array[ActiveRecord::Base]",
        ]
    );
}
