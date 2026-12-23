#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

#[test]
fn data_factory_constants_and_utf16_encodings_resolve_and_run() {
    let run = emit_and_run::real_blog()
        .write(
            "app/models/catalog_entry.rb",
            r##"class CatalogEntry
  Row = Data.define(:id, :title) do
    const_set(:COLUMNS, %i[id title].freeze)

    def label
      "#{id}:#{title}"
    end
  end

  def self.columns
    Row::COLUMNS
  end

  def instance_columns
    Row::COLUMNS
  end

  def self.utf16_bytes(text)
    text.encode(::Encoding::UTF_16BE).bytesize +
      text.encode(::Encoding::UTF_16LE).bytesize +
      text.encode(::Encoding::UTF_32BE).bytesize +
      text.encode(::Encoding::UTF_32LE).bytesize +
      text.encode(::Encoding::ISO_8859_1).bytesize
  end
end
"##,
        )
        .run_ruby(
            r##"
raise "cols" unless CatalogEntry.columns == [:id, :title]
raise "inst_cols" unless CatalogEntry.new.instance_columns == [:id, :title]
raise "bytes" unless CatalogEntry.utf16_bytes("ab") == 26
"##,
        );
    run.assert_passes();
}

#[test]
fn nested_superclass_hoisted_across_multi_opening_cycle() {
    let run = emit_and_run::real_blog()
        .write(
            "app/models/journal.rb",
            r#"class Journal
  class Error < StandardError; end
  CONFLICT_TYPES = [Writer::Conflict].freeze

  def self.conflict_class
    CONFLICT_TYPES.first
  end
end
"#,
        )
        .write(
            "app/models/journal/writer.rb",
            r#"class Journal
  class Writer
    class Conflict < Journal::Error; end
  end
end
"#,
        )
        .run_ruby(
            r##"
raise "inherit" unless Journal.conflict_class < Journal::Error
raise "name" unless Journal.conflict_class.name == "Journal::Writer::Conflict"
"##,
        );
    run.assert_passes();
}

#[test]
fn rooted_parent_does_not_trigger_nested_superclass_hoist() {
    let run = emit_and_run::real_blog()
        .write("app/models/top_error.rb", "class TopError < StandardError; end\n")
        .write(
            "app/models/vault.rb",
            r#"class Vault
  class TopError < StandardError; end
  ENTRIES = [Writer::Entry].freeze
end
"#,
        )
        .write(
            "app/models/vault/writer.rb",
            r#"class Vault
  class Writer
    class Entry < ::TopError; end
  end
end
"#,
        )
        .run_ruby(
            r##"
raise "parent" unless Vault::Writer::Entry.superclass == ::TopError
raise "distinct" unless Vault::TopError != ::TopError
"##,
        );
    run.assert_passes();
}

#[test]
fn method_mediated_later_const_read_blocks_nested_superclass_hoist() {
    let (emitted, errors) = emit_and_run::real_blog()
        .write(
            "app/models/ledger.rb",
            r#"class Ledger
  CODE = 42

  class BaseError < StandardError
    def self.default_code
      CODE
    end

    DEFAULT = default_code
  end

  TYPES = [Writer::Entry].freeze
end
"#,
        )
        .write(
            "app/models/ledger/writer.rb",
            r#"class Ledger
  class Writer
    class Entry < Ledger::BaseError; end
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let ledger = std::fs::read_to_string(emitted.join("app/models/ledger.rb"))
        .expect("ledger.rb");
    let code_pos = ledger.find("CODE = 42").expect("CODE missing");
    let base_pos = ledger.find("class BaseError").expect("BaseError missing");
    assert!(
        code_pos < base_pos,
        "BaseError reading later-opening CODE via class method must not be hoisted before CODE:\n{ledger}"
    );
}

#[test]
fn two_level_controller_hierarchy_boots_without_views_cycle() {
    let (emitted, errors) = emit_and_run::real_blog()
        .write(
            "config/routes.rb",
            r#"Rails.application.routes.draw do
  root "articles#index"
  resources :articles
  namespace :admin do
    resources :items, only: [:index]
  end
end
"#,
        )
        .write(
            "app/controllers/application_controller.rb",
            r#"class ApplicationController < ActionController::Base
  def render_denied
    render "shared/denied", status: :forbidden
  end
end
"#,
        )
        .write(
            "app/controllers/admin/base_controller.rb",
            r#"module Admin
  class BaseController < ApplicationController
  end
end
"#,
        )
        .write(
            "app/controllers/admin/items_controller.rb",
            r#"module Admin
  class ItemsController < BaseController
    LABEL = "admin-items"

    def index
      render plain: LABEL
    end
  end
end
"#,
        )
        .write("app/views/shared/denied.html.erb", "<p><%= Admin::ItemsController::LABEL %></p>\n")
        .write("app/views/admin/items/index.html.erb", "<p>items</p>\n")
        .emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{}", errors.join("\n"));

    let app_ctrl = std::fs::read_to_string(emitted.join("app/controllers/application_controller.rb"))
        .expect("application_controller.rb");
    assert!(
        !app_ctrl.contains("require_relative \"../views\""),
        "base controller with subclasses must not require app/views:\n{app_ctrl}"
    );

    let main = emitted.join("main").display().to_string();
    let items_ctrl = emitted.join("app/controllers/admin/items_controller").display().to_string();
    let output = emit_and_run::ruby()
        .arg("-e")
        .arg(format!(
            "require {main:?}\nrequire {items_ctrl:?}\nraise 'sub' unless Admin::ItemsController < Admin::BaseController\nraise 'base' unless Admin::BaseController < ApplicationController\n"
        ))
        .env("BLOG_DB", ":memory:")
        .output()
        .expect("spawn ruby");
    assert!(
        output.status.success(),
        "boot failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
