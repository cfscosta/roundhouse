//! Compile the same method set exercised by the unmodified Ruby runtime.
use std::{path::Path, process::Command};

#[path = "../examples/standalone_relation/main.rs"]
mod example;
#[path = "support/prerequisite.rs"]
mod prerequisite;
#[path = "support/scratch.rs"]
mod scratch;

fn run(command: &mut Command) -> std::process::Output {
    let output = command.output().unwrap();
    assert!(output.status.success(), "{command:?}\n{}", String::from_utf8_lossy(&output.stderr));
    output
}

fn build(dir: &Path, source: &str) {
    std::fs::write(dir.join("main.rs"), source).unwrap();
    run(Command::new("rustc").current_dir(dir).args(["--edition=2024", "main.rs", "-o", "read"]));
}

#[test]
fn the_read_is_lazy_and_executes_the_same_statements_as_ruby() {
    let rust = example::compile().unwrap();
    assert!(rust.contains("pub fn first(&mut self) -> Option<M>"));
    assert!(rust.contains("pub model: ModelDescriptor<M>"));
    let dir = scratch::dir("standalone-relation");
    let driver = include_str!("../examples/standalone_relation/driver.rs");
    build(&dir, &format!("{rust}\n{driver}"));
    let read = dir.join("read");
    run(Command::new(&read).current_dir(&dir));

    let Some(sqlite) = prerequisite::output_of(Command::new("sqlite3").arg("-version")) else {
        return;
    };
    assert!(sqlite.status.success());
    let seed = include_str!("../examples/standalone_relation/seed.sql");
    let seed_db = |cwd: &Path| {
        run(Command::new("sqlite3").current_dir(cwd).args(["entries.db", seed]));
    };
    seed_db(&dir);
    let native = run(Command::new(&read).current_dir(&dir).arg("sqlite"));
    let reversed_dir = scratch::dir("standalone-relation-reversed");
    seed_db(&reversed_dir);
    let reversed = run(Command::new(&read).current_dir(&reversed_dir).args(["sqlite", "reverse"]));
    assert_eq!(native.stdout, reversed.stdout);
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/standalone_relation/reference.rb");
    let ruby_dir = scratch::dir("reference-relation");
    seed_db(&ruby_dir);
    let Some(ruby) = prerequisite::output_of(Command::new("ruby").current_dir(&ruby_dir).arg(reference))
    else {
        return;
    };
    assert!(ruby.status.success(), "{}", String::from_utf8_lossy(&ruby.stderr));
    let trace = std::fs::read_to_string(ruby_dir.join("trace.txt")).unwrap();
    let mut methods: Vec<_> = example::METHODS.split_whitespace().collect();
    methods.sort();
    assert_eq!(trace.trim(), methods.join(" "));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), String::from_utf8(ruby.stdout).unwrap());
}

fn app(methods: &str, schema: &str) -> roundhouse::App {
    with_base(
        methods,
        schema,
        "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        "",
    )
}

fn with_base(methods: &str, schema: &str, record: &str, ancestor: &str) -> roundhouse::App {
    let model = format!("class Article < ApplicationRecord\n  self.table_name = 'entries'\n{methods}\nend\n");
    roundhouse::ingest::ingest_app_from_tree(
        [
            ("db/schema.rb", schema),
            ("app/models/application_record.rb", record),
            ("app/models/scoped_base.rb", ancestor),
            ("app/models/article.rb", &model),
            ("sig/article.rbs", "class Article\n  def self.lookup: (Integer key) -> Article?\nend\n"),
        ]
        .into_iter()
        .filter(|(_, body)| !body.is_empty())
        .map(|(path, body)| (path.into(), body.as_bytes().to_vec()))
        .collect(),
    )
    .unwrap()
}

const SCHEMA: &str = r#"ActiveRecord::Schema.define do
  create_table :entries do |t|
    t.string :title, null: false
    t.string :subtitle
    t.boolean :published, null: false
    t.integer :rank, null: false
  end
end
"#;
const CALLS: &str = r#"
  def self.lookup(key)
    Article.where("id = ?", key).first
  end

  def self.featured
    Article.where("published = ?", 1).where("rank >= ? AND rank < ?", 1, 3).first
  end

  def self.drafts
    Article.where("published = 0").to_a
  end
"#;

fn linked_project() -> Vec<(String, String)> {
    use roundhouse::lower::arel::QueryOptimization;
    let before = QueryOptimization::current();
    let files = example::compile_app(app(CALLS, SCHEMA)).unwrap();
    assert_eq!(QueryOptimization::current(), before);
    let get = |path| &files.iter().find(|f| f.0 == path).unwrap().1;
    let model = get("src/models/article.rs");
    let lookup = model
        .split_once("pub fn lookup(key: i64) -> Option<Article> {")
        .unwrap()
        .1
        .split_once('}')
        .unwrap()
        .0
        .trim();
    assert_eq!(lookup, r#"Article::r#where("id = ?", vec![key]).first()"#);
    assert!(model.contains("pub fn featured() -> Option<Article>"));
    assert!(model.contains("pub fn drafts() -> Vec<Article>"));
    assert!(get("src/relation.rs").contains(&example::compile().unwrap()));
    files
}

#[test]
fn generated_model_calls_the_public_relation_api() {
    linked_project();
}

#[test]
fn unsupported_reads_do_not_enable_a_general_query_fallback() {
    use roundhouse::{emit::rust, lower::arel::QueryOptimization};
    let source = example::compile().unwrap();
    let inherited_where = r#"
class ScopedBase < ActiveRecord::Base
  self.abstract_class = true
  def self.where(sql, key)
    [Article.new]
  end
end
"#;
    let derived = "class ApplicationRecord < ScopedBase\n  primary_abstract_class\nend";
    let inherited = with_base(
        r#"def self.lookup(key)
      Article.where("id = ?", key).first
    end"#,
        SCHEMA,
        derived,
        inherited_where,
    );
    let error = rust::emit_with_relation(inherited, &source).err().expect("inherited where");
    assert!(error.contains("unscoped"), "{error}");

    let scoped = "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\n  default_scope { where(published: true) }\nend";
    for (base, error) in
        [("class ApplicationRecord < ActiveRecord::Base\nend", "unscoped"), (scoped, "default_scope")]
    {
        let result = rust::emit_with_relation(with_base(CALLS, SCHEMA, base, ""), &source);
        let reason = result.err().unwrap_or_else(|| panic!("expected rejection of {base}"));
        assert!(reason.contains(error), "expected {error} for {base}, got {reason}");
    }
    for (methods, schema, error) in [
        (CALLS.replace("\"id = ?\", key", "id: key"), SCHEMA.to_owned(), "literal condition"),
        (CALLS.replace("\"id = ?\"", "\"id = ? OR id = ?\""), SCHEMA.to_owned(), "integer bind"),
        (CALLS.replace(".first", ".count"), SCHEMA.to_owned(), "unsupported Relation call"),
        (format!("default_scope {{ where(published: true) }}\n{CALLS}"), SCHEMA.to_owned(), "unscoped"),
        (CALLS.to_owned(), SCHEMA.replace(":entries do", ":entries, id: false do"), "id key"),
        (CALLS.to_owned(), SCHEMA.replace(":entries do", ":entries, id: :uuid do"), "id key"),
        (format!("def where(condition, key)\n  nil\nend\n{CALLS}"), SCHEMA.to_owned(), "unscoped"),
    ] {
        let result = rust::emit_with_relation(app(&methods, &schema), &source);
        let reason = result.err().unwrap_or_else(|| panic!("expected {error} for {methods} with {schema}"));
        assert!(reason.contains(error), "expected {error} for {methods}, got {reason}");
        assert_eq!(QueryOptimization::current(), QueryOptimization::On);
    }
}

#[test]
#[ignore = "builds the emitted Cargo project and executes its SQLite adapter"]
fn generated_model_reads_sqlite_through_the_ruby_relation() {
    let dir = scratch::dir("linked-relation");
    roundhouse::project::write_to_dir(&linked_project(), &dir).unwrap();
    std::fs::create_dir_all(dir.join("src/bin")).unwrap();
    std::fs::write(dir.join("src/bin/read.rs"), r#"
use app::{db::{setup_test_db, Db}, models::Article, schema_sql::CREATE_TABLES};
fn main() {
    setup_test_db(CREATE_TABLES);
    Db::exec("INSERT INTO entries VALUES (7, 'draft', NULL, 0, 0), (8, 'post', 'sub', 1, 2)");
    Db::capture_sql_start();
    let mut lazy = Article::r#where("id = ?", vec![7]);
    assert!(Db::capture_sql_take().is_empty());
    assert_eq!(lazy.first().unwrap().id, 7);

    Db::capture_sql_start();
    let hit: Option<Article> = Article::lookup(7);
    let queries = Db::capture_sql_take();
    assert_eq!(queries.len(), 1);
    assert!(queries[0].ends_with("WHERE (id = 7) LIMIT 1"), "{queries:?}");
    let row = hit.unwrap();
    assert_eq!((row.id, row.title.as_str(), row.subtitle, row.published, row.rank), (7, "draft", None, false, 0));
    assert!(Article::lookup(9).is_none());
    let post = Article::featured().unwrap();
    assert_eq!((post.id, post.subtitle.as_deref()), (8, Some("sub")));
    let drafts = Article::drafts();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].id, 7);
    Db::exec("UPDATE entries SET title = 'edited' WHERE id = 7");
    assert_eq!(Article::lookup(7).unwrap().title, "edited");
}
"#).unwrap();
    run(Command::new("cargo").current_dir(&dir).args(["run", "--quiet", "--bin", "read"]));
}
