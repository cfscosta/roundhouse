//! Regressions for:
//! 1. `config/database.yml` `timeout:` and `pragmas:` exposed via
//!    `ActiveRecord::Base.connection_db_config.configuration_hash` (Symbol top-level keys).
//! 2. `config.x.*` definitions and per-environment overrides in `config/environments/*.rb`,
//!    plus file-local helper variables/lambdas in `config/application.rb`.
//! 3. `Rails.application.load_seed` running the emitted `db/seeds.rb`.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "widgets", force: :cascade do |t|
    t.string "name", null: false
  end
end
"#;

const DATABASE_YML: &str = r#"default: &default
  adapter: sqlite3
  timeout: 7500

development:
  <<: *default
  database: storage/development.sqlite3
  pragmas:
    secure_delete: true
    cache_size: -2000

test:
  <<: *default
  database: storage/test.sqlite3
  pragmas:
    secure_delete: true
"#;

const APPLICATION_RB: &str = r##"module Dummy
  class Application < Rails::Application
    build_columns = ->(name) { [ "#{name}_todo", "#{name}_done" ] }
    config.x.columns = { "main" => build_columns.call("alpha") }
    config.x.allowed_domains = %w[prod.example.com]
    config.x.static_flag = "from_app"
  end
end
"##;

const TEST_ENV_RB: &str = r#"Rails.application.configure do
  config.x.example_email = "sample@test.example.com"
  config.x.allowed_domains = %w[test.example.com]
end
"#;

const WIDGET_RB: &str = r#"class Widget < ApplicationRecord
  validates :name, presence: true

  def self.config_snapshot
    {
      email: Rails.application.config.x.example_email,
      domains: Rails.application.config.x.allowed_domains,
      columns: Rails.application.config.x.columns,
      flag: Rails.application.config.x.static_flag
    }
  end
end
"#;

const SEEDS_RB: &str = r#"Widget.find_or_create_by!(name: "seeded-widget")
"#;

#[test]
fn db_config_options_env_config_x_and_load_seed_run() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/database.yml", DATABASE_YML)
        .write("config/application.rb", APPLICATION_RB)
        .write("config/environments/test.rb", TEST_ENV_RB)
        .write("db/seeds.rb", SEEDS_RB)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/widget.rb", WIDGET_RB)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .run_ruby(
            r#"
# 1. connection_db_config.configuration_hash exposes Symbol keys, :timeout, and :pragmas
Rails.env_name = "test"
cfg = Widget.connection_db_config.configuration_hash
raise "timeout=#{cfg.inspect}" unless cfg.fetch(:timeout) == 7500
raise "pragmas=#{cfg.inspect}" unless cfg.fetch(:pragmas) == { "secure_delete" => true }
raise "adapter=#{cfg.inspect}" unless cfg.fetch(:adapter).include?("sqlite")

Rails.env_name = "development"
dev_cfg = Widget.connection_db_config.configuration_hash
raise "dev pragmas=#{dev_cfg.inspect}" unless dev_cfg.fetch(:pragmas) == { "secure_delete" => true, "cache_size" => -2000 }

# 2. config.x.* reads env-only keys, env overrides, and local lambda helpers
Rails.env_name = "test"
snap = Widget.config_snapshot
raise "example_email=#{snap.inspect}" unless snap[:email] == "sample@test.example.com"
raise "domains=#{snap.inspect}" unless snap[:domains] == ["test.example.com"]
raise "columns=#{snap.inspect}" unless snap[:columns] == { "main" => ["alpha_todo", "alpha_done"] }
raise "flag=#{snap.inspect}" unless snap[:flag] == "from_app"

# 3. Rails.application.load_seed runs db/seeds.rb
raise "expected empty before seed" unless Widget.count == 0
Rails.application.load_seed
raise "expected seeded widget" unless Widget.where(name: "seeded-widget").count == 1
Rails.application.load_seed
raise "expected idempotent seed" unless Widget.where(name: "seeded-widget").count == 1

puts "ok"
"#,
        )
        .assert_passes();
}
