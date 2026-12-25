//! #2705: a controller hands a has_many constructor its attributes in a variable.
//! `tests/support/controller_build_hash_var_app.rs` holds the app and the script, `tests/spinel_toolchain/controller_build_hash_var.rs` its Spinel run.

use super::controller_build_hash_var_app::{app, SCRIPT};

#[test]
fn a_controllers_has_many_constructor_takes_attributes_in_a_variable() {
    let run = app().run_ruby(&format!("require_relative \"app/controllers/builds_controller\"\n{SCRIPT}"));
    run.assert_passes();
    assert!(run.stdout.contains("controller build hash var passed"), "{}", run.stdout);
}

/// The Spinel reader answers an Array, which has no `create!`: no call is left on it, but for a variable that may hold a
/// params object.
#[test]
fn only_a_variable_proved_a_hash_is_merged() {
    let emitted = |app: super::emit_and_run::Overlay| {
        let (tree, errors) = app.emit(roundhouse::project::BuildTarget::Spinel);
        assert!(errors.is_empty(), "{errors:#?}");
        std::fs::read_to_string(tree.join("app/controllers/builds_controller.rb")).expect("controller")
    };
    let src = emitted(app());
    for call in ["comments.build(", "comments.create(", "comments.create!("] {
        assert!(!src.contains(call), "`{call}` left on the reader:\n{src}");
    }
    let looped = emitted(app().write(
        "app/controllers/builds_controller.rb",
        r#"class BuildsController < ApplicationController
  def copied
    @article = Article.first
    attributes = { commenter: "h", body: "h" }
    [1, 2].each do |_i|
      @article.comments.create!(attributes)
      attributes = params.require(:comment).permit(:commenter, :body)
    end
    head :ok
  end
end
"#,
    ));
    assert!(looped.contains("@article.comments.create!(attributes)"), "{looped}");
}
