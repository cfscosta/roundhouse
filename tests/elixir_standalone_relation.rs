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

#[test]
fn optimization_keeps_its_normal_path() {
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

[true, true] = Roundhouse.QueryInput.boolean([[false], true])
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
"#,
    )
    .unwrap();
    if let Some(lib) = std::env::var_os("ELIXIR_MATRIX_LIB") {
        let mut deps = Vec::new();
        for entry in fs::read_dir(lib).unwrap() {
            let entry = entry.unwrap();
            let ebin = entry.path().join("ebin");
            if entry.file_name() != "app" && ebin.is_dir() {
                deps.push("-pa".into());
                deps.push(ebin.into_os_string());
            }
        }
        for (command, args) in [
            ("elixirc", &["-o", "beams", "lib"][..]),
            ("elixir", &["-pa", "beams", "read.exs"][..]),
        ] {
            let result = Command::new(command)
                .current_dir(&dir)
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
            .current_dir(&dir)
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
