//! The Ruby tree loads the gems its app has, as Bundler does, not every gem it knows that is installed.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

/// The gems `runtime/gem_facades.rb` requires in the tree emitted for `app`.
fn facade_requires(app: emit_and_run::Overlay) -> Vec<String> {
    let (tree, errors) = app.emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:?}");
    let facades = std::fs::read_to_string(tree.join("runtime/gem_facades.rb")).unwrap();
    let list = facades.lines().find(|line| line.ends_with("].each do |gem_name|")).unwrap();
    list.split('"').skip(1).step_by(2).map(String::from).collect()
}

#[test]
fn a_tree_loads_the_gems_its_app_has_and_no_other_installed_one() {
    let runtime = ["nokogiri", "rails-html-sanitizer"];
    // Its lock resolves rubyzip too, for selenium-webdriver, which Bundler does not require by itself.
    assert_eq!(facade_requires(emit_and_run::real_blog()), runtime);
    let named = emit_and_run::real_blog()
        .write("app/services/tokens.rb", "# Faraday is not used here.\nclass Tokens\n  def self.read(token)\n    JWT.decode(token, nil, false)\n  end\nend\n");
    assert_eq!(facade_requires(named), ["nokogiri", "rails-html-sanitizer", "jwt"]);
    // As Bundler loads it: `request :retry` or a gem's own hooks name no constant.
    let declared = emit_and_run::real_blog()
        .edit("Gemfile.lock", "    debug (1.11.1)\n", "    debug (1.11.1)\n    faraday-retry (2.3.0)\n")
        .edit("Gemfile.lock", "DEPENDENCIES\n", "DEPENDENCIES\n  faraday-retry\n");
    assert_eq!(facade_requires(declared), ["nokogiri", "rails-html-sanitizer", "faraday/retry"]);
}
