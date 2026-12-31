//! Compile the same method set exercised by the unmodified Ruby runtime.
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use roundhouse::{emit::rust::emit_relation_library, lower::shared_relation::METHODS};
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
    let rust = emit_relation_library().unwrap();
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
    let mut methods: Vec<_> = METHODS.split_whitespace().collect();
    methods.sort();
    assert_eq!(trace.trim(), methods.join(" "));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), String::from_utf8(ruby.stdout).unwrap());
}

const FLAG: &str = "--with-ar-shared-runtime";
const RECORD: &str = "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n";

fn app(methods: &str, schema: &str, record: &str, ancestor: &str) -> PathBuf {
    let dir = scratch::dir("relation-app");
    let model = format!("class Article < ApplicationRecord\n  self.table_name = 'entries'\n{methods}\nend\n");
    for (path, body) in [
        ("db/schema.rb", schema),
        ("app/models/application_record.rb", record),
        ("app/models/scoped_base.rb", ancestor),
        ("app/models/article.rb", &model),
        ("sig/article.rbs", "class Article\n  def self.lookup: (Integer key) -> Article?\nend\n"),
    ] {
        if body.is_empty() {
            continue;
        }
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    dir
}

fn cli(input: &Path, out: &Path, target: &str, flags: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_roundhouse"));
    cmd.args(["--target", target]).args(flags).arg(input).arg("-o").arg(out);
    cmd
}

fn rejected(input: &Path, target: &str, flags: &[&str]) -> String {
    let out = scratch::dir("rejected-read");
    let result = cli(input, &out, target, flags).output().unwrap();
    assert!(!result.status.success(), "unexpected success for {target} {flags:?}");
    assert!(!out.join("src/relation.rs").exists());
    String::from_utf8(result.stderr).unwrap()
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

fn linked_project(flags: &[&str]) -> PathBuf {
    let dir = scratch::dir("linked-relation");
    let input = app(CALLS, SCHEMA, RECORD, "");
    run(&mut cli(&input, &dir, "rust", flags));
    let model = fs::read_to_string(dir.join("src/models/article.rs")).unwrap();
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
    let library = fs::read_to_string(dir.join("src/relation.rs")).unwrap();
    assert!(library.contains(&emit_relation_library().unwrap()));
    dir
}

#[test]
fn shared_runtime_is_opt_in_and_leaves_other_targets_alone() {
    linked_project(&[FLAG]);
    let input = app(CALLS, SCHEMA, RECORD, "");
    assert!(rejected(&input, "rust", &[]).contains("relation chain stays dynamic"));
    let regular = rejected(&input, "kotlin", &[]);
    assert!(regular.contains("relation chain stays dynamic"), "{regular}");
    assert_eq!(regular, rejected(&input, "kotlin", &[FLAG]));
}

#[test]
fn shared_runtime_requires_a_single_transpile_target() {
    for flags in [&[FLAG][..], &[FLAG, "--site"], &[FLAG, "--archives", "rust,kotlin"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_roundhouse")).args(flags).output().unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.starts_with("roundhouse: one of --target")
                || error.starts_with("roundhouse: --with-ar-shared-runtime requires"),
            "{error}"
        );
    }
}

fn unchanged_model(input: &Path) -> String {
    let normal = scratch::dir("normal-read");
    let shared = scratch::dir("shared-read");
    run(&mut cli(input, &normal, "rust", &[]));
    run(&mut cli(input, &shared, "rust", &[FLAG]));
    let model = |dir: &Path| fs::read_to_string(dir.join("src/models/article.rs")).unwrap();
    assert_eq!(model(&normal), model(&shared));
    assert!(!shared.join("src/relation.rs").exists());
    model(&shared)
}

#[test]
fn ordinary_optimized_reads_do_not_link_the_runtime() {
    let input = app("def self.featured; Article.where(published: true).count; end", SCHEMA, RECORD, "");
    assert!(unchanged_model(&input).contains("SELECT COUNT(*) FROM entries WHERE published = 1"));
}

#[test]
fn only_successfully_bound_sites_lose_their_diagnostic() {
    let mixed = format!("{CALLS}\n def self.other; Article.where(\"id = ?\", 4).count; end");
    let input = app(&mixed, SCHEMA, RECORD, "");
    let normal = rejected(&input, "rust", &[]);
    let shared = rejected(&input, "rust", &[FLAG]);
    let errors = |s: &str| s.lines().filter(|l| l.contains("relation chain stays dynamic")).count();
    assert!(errors(&normal) > 1, "{normal}");
    assert_eq!(errors(&shared), 1, "{shared}");
    assert!(
        shared.lines().any(|line| line.contains("relation chain stays dynamic") && normal.contains(line))
    );
}

#[test]
fn a_concern_read_must_be_unambiguous_before_binding() {
    let input = app("  include Featured", SCHEMA, RECORD, "");
    let models = input.join("app/models");
    fs::create_dir_all(models.join("concerns")).unwrap();
    fs::write(
        models.join("concerns/featured.rb"),
        r#"module Featured
  extend ActiveSupport::Concern
  class_methods do
    def featured
      Article.where("rank >= ?", 0).first
    end
  end
end
"#,
    )
    .unwrap();

    // A single owner can bind this read.
    let out = scratch::dir("one-concern-owner");
    run(&mut cli(&input, &out, "rust", &[FLAG]));
    assert!(out.join("src/relation.rs").exists());

    // The same span now also belongs to Report, where the Article read
    // cannot bind. A third copy must not make the span unique again.
    for name in ["Report", "Summary"] {
        fs::write(
            models.join(format!("{}.rb", name.to_lowercase())),
            format!(
                "class {name} < ApplicationRecord\n  self.table_name = 'entries'\n  include Featured\nend\n"
            ),
        )
        .unwrap();
        let normal = rejected(&input, "rust", &[]);
        assert!(
            normal.contains("featured.rb") && normal.contains("relation chain stays dynamic"),
            "{normal}"
        );
        assert_eq!(rejected(&input, "rust", &[FLAG]), normal);
    }
}

#[test]
fn a_custom_inherited_where_is_not_an_active_record_read() {
    let inherited_where = r#"
class ScopedBase < ActiveRecord::Base
  self.abstract_class = true
  def self.where(sql, key)
    [Article.new]
  end
end
"#;
    let derived = "class ApplicationRecord < ScopedBase\n  primary_abstract_class\nend";
    let input = app(
        r#"def self.lookup(key); Article.where("id = ?", key).first; end"#,
        SCHEMA,
        derived,
        inherited_where,
    );
    unchanged_model(&input);
}

#[test]
fn unsupported_reads_keep_the_regular_errors() {
    let scoped = "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\n  default_scope { where(published: true) }\nend";
    for base in ["class ApplicationRecord < ActiveRecord::Base\nend", scoped] {
        let input = app(CALLS, SCHEMA, base, "");
        let error = rejected(&input, "rust", &[FLAG]);
        assert!(error.contains("relation chain stays dynamic") || error.contains("default_scope"), "{error}");
    }
    for (methods, schema) in [
        (CALLS.replace("\"id = ?\"", "\"id = ? OR id = ?\""), SCHEMA.to_owned()),
        (CALLS.replace("\"id = ?\", key", "id: key"), SCHEMA.to_owned()),
        (format!("default_scope {{ where(published: true) }}\n{CALLS}"), SCHEMA.to_owned()),
        (CALLS.to_owned(), SCHEMA.replace(":entries do", ":entries, id: false do")),
        (CALLS.to_owned(), SCHEMA.replace(":entries do", ":entries, id: :uuid do")),
        (format!("def where(condition, key)\n  nil\nend\n{CALLS}"), SCHEMA.to_owned()),
    ] {
        let input = app(&methods, &schema, RECORD, "");
        let error = rejected(&input, "rust", &[FLAG, "--query-optimization=off"]);
        assert!(error.contains("relation chain stays dynamic") || error.contains("default_scope"), "{error}");
    }
}

#[test]
#[ignore = "builds the emitted Cargo project and executes its SQLite adapter"]
fn generated_model_reads_sqlite_through_the_ruby_relation() {
    let dir = linked_project(&[FLAG, "--query-optimization=off"]);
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
