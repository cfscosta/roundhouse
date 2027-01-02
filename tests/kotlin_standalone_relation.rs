//! Exercise the public opt-in and the generated JDBC read through a model.
#[path = "support/prerequisite.rs"]
mod prerequisite;
#[path = "support/scratch.rs"]
mod scratch;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const FLAG: &str = "--with-ar-shared-runtime";

fn fixture(extra: &str) -> PathBuf {
    let path = scratch::dir("kotlin-relation-app");
    for dir in ["app/models", "sig", "db"] {
        fs::create_dir_all(path.join(dir)).unwrap();
    }
    fs::write(
        path.join("app/models/application_record.rb"),
        "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend",
    )
    .unwrap();
    fs::write(
        path.join("db/schema.rb"),
        r#"ActiveRecord::Schema.define do
  create_table :entries do |t|
    t.string :title, null: false
    t.string :subtitle
    t.integer :rank, null: false
  end
end"#,
    )
    .unwrap();
    fs::write(
        path.join("sig/article.rbs"),
        "class Article\n  def self.lookup: (Integer key) -> Article?\nend",
    )
    .unwrap();
    fs::write(
        path.join("app/models/article.rb"),
        format!(
            r#"class Article < ApplicationRecord
  self.table_name = 'entries'
  def self.lookup(key)
    Article.where("id = ?", key).first
  end
  def self.featured
    Article.where("rank >= ?", 1).where("rank < ?", 3).to_a
  end
  def self.drafts
    Article.where("rank = 0").to_a
  end
  {extra}
end"#
        ),
    )
    .unwrap();
    path
}

fn cli(input: &Path, out: &Path, flags: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_roundhouse"))
        .args(["--target", "kotlin"])
        .args(flags)
        .arg(input)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap()
}

fn generated(input: &Path, flags: &[&str]) -> PathBuf {
    let out = scratch::dir("linked-kotlin-read");
    let result = cli(input, &out, flags);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let model = fs::read_to_string(out.join("src/main/kotlin/app/models/Article.kt")).unwrap();
    assert!(
        model.contains(r#"return Article.whereSql("id = ?", mutableListOf(key)).first()"#),
        "{model}"
    );
    assert!(
        model.contains(r#".whereSql("rank < ?", mutableListOf(3L)).toA()"#),
        "{model}"
    );
    out
}

#[test]
fn cli_binds_only_supported_sites() {
    let input = fixture("");
    let out = scratch::dir("rejected-kotlin-read");
    let rejected = |input: &Path, flags: &[&str]| {
        let r = cli(input, &out, flags);
        assert!(!r.status.success());
        String::from_utf8(r.stderr).unwrap()
    };
    assert!(rejected(&input, &[]).contains("relation chain stays dynamic"));
    generated(&input, &[FLAG]);
    generated(&input, &[FLAG, "--query-optimization=off"]);
    let mixed = fixture(r#"def self.other; Article.where("id = ?", 7).maximum(:title); end"#);
    let diagnostics = rejected(&mixed, &[FLAG]);
    assert_eq!(
        diagnostics.matches("relation chain stays dynamic").count(),
        1,
        "{diagnostics}"
    );
}

#[test]
fn shared_request_guards_use_ruby_truth_in_controllers() {
    let dir = scratch::dir("kotlin-guard");
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/shared_relation_matrix");
    let Some(result) = prerequisite::output_of(
        Command::new("ruby")
            .current_dir(fixtures)
            .args([
                "-r./app",
                "-e",
                r#"
          c = RelationMatrix.cases.find { |row| row.fetch("key") == "conditional-first" }
          write_app(ARGV.fetch(0), c)
        "#,
            ])
            .arg(&dir),
    ) else {
        return;
    };
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out = scratch::dir("kotlin-controller");
    let result = cli(&dir, &out, &[FLAG, "--query-optimization=off"]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let controller =
        fs::read_to_string(out.join("src/main/kotlin/app/controllers/ArticlesController.kt"))
            .unwrap();
    assert!(
        controller.contains("category != null && (category as? Boolean) != false"),
        "{controller}"
    );
    assert!(
        controller.contains("articles = articles.where("),
        "{controller}"
    );
    assert!(
        controller.contains("this.article = articles.first()"),
        "{controller}"
    );
}

#[test]
fn optimized_reads_keep_the_regular_model_and_runtime() {
    let input = fixture("");
    fs::write(
        input.join("app/models/article.rb"),
        r#"class Article < ApplicationRecord
  self.table_name = 'entries'
  def self.featured; Article.where(rank: 2).count; end
end"#,
    )
    .unwrap();
    let normal = scratch::dir("normal-kotlin-read");
    let shared = scratch::dir("optimized-kotlin-read");
    for (out, flags) in [(&normal, &[][..]), (&shared, &[FLAG][..])] {
        let result = cli(&input, out, flags);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(!out.join("src/main/kotlin/shared/Relation.kt").exists());
    }
    let model =
        |dir: &Path| fs::read_to_string(dir.join("src/main/kotlin/app/models/Article.kt")).unwrap();
    assert_eq!(model(&normal), model(&shared));
    assert!(model(&shared).contains("SELECT COUNT(*) FROM entries WHERE rank = 2"));
}

const DRIVER: &str = r#"package roundhouse

import roundhouse.shared.integer
import roundhouse.shared.integerBind
import roundhouse.shared.integerKey
import roundhouse.shared.text

fun main() {
    val longId = "9".repeat(20_000)
    check(roundhouse.shared.QueryParameter.integer(longId) == emptyList<Any?>())
    check(roundhouse.shared.QueryParameter.integer(" +1_2_3xyz") == 123L)
    // Constructing and forking a relation before opening SQLite must be lazy.
    val all = Article.where("rank >= ?", mutableListOf(0L))
    val subset = all.where("id = ?", mutableListOf(8L))
    Db.setupTestDb("CREATE TABLE entries (id INTEGER PRIMARY KEY, title TEXT NOT NULL, subtitle TEXT, rank INTEGER NOT NULL)")
    Db.exec("INSERT INTO entries VALUES (7, 'draft', NULL, 0), (8, 'post', 'sub', 2), (9, 'later', NULL, 3)")
    check(Article.where("", mutableListOf()).toA().size == 3)
    check(subset.first()?.id == 8L)
    check(all.toA().map { it.id }.sorted() == listOf(7L, 8L, 9L))
    val hit: Article = checkNotNull(Article.lookup(7L))
    check(hit.title == "draft" && hit.subtitle == null && hit.rank == 0L)
    check(Article.lookup(42L) == null)
    val (missingIds, noQueries) = Db.captureSql { Article.where(mapOf("id" to emptyList<Long>())).first() }
    check(missingIds == null && noQueries.isEmpty())
    check(Article.where(mapOf("id" to listOf(8L, 7L))).first()?.id == 7L)
    check(Article.drafts().single().id == 7L)
    val rows: MutableList<Article> = Article.featured()
    check(rows.single().id == 8L && rows.single().subtitle == "sub")
    Db.exec("UPDATE entries SET title = 'edited' WHERE id = 7")
    check(Article.lookup(7L)?.title == "edited")
    check(Article.byTitle("edited")?.id == 7L)
    Db.exec("UPDATE entries SET title = '1.0e+23' WHERE id = 7")
    check(Article.byTitle(1.0E23)?.id == 7L)
    check(Article.byTitle("1e23") == null)
    val input = roundhouse.shared.QueryParameter
    check(input.integer(true) == 1L && input.integer(false) == 0L)
    check(input.integerKey(null) == 0L && input.integerBind("abc") == 0L)
    for (number in listOf(1.0E7, 1.0E7f)) {
        check(input.integerKey(number) == 10_000_000L)
        check(input.integerBind(number) == 10_000_000L)
    }
    check(input.integer(1.0E-4f) == 0L && input.integerBind(-1.7f) == -1L)
    check(input.integerBind("1.0E7") == 1L)
    check(input.integerKey(1.0E20f) == emptyList<Any?>())
    check(input.integerBind(1.0E20f) == 1.0E20f.toDouble())
    check(input.text(1.0E7f) == "10000000.0" && input.text(-0.0) == "-0.0")
    check(input.text(Double.MIN_VALUE) == "5.0e-324" && input.text(Float.MIN_VALUE) == "1.0e-45")
    check(input.text(1.0E15) == "1.0e+15" && input.text(1125899906842624.2) == "1125899906842624.2")
    val (_, invalidSql) = Db.captureSql {
        for (invalid in listOf(true, false, listOf(1), mapOf("x" to 1))) {
            check(runCatching { Article.byKey(invalid) }.exceptionOrNull() is NoMethodError)
            check(runCatching { Article.byBind(invalid) }.exceptionOrNull() is NoMethodError)
        }
        for (invalid in listOf(listOf("Alpha"), mapOf("x" to "y"))) {
            val failure = runCatching { Article.byTitle(invalid) }.exceptionOrNull()
            check(failure is IllegalArgumentException && failure.message == "expected a scalar query parameter for to_s")
        }
    }
    check(invalidSql.isEmpty())
    val statements = mutableListOf<String>()
    val descriptor = roundhouse.shared.ModelDescriptor(Article._tableSql(), Article._columnsSql(), Article.tableName(), Article.schemaColumns()) { sql ->
        statements.add(sql)
        Article._hydrateAll(sql)
    }
    val observed = roundhouse.shared.Relation(descriptor).where("id = ?", mutableListOf(42L))
    check(statements.isEmpty())
    check(observed.first() == null)
    check(statements.single().endsWith("WHERE (id = 42) ORDER BY \"entries\".\"id\" ASC LIMIT 1"))
    val missing = Article.where("id = ?", mutableListOf(42L))
    check(missing.toA().isEmpty() && missing.first() == null)
}
"#;

#[test]
#[ignore = "builds the emitted Gradle project and executes its SQLite JDBC adapter"]
fn emitted_model_reads_sqlite() {
    let app = fixture(
        r#"def self.by_title(category)
    Article.where(title: category.to_s).first
  end
  def self.by_key(value)
    Article.where(rank: value.to_i).first
  end
  def self.by_bind(value)
    Article.where("rank = ?", value.to_i).first
  end"#,
    );
    let out = generated(&app, &[FLAG, "--query-optimization=off"]);
    fs::write(out.join("src/main/kotlin/Read.kt"), DRIVER).unwrap();
    let commands = if let Some(cp) = std::env::var_os("KOTLIN_MATRIX_CLASSPATH") {
        let mut build = Command::new("kotlinc");
        build
            .args(["-jvm-target", "17", "-cp"])
            .arg(&cp)
            .arg(out.join("src/main/kotlin"))
            .arg("-d")
            .arg(out.join("classes"));
        let mut run = Command::new("java");
        let paths = std::iter::once(out.join("classes")).chain(std::env::split_paths(&cp));
        run.arg("-cp")
            .arg(std::env::join_paths(paths).unwrap())
            .arg("roundhouse.ReadKt");
        [build, run]
    } else {
        let mut build = Command::new("gradle");
        build.args(["installDist", "--console=plain", "-q"]);
        let mut run = Command::new("java");
        run.args([
            "-cp",
            "build/install/roundhouse-app/lib/*",
            "roundhouse.ReadKt",
        ]);
        [build, run]
    };
    for mut cmd in commands {
        let result = cmd.current_dir(&out).output().unwrap();
        assert!(
            result.status.success(),
            "{cmd:?}\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
