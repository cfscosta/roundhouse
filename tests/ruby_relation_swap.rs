//! Reference experiment. Run with cargo test --test ruby_relation_swap -- --ignored --nocapture.
#[path = "support/scratch.rs"]
mod scratch;

use roundhouse::{
    App,
    diagnostic::Severity,
    emit::{diagnostics, ruby},
    ingest::ingest_app,
    lower::arel::QueryOptimization,
    project::{self, BuildTarget},
    runtime_src::parse_library_with_rbs,
    session::analyze_and_lower_for,
};
use std::{fs, path::Path, process::Command};

const ORIGINAL: &str = include_str!("../runtime/ruby/active_record/relation.rb");
const SIGNATURES: &str = include_str!("../runtime/ruby/active_record/relation.rbs");
const SLOT: &str = "runtime/active_record/relation.rb";

fn regenerate() -> String {
    let mut library = App::new();
    library.library_classes = parse_library_with_rbs(
        ORIGINAL.as_bytes(),
        SIGNATURES,
        "runtime/ruby/active_record/relation.rb",
    )
    .unwrap();
    let relation = library
        .library_classes
        .iter()
        .find(|c| c.name.0.as_str() == "ActiveRecord::Relation")
        .unwrap();
    let count = relation.methods().count();
    let (files, messages) = diagnostics::scope(|| ruby::emit_library_for_target(&library, true));
    assert!(messages.is_empty(), "{messages:?}");
    // The emitter produces app/models files. Package them as a single runtime
    // unit, already inside active_record.rb, with the original inflector import.
    let mut result =
        String::from("# frozen_string_literal: true\nrequire_relative \"../inflector\"\n");
    let mut emitted = 0;
    for file in files
        .iter()
        .filter(|f| f.path.extension().is_some_and(|s| s == "rb"))
    {
        if file.path.ends_with("active_record/relation.rb") {
            emitted += file
                .content
                .lines()
                .filter(|l| l.starts_with("    def "))
                .count();
        }
        for line in file.content.lines() {
            if matches!(
                line,
                "require_relative \"../../../runtime/active_record\""
                    | "require_relative \"../../runtime/active_record\""
                    | "require_relative \"../../../runtime/inflector\""
            ) {
                continue;
            }
            result.push_str(line);
            result.push('\n');
        }
    }
    assert!(count > 0);
    assert_eq!(emitted, count);
    println!("Parsed and emitted {count} ActiveRecord::Relation methods");
    assert_ne!(result, ORIGINAL);
    result
}

fn application(dir: &Path) -> Vec<(String, String)> {
    for (name, body) in [
        (
            "config/routes.rb",
            "Rails.application.routes.draw do\nend\n",
        ),
        (
            "db/schema.rb",
            r#"ActiveRecord::Schema.define do
  create_table "articles" do |t|
    t.string "title"
    t.boolean "published", null: false, default: false
    t.integer "score"
    t.integer "group_id"
  end
end
"#,
        ),
        (
            "app/models/article.rb",
            r#"class Article < ActiveRecord::Base
  scope :published_rows, -> { where(published: true) }

  def get_first(id_or_ids)
    Article.published_rows.where(id: id_or_ids).where.not(id: self.id).first
  end
end
"#,
        ),
    ] {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let mut app = ingest_app(dir).unwrap();
    let (files, messages) = diagnostics::scope(|| {
        let diagnostics = analyze_and_lower_for(&mut app, BuildTarget::Ruby);
        for d in diagnostics {
            assert_ne!(d.severity, Severity::Error, "{}", d.message);
        }
        project::target_files(&app, dir, BuildTarget::Ruby).unwrap()
    });
    assert!(messages.is_empty(), "{messages:?}");
    files
}

#[test]
#[ignore = "reference experiment, requires Ruby with the CRuby scaffold gems, activerecord and sqlite3"]
fn swap_the_relation_in_one_generated_app() {
    let root = scratch::dir("ruby-relation-swap");
    println!("Experiment directory: {}", root.display());
    let (files, regenerated) =
        QueryOptimization::Off.with(|| (application(&root.join("rails")), regenerate()));
    let output = root.join("app");
    project::write_to_dir(&files, &output).unwrap();
    let path = output.join(SLOT);
    assert!(path.is_file());
    fs::write(root.join("original.rb"), ORIGINAL).unwrap();
    fs::write(root.join("regenerated.rb"), regenerated).unwrap();
    let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/ruby_relation_swap.rb");
    assert!(
        Command::new("ruby")
            .arg(runner)
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    );
}
