use super::inclusion_live_list_contract as shared;

#[test]
fn another_owners_changing_list_is_asked_on_ruby() {
    let warnings = shared::app().ingest_warnings();
    assert!(!warnings.iter().any(|w| w.contains("validates ")), "{warnings:#?}");
    let run = shared::app().run_ruby(&format!("Db.configure(\":memory:\")\nSchema.statements.each {{ |sql| Db.exec(sql) }}\n{}", shared::SCRIPT));
    run.assert_passes();
    assert!(run.stdout.contains("live in: passed"), "{}", run.stdout);
}

/// A model's constant is emitted for a typed target, but not where another model can read it.
#[test]
fn a_typed_target_refuses_a_list_read_when_the_validation_runs() {
    let app = || {
        super::emit_and_run::real_blog()
            .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  validates :title, exclusion: { in: Comment::KINDS }\n")
            .edit(
                "app/models/comment.rb",
                "class Comment < ApplicationRecord\n",
                "class Comment < ApplicationRecord\n  KINDS = %w[tool form].freeze\n\n  def self.kind?(kind)\n    kinds = KINDS\n    kinds.include?(kind)\n  end\n\n",
            )
    };
    for target in [roundhouse::project::BuildTarget::Rust, roundhouse::project::BuildTarget::Swift, roundhouse::project::BuildTarget::Elixir] {
        let (_emitted, errors) = app().emit(target);
        assert!(errors.iter().any(|e| e.contains("validates in:")), "{target:?}: {errors:#?}");
    }
    let (_emitted, errors) = app().emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
}
