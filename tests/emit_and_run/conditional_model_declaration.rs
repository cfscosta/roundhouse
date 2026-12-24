//! A declaration in a condition of a model's body, which no pass reads: an error in the app's code, a warning in a gem's.

use super::emit_and_run::real_blog;

const GEM: &str = "vendor/bundle/ruby/3.4.0/gems/flag_gem-0.1.0/lib/flag_gem.rb";

#[test]
fn an_apps_conditional_declaration_is_reported_and_a_statement_that_changes_nothing_is_not() {
    let model = "class Flag < ApplicationRecord\n  self.table_name = \"articles\"\n  self.strict_loading_by_default = false if respond_to?(:strict_loading_by_default)\n  LIMIT = 1\n  private_constant :LIMIT if ENV[\"HIDE\"]\n  abstract! if respond_to?(:abstract!)\nend\n";
    let errors = real_blog().write("app/models/flag.rb", model).check_errors();
    assert!(errors.is_empty(), "{errors:#?}");
    let scoped = model.replace("  LIMIT = 1\n", "  LIMIT = 1\n  scope :titled, -> { where(title: \"a\") } if ENV[\"TITLED\"]\n");
    let errors = real_blog().write("app/models/flag.rb", &scoped).check_errors();
    assert!(matches!(errors.as_slice(), [one] if one.contains("scope") && one.contains("in a condition")), "{errors:#?}");
}

#[test]
fn a_gems_conditional_declaration_is_no_error() {
    let errors = real_blog()
        .edit("Gemfile.lock", "    debug (1.11.1)\n", "    flag_gem (0.1.0)\n    debug (1.11.1)\n")
        .edit("Gemfile.lock", "DEPENDENCIES\n", "DEPENDENCIES\n  flag_gem\n")
        .write(".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n")
        .write("roundhouse.yml", "extensions:\n  - config/roundhouse\n")
        .write("config/roundhouse/gems.yml", "source_gems:\n  - {gem: \"flag_gem\"}\n")
        .write(GEM, "module FlagGem\n  extend ActiveSupport::Concern\n\n  included do\n    helper_method :flagged if respond_to?(:helper_method)\n  end\n\n  def flagged = true\nend\n")
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  include FlagGem\n")
        .check_errors();
    assert!(errors.is_empty(), "{errors:#?}");
}
