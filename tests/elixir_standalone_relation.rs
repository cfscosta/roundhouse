//! End-to-end opt-in using the immutable Elixir runtime and the real CLI.
#[path = "support/scratch.rs"]
mod scratch;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const FLAG: &str = "--with-ar-shared-runtime";

fn app(extra: &str) -> PathBuf {
    let dir = scratch::dir("elixir-relation-app");
    for folder in ["app/models", "sig", "db"] {
        fs::create_dir_all(dir.join(folder)).unwrap();
    }
    fs::write(
        dir.join("app/models/application_record.rb"),
        "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
    )
    .unwrap();
    fs::write(
        dir.join("app/models/article.rb"),
        format!(
            r#"class Article < ApplicationRecord
  self.table_name = 'entries'
  def self.lookup(key)
    Article.where("id = ?", key).first
  end
  def self.featured
    Article.where("rank >= ?", 1).where("rank < ?", 3).to_a
  end
  {extra}
end
"#
        ),
    )
    .unwrap();
    fs::write(
        dir.join("sig/article.rbs"),
        "class Article\n  def self.lookup: (Integer key) -> Article?\nend\n",
    )
    .unwrap();
    fs::write(
        dir.join("db/schema.rb"),
        r#"ActiveRecord::Schema.define do
  create_table :entries do |t|
    t.string :title, null: false
    t.string :subtitle
    t.integer :rank, null: false
  end
end
"#,
    )
    .unwrap();
    dir
}

fn cli(input: &Path, flags: &[&str]) -> (PathBuf, Output) {
    let out = scratch::dir("elixir-relation");
    let result = Command::new(env!("CARGO_BIN_EXE_roundhouse"))
        .args(["--target", "elixir"])
        .args(flags)
        .arg(input)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    (out, result)
}

fn generate(flags: &[&str]) -> PathBuf {
    let (out, result) = cli(&app(""), flags);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let library = fs::read_to_string(out.join("lib/active_record_relation.ex")).unwrap();
    for method in roundhouse::lower::shared_relation::METHODS.split_whitespace() {
        let name = match method {
            "initialize" => "new".into(),
            "to_a" | "first" => method.into(),
            _ => format!("run_{method}"),
        };
        assert!(library.contains(&format!("def {name}(")), "missing {name}");
    }
    let model = fs::read_to_string(out.join("lib/article.ex")).unwrap();
    assert!(model.contains("ActiveRecord.Relation.first("));
    assert!(model.contains("ActiveRecord.Relation.to_a("));
    out
}

#[test]
fn the_flag_only_retires_diagnostics_for_bound_reads() {
    generate(&[FLAG]);
    for (extra, flags) in [
        ("", &[][..]),
        (
            r#"def self.other; Article.where("rank >= ?", 1).maximum(:title); end"#,
            &[FLAG][..],
        ),
    ] {
        let (out, result) = cli(&app(extra), flags);
        assert!(!result.status.success());
        assert!(!out.join("lib/active_record_relation.ex").exists());
        let errors = String::from_utf8_lossy(&result.stderr);
        let count = errors.matches("relation chain stays dynamic").count();
        if flags.is_empty() {
            assert!(count >= 2, "{errors}");
        } else {
            assert_eq!(count, 1, "{errors}");
        }
    }
}

fn ordinary_app() -> PathBuf {
    let dir = app("");
    fs::write(
        dir.join("app/models/article.rb"),
        r#"class Article < ApplicationRecord
  self.table_name = 'entries'
  def self.count_posts; Article.where(rank: 1).count; end
end
"#,
    )
    .unwrap();
    dir
}

#[test]
fn optimization_keeps_its_normal_path() {
    let dir = ordinary_app();
    let model = |flags: &[&str]| {
        let (out, result) = cli(&dir, flags);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(!out.join("lib/active_record_relation.ex").exists());
        fs::read(out.join("lib/article.ex")).unwrap()
    };
    assert_eq!(model(&[]), model(&[FLAG]));
    let (_, result) = cli(&dir, &["--query-optimization=off"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("--query-optimization=off requires"));
}

#[test]
#[ignore = "compiles the generated Mix project and runs reads against SQLite"]
fn elixir_model_hydrates_rows_and_keeps_sibling_relations_independent() {
    let dir = generate(&[FLAG, "--query-optimization=off"]);
    fs::write(
        dir.join("read.exs"),
        r#"
alias ActiveRecord.Relation
alias Roundhouse.QueryInput

[true, true] = Roundhouse.QueryInput.boolean([[false], true])
1 = QueryInput.integer(true)
0 = QueryInput.integer(false)
0 = QueryInput.integer_key(nil)
0 = QueryInput.integer_bind("bad")
10_000_000 = QueryInput.integer_key(1.0e7)
-1 = QueryInput.integer_bind(-1.7)
"10000000.0" = QueryInput.text(1.0e7)
"-0.0" = QueryInput.text(-0.0)
"1.0e+15" = QueryInput.text(1.0e15)
"1125899906842624.2" = QueryInput.text(1125899906842624.2)
"1.0e-07" = QueryInput.text(1.0e-7)
{_, []} = Db.capture_sql(fn ->
  for v <- [true, false, [], %{}], cast <- [&QueryInput.integer_bind/1, &QueryInput.integer_key/1] do
    try do
      Article.lookup(cast.(v))
      raise "invalid to_i accepted"
    rescue
      ArgumentError -> :ok
    end
  end
  for v <- [[], %{}] do
    try do
      QueryInput.text(v)
      raise "non-scalar to_s accepted"
    rescue
      ArgumentError -> :ok
    end
  end
end)
# Construction and filtering must not need a connection.
base = Relation.new(Article)
hit = Relation.where(base, "id = ?", [7])
miss = Relation.where(base, "id = ?", [9])
Roundhouse.Db.setup_test_db(Roundhouse.SchemaSQL.create_tables())
Db.exec("INSERT INTO entries VALUES (7, 'draft', NULL, 0), (8, 'post', 'sub', 2)")
%Article{id: 7, subtitle: nil} = Article.lookup(7)
nil = Article.lookup(9)
[%Article{id: 8, subtitle: "sub"}] = Article.featured()
{_, nil} = Relation.first(miss)
{empty, []} = Relation.to_a(miss)
{_, nil} = Relation.first(empty)
{_, nil} = Relation.first(%{base | limit: 0})
{_, [%Article{id: 8}]} = Relation.to_a(Relation.where(base, "id >= ? AND rank = ?", [7, 2]))
{loaded, [%Article{title: "draft"}]} = Relation.to_a(hit)
Db.exec("UPDATE entries SET title = 'edited' WHERE id = 7")
{_, %Article{title: "draft"}} = Relation.first(loaded)
%Article{title: "edited"} = Article.lookup(7)
{_, [_, _]} = Relation.to_a(base)
narrow = base |> Relation.where(%{id: [7, 8], rank: 2}) |> Relation.where_not(%{id: 7})
{_, [%Article{id: 8}]} = Relation.to_a(narrow)
{_, [_, _]} = Relation.to_a(base)
{_, []} = Relation.to_a(Relation.where(base, %{id: []}))
{_, nil} = Relation.first(Relation.where(base, %{id: [nil]}))

# A second request must neither see uncommitted rows nor join the rollback.
:ok = Roundhouse.Db.open_production_db(":memory:", "CREATE TABLE widgets(id INTEGER PRIMARY KEY)")
owner = self()
writer = Task.async(fn ->
  receive do
    :start -> send(owner, :reading)
  end
  # No unreserved raw connection may bypass the transaction.
  try do
    Roundhouse.Db.conn()
    raise "unreserved server connection"
  rescue
    e in RuntimeError -> true = String.contains?(e.message, "with_connection")
  end
  before = Roundhouse.Db.query_all("SELECT id FROM widgets")
  Db.exec("INSERT INTO widgets VALUES (2)")
  send(owner, :inserted)
  before
end)
:ok = Roundhouse.RelationHost.transaction(fn ->
  true = Roundhouse.Db.with_connection(fn conn -> conn == Roundhouse.Db.conn() end)
  Db.exec("INSERT INTO widgets VALUES (1)")
  send(writer.pid, :start)
  receive do
    :reading -> :ok
  after
    1000 -> raise "writer did not start"
  end
  receive do
    :inserted -> raise "writer joined another request's transaction"
  after
    50 -> :rollback
  end
end)
[] = Task.await(writer)
[[2]] = Roundhouse.Db.query_all("SELECT id FROM widgets")

# Killing an owner skips its exception handler. Reclaim the handle safely.
{pid, monitor} = spawn_monitor(fn ->
  Roundhouse.RelationHost.transaction(fn ->
    Db.exec("INSERT INTO widgets VALUES (3)")
    Process.exit(self(), :kill)
  end)
end)
receive do
  {:DOWN, ^monitor, :process, ^pid, :killed} -> :ok
after
  1000 -> raise "transaction owner did not exit"
end
[[2]] = Roundhouse.Db.query_all("SELECT id FROM widgets")

# Queue a burst of readers behind an active lease. Releasing it must
# unblock the whole queue without per-request retry sleeps.
readers = Roundhouse.Db.with_connection(fn _ ->
  for _ <- 1..16 do
    reader = Task.async(fn ->
      send(owner, :waiting)
      Roundhouse.Db.with_connection(fn _ ->
        Process.sleep(2)
        Roundhouse.Db.query_all("SELECT id FROM widgets")
      end)
    end)
    receive do
      :waiting -> reader
    after
      1000 -> raise "reader did not start"
    end
  end
end)
true = Task.await_many(readers, 2000) == List.duplicate([[2]], 16)
"#,
    )
    .unwrap();
    run_sqlite_app(&dir);
}

#[test]
#[ignore = "compiles the ordinary generated Mix project and runs SQLite"]
fn flag_off_preserves_the_server_connection_and_manual_transactions() {
    let (dir, result) = cli(&ordinary_app(), &[]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::write(
        dir.join("read.exs"),
        r#"
false = Code.ensure_loaded?(Roundhouse.RelationHost)
:ok = Roundhouse.Db.open_production_db(":memory:", "CREATE TABLE widgets(id INTEGER PRIMARY KEY)")
db = Roundhouse.Db.conn()
:ok = Db.exec("BEGIN")
:ok = Db.exec("INSERT INTO widgets VALUES (9)")
1 = Db.changes()
[[9]] = Roundhouse.Db.query_all("SELECT id FROM widgets")
:ok = Db.exec("ROLLBACK")
[] = Roundhouse.Db.query_all("SELECT id FROM widgets")
^db = Roundhouse.Db.conn()
"#,
    )
    .unwrap();
    run_sqlite_app(&dir);
}

fn cached_beams(lib: &Path) -> Vec<PathBuf> {
    // The compiler and runner both change into the emitted project.
    fs::read_dir(lib.canonicalize().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_name() != "app")
        .map(|entry| entry.path().join("ebin"))
        .filter(|path| path.is_dir())
        .collect()
}

#[test]
fn relative_cache_survives_the_generated_projects_working_directory() {
    let lib = scratch::dir_in(Path::new("."), "elixir-cache");
    fs::create_dir_all(lib.join("app/ebin")).unwrap();
    let dep = lib.join("exqlite/ebin");
    fs::create_dir_all(&dep).unwrap();
    assert_eq!(cached_beams(&lib), [dep.canonicalize().unwrap()]);
}

fn run_sqlite_app(dir: &Path) {
    if let Some(lib) = std::env::var_os("ELIXIR_MATRIX_LIB") {
        let mut deps = Vec::new();
        for ebin in cached_beams(Path::new(&lib)) {
            deps.push("-pa".into());
            deps.push(ebin.into_os_string());
        }
        for (command, args) in [
            ("elixirc", &["-o", "beams", "lib"][..]),
            ("elixir", &["-pa", "beams", "read.exs"][..]),
        ] {
            let result = Command::new(command)
                .current_dir(dir)
                .args(&deps)
                .args(args)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
        return;
    }
    for args in [&["deps.get"][..], &["run", "read.exs"]] {
        let result = Command::new("mix")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "mix {args:?}\n{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
