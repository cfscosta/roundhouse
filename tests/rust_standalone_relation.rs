//! Compile the same method set exercised by the unmodified Ruby runtime.
use std::{path::Path, process::Command};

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

#[test]
#[ignore = "builds a standalone Cargo project for scalar hash reads and runs SQLite"]
fn scalar_conditions_and_grouped_negation() {
    let source = roundhouse::emit::rust::emit_hash_relation_library().unwrap();
    let driver = include_str!("../examples/standalone_relation/hash_driver.rs");
    run_hash_driver("standalone-hash-read", &source, driver, true);
}

#[test]
#[ignore = "builds a standalone Cargo project with serde_json"]
fn hash_iteration_handles_borrowed_keys_owned_entries_and_nested_comparisons() {
    let source = br#"
class Membership
  def self.compare(source, other)
    source.each { |k, left| other.each { |j, right| left == right } }
    source.each { |k, left| other.each { |j, right| right == left } }
    source.each { |k, left| other.each { |j, right| left != right } }
    source.each { |k, left| other.each { |j, right| right != left } }
    nil
  end
  def self.probe(source, other)
    source.each { |key, value| other.include?(key) }
    nil
  end
  def self.intersection(source, other)
    result = {}
    source.each { |key, value| result[key] = value if other.include?(key) }
    result
  end
  def self.allowed(source, names)
    source.each { |key, value| names.include?(key) }
    nil
  end
end
"#;
    let rbs = r#"
class Membership
  def self.compare: (Hash[String, untyped] source, Hash[String, untyped] other) -> nil
  def self.probe: (Hash[String, untyped] source, Hash[String, untyped] other) -> nil
  def self.intersection: (Hash[String, untyped] source, Hash[String, untyped] other) -> Hash[String, untyped]
  def self.allowed: (Hash[String, untyped] source, Array[String] names) -> nil
end
"#;
    let classes = roundhouse::runtime_src::parse_library_with_rbs(source, rbs, "membership.rb").unwrap();
    let rust = roundhouse::emit::rust::emit_library_classes(&classes).unwrap();
    let driver = r#"
fn main() {
    use serde_json::json;
    use std::collections::HashMap;
    let source = HashMap::from([("a".to_string(), json!(1)), ("b".to_string(), json!(2))]);
    let other = HashMap::from([("b".to_string(), json!(3))]);
    Membership::compare(source.clone(), other.clone());
    Membership::probe(source.clone(), other.clone());
    Membership::allowed(source.clone(), vec!["a".to_string()]);
    assert_eq!(Membership::intersection(source, other), HashMap::from([("b".to_string(), json!(2))]));
}
"#;
    run_hash_driver("hash-membership", &rust, driver, false);
}

#[test]
#[ignore = "runs the separately compiled write surface against SQLite"]
fn closed_writes_leave_the_read_only_host_unchanged() {
    let reads = roundhouse::emit::rust::emit_hash_relation_library().unwrap();
    assert!(!reads.contains("pub fn update_all("));
    assert!(!reads.contains("pub fn delete_all("));
    let source = roundhouse::emit::rust::emit_write_relation_library().unwrap();
    let driver = concat!(
        include_str!("../examples/standalone_relation/hash_driver.rs"),
        "\n",
        include_str!("../examples/standalone_relation/write_driver.rs")
    );
    run_driver("standalone-bulk-writes", &source, driver, true, "test");
}

fn run_hash_driver(name: &str, source: &str, driver: &str, seed: bool) {
    run_driver(name, source, driver, seed, "run");
}

fn run_driver(name: &str, source: &str, driver: &str, seed: bool, command: &str) {
    let dir = scratch::dir(name);
    std::fs::write(dir.join("main.rs"), format!("{source}\n{driver}")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        r#"
[package]
name = "scalar-read"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "scalar-read"
path = "main.rs"
[dependencies]
serde_json = "1"
"#,
    )
    .unwrap();
    if seed {
        run(Command::new("sqlite3")
            .current_dir(&dir)
            .args(["entries.db", include_str!("../examples/standalone_relation/seed.sql")]));
    }
    run(Command::new("cargo").current_dir(&dir).args([
        command,
        "--offline",
        "--quiet",
        "--target-dir",
        "target",
    ]));
}
