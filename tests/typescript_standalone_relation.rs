//! Exercise the Node read through the ordinary CLI, generated model and SQLite adapter.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

#[path = "support/scratch.rs"]
mod scratch;

const FLAG: &str = "--with-ar-shared-runtime";

fn fixture(extra: &str) -> PathBuf {
    let dir = scratch::dir("typescript-relation-app");
    for folder in ["app/models", "sig", "db"] {
        fs::create_dir_all(dir.join(folder)).unwrap();
    }
    fs::write(
        dir.join("app/models/application_record.rb"),
        "class ApplicationRecord < ActiveRecord::Base\n primary_abstract_class\nend",
    )
    .unwrap();
    fs::write(
        dir.join("sig/article.rbs"),
        "class Article\n def self.lookup: (Integer key) -> Article?\nend",
    )
    .unwrap();
    fs::write(
        dir.join("db/schema.rb"),
        r#"ActiveRecord::Schema.define do
  create_table :entries do |t|
    t.string :title
    t.boolean :published, null: false
  end
end"#,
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
  def self.posts
    Article.where("published = ?", 1).where("id >= ? AND id < ?", 1, 4).to_a
  end
  {extra}
end"#
        ),
    )
    .unwrap();
    dir
}

fn cli(input: &Path, out: &Path, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_roundhouse"))
        .args(["--target", "typescript"])
        .args(flags)
        .arg(input)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap()
}

fn success(out: Output) {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn linked(flags: &[&str]) -> PathBuf {
    let dir = scratch::dir("typescript-linked-read");
    success(cli(&fixture(""), &dir, flags));
    let model = fs::read_to_string(dir.join("app/models/article.ts")).unwrap();
    assert!(model.contains(r#"new $RhRelation(Article)"#), "{model}");
    assert!(
        model.contains(r#".where("id = ?", [key]).first()"#),
        "{model}"
    );
    assert!(
        model.contains(r#".where("id >= ? AND id < ?", [1, 4]).to_a()"#),
        "{model}"
    );
    assert!(model.contains("static lookup(key: number): Article | null"));
    let library = fs::read_to_string(dir.join("src/relation.ts")).unwrap();
    for method in roundhouse::lower::shared_relation::METHODS.split_whitespace() {
        let rendered = match method {
            "initialize" => "constructor".into(),
            other => other.replace('!', "_bang"),
        };
        assert!(
            library.contains(&format!("\n  {rendered}(")),
            "missing {method}"
        );
    }
    dir
}

#[test]
fn cli_links_only_bound_reads() {
    linked(&[FLAG]);
    linked(&[FLAG, "--query-optimization=off"]);
    let input = fixture("def self.unbound; Article.where(\"id = ?\", 2).maximum(:title); end");
    let out = scratch::dir("typescript-unbound");
    let errors = |flags: &[&str]| {
        let output = cli(&input, &out, flags);
        assert!(!output.status.success());
        String::from_utf8(output.stderr)
            .unwrap()
            .lines()
            .filter(|s| s.contains("relation chain stays dynamic"))
            .count()
    };
    assert_eq!(errors(&[]), 3);
    assert_eq!(errors(&[FLAG]), 1);
}

#[test]
fn optimized_reads_do_not_link_the_node_library() {
    let input = fixture("");
    fs::write(
        input.join("app/models/article.rb"),
        r#"class Article < ApplicationRecord
  self.table_name = 'entries'
  def self.count_posts; Article.where(published: true).count; end
end"#,
    )
    .unwrap();
    let normal = scratch::dir("typescript-normal-read");
    let shared = scratch::dir("typescript-optimized-read");
    success(cli(&input, &normal, &[]));
    success(cli(&input, &shared, &[FLAG]));
    assert!(!shared.join("src/relation.ts").exists());
    let model = |dir: &Path| fs::read_to_string(dir.join("app/models/article.ts")).unwrap();
    assert_eq!(model(&normal), model(&shared));
    let refused = cli(&input, &normal, &["--query-optimization=off"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--query-optimization=off requires"));
}

#[test]
#[ignore = "executes the emitted project with its Node dependencies"]
fn generated_model_reads_sqlite() {
    let dir = linked(&[FLAG, "--query-optimization=off"]);
    if let Some(deps) = std::env::var_os("ROUNDHOUSE_TYPESCRIPT_NODE_MODULES") {
        #[cfg(unix)]
        std::os::unix::fs::symlink(deps, dir.join("node_modules")).unwrap();
    } else {
        success(
            Command::new("npm")
                .args(["install", "--no-audit", "--no-fund"])
                .current_dir(&dir)
                .output()
                .unwrap(),
        );
    }
    success(
        Command::new("node")
            .args(["node_modules/typescript/bin/tsc", "--noEmit"])
            .current_dir(&dir)
            .output()
            .unwrap(),
    );
    fs::write(
        dir.join("read.ts"),
        r#"import assert from "node:assert/strict";
import { Article } from "./app/models/article.js";
import { Db } from "./src/db.js";
import { Relation, $RhRelationHost as input } from "./src/relation.js";
Db.configure(":memory:");
Db.exec("CREATE TABLE entries (id INTEGER PRIMARY KEY, title TEXT, published INTEGER NOT NULL)");
Db.exec("INSERT INTO entries VALUES (2, NULL, 0), (3, 'post', 1), (6, 'extra', 1)");
const log: string[] = [];
const prepare = Db.prepare;
Db.prepare = sql => { log.push(sql); return prepare(sql) };
assert.equal(input.is_present("\u2003"), false);
assert.equal(input.is_present([]), false);
assert.equal(input.is_present({key: 1}), true);
assert.equal(input.is_present(false), false);
assert.deepEqual(input.boolean([[false], true]), [true, true]);
assert.equal(input.text(-0), "-0.0");
assert.equal(input.text(1e-4), "0.0001");
assert.equal(input.text(-1e-7), "-1.0e-07");
assert.equal(input.text(1e20), "1.0e+20");
assert.equal(input.text(1e15), "1000000000000000");
assert.equal(input.text("1.0E7"), "1.0E7");
assert.equal(input.integer_key(1e7), 10000000n);
assert.equal(input.integer_bind(-1.7), -1n);
assert.throws(() => input.text(["post"]), TypeError);
assert.throws(() => input.text({ key: "post" }), TypeError);
assert.equal(input.integer(true), 1);
assert.equal(input.integer(false), 0);
for (const invalid of [true, false, [], {}]) {
  assert.throws(() => new Relation(Article).where({ id: input.integer_key(invalid) }).first(), TypeError);
  assert.throws(() => new Relation(Article).where("id = ?", [input.integer_bind(invalid)]).first(), TypeError);
}
assert.equal(input.integer_bind(null), 0);
assert.equal(input.integer_bind("bad"), 0);
assert.equal(input.integer_bind("-100000000000000000000"), -1e20);
const parent = new Relation(Article).where("published = ?", [1]);
const child = parent.where("id < ?", [4]);
assert.equal(log.length, 0);
assert.deepEqual(child.to_a().map(row => row.id), [3]);
assert.deepEqual(parent.to_a().map(row => row.id), [3, 6]);
const empty = parent.where("id = ?", [99]);
assert.deepEqual(empty.to_a(), []);
assert.equal(empty.first(), null);
const row = Article.lookup(2);
assert.ok(row instanceof Article);
assert.deepEqual([row.id, row.title, row.published], [2, null, false]);
assert.match(log.at(-1)!, /WHERE \(id = 2\) ORDER BY "entries"\."id" ASC LIMIT 1$/);
assert.equal(Article.lookup(99), null);
assert.deepEqual(Article.posts().map(row => row.title), ["post"]);
assert.match(log.at(-1)!, /WHERE \(published = 1\) AND \(id >= 1 AND id < 4\)$/);
Db.exec("UPDATE entries SET title = 'edited' WHERE id = 2");
assert.equal(Article.lookup(2).title, "edited");
const rows = new Relation(Article);
assert.equal(rows.where({ id: [] }).first(), null);
assert.equal(rows.where({ id: input.integer("2x") }).first().title, "edited");
assert.equal(rows.where({ id: input.integer("9".repeat(20000)) }).first(), null);
assert.deepEqual(rows.where({ id: [2,3] }).order_column("id", "ASC").limit(1).ids(), [2]);
Db.close();
"#,
    )
    .unwrap();
    success(
        Command::new("node")
            .args(["--import", "tsx", "read.ts"])
            .current_dir(dir)
            .output()
            .unwrap(),
    );
}
