//! Regressions for CRuby runtime parity:
//! 1. `String#titleize` / `titlecase`.
//! 2. `Date#beginning_of_day` / `Date#end_of_day` / `Date#all_day`.
//! 3. Arel runtime surface: `Arel.star.count.eq(1)`, `Arel::Attribute#gt`/`#lt`/`#not_eq`
//!    with both scalars and sibling `Arel::Attribute` columns, `Arel::Nodes::Case.new(col)`,
//!    `Arel::Nodes::Grouping.new(relation.arel).as(...)`, `Arel::SelectManager#as(...)`.
//! 4. `ActiveSupport::NumberHelper` reading `I18n.locale` and `number.*` YAML translations.
//! 5. `ActiveRecord::ErrorDetail#[]` / `#options` / `#type`, `ActiveRecord::Base#to_json(only: ...)`,
//!    and `ActiveRecord::Relation#to_json(only: ...)`.
//! 6. `Rails.application.routes.url_helpers.root_url(param: v, **Rails.application.config.action_mailer.default_url_options)`
//!    and stubbing `Rails.application.config.action_mailer.stub(:default_url_options, ...)`.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "clients", force: :cascade do |t|
    t.string "name", null: false
    t.string "secret_key"
  end
  create_table "projects", force: :cascade do |t|
    t.integer "client_id", null: false
    t.string "title", null: false
    t.datetime "starts_at"
    t.datetime "ends_at"
  end
end
"#;

const APPLICATION_RB: &str = r#"module SampleApp
  class Application < Rails::Application
    config.load_defaults 8.1
    config.i18n.default_locale = :"pt-BR"
    config.i18n.available_locales = [ :"pt-BR", :en ]
  end
end
"#;

const TEST_ENV_RB: &str = r#"Rails.application.configure do
  config.action_mailer.default_url_options = { host: "example.com" }
end
"#;

const PT_BR_YML: &str = r#"pt-BR:
  number:
    format:
      separator: ","
      delimiter: "."
    currency:
      format:
        unit: "R$"
        format: "%u %n"
        precision: 2
"#;

const CLIENT_RB: &str = r#"class Client < ApplicationRecord
  has_many :projects
  validates :name, presence: true

  scope :with_project_counts, -> {
    of_client = ->(rel) { rel.where(Project.arel_table[:client_id].eq(arel_table[:id])).select(Arel.star.count).arel }
    select(arel_table[Arel.star], of_client.call(Project.all).as("projects_count"))
  }

  def self.single_project_client_ids
    Project.group(:client_id).having(Arel.star.count.eq(1)).pluck(:client_id)
  end

  def self.case_rank_sql(ids)
    expr = ids.each_with_object(Arel::Nodes::Case.new(arel_table[:id])) do |id, node|
      node.when(id).then(id * 10)
    end
    Arel::Nodes::Grouping.new(expr).as("ranked").to_sql
  end

  def summary_label
    "client:#{name}"
  end
end
"#;

const PROJECT_RB: &str = r#"class Project < ApplicationRecord
  belongs_to :client
  validates :title, presence: true

  scope :lasting, -> { where(arel_table[:ends_at].gt(arel_table[:starts_at])) }
  scope :named_only, -> { where(arel_table[:title].not_eq(nil)) }
end
"#;

const LINK_BUILDER_RB: &str = r#"class LinkBuilder
  def self.url(item_id)
    Rails.application.routes.url_helpers.root_url(item: item_id, **Rails.application.config.action_mailer.default_url_options)
  end
end
"#;

const NUMBERS_HELPER_RB: &str = r#"module NumbersHelper
  def formatted_total(n)
    number_with_delimiter(n)
  end
end
"#;

const TEST_HELPER_RB: &str = r#"ENV["RAILS_ENV"] ||= "test"
require_relative "../config/environment"
require "rails/test_help"
"#;

const SUITE_TEST_RB: &str = r#"require "test_helper"

class RuntimeParitySuiteTest < ActiveSupport::TestCase
  test "titleize, date end_of_day, Arel, ErrorDetail, to_json(only:), and url_helpers work" do
    # 1. String#titleize
    assert_equal "Hello World", "hello_world".titleize
    assert_equal "Billing Setup", "billing-setup".titlecase
    assert_equal "Élan Vital", "élan vital".titleize

    # 2. Date#beginning_of_day / end_of_day / all_day
    day = Date.new(2026, 6, 15)
    assert_equal 0, day.beginning_of_day.hour
    assert_equal 23, day.end_of_day.hour
    assert_equal 59, day.end_of_day.min
    assert_includes day.all_day, day.beginning_of_day

    # 3. Arel: gt(other_attr), not_eq(nil), Arel.star.count.eq(1), Case.new(col), SelectManager#as, Grouping#as
    c1 = Client.create!(name: "Acme", secret_key: "top-secret")
    c2 = Client.create!(name: "Beta", secret_key: "hidden")
    t0 = Time.utc(2026, 6, 15, 10, 0, 0)
    t1 = Time.utc(2026, 6, 15, 12, 0, 0)
    Project.create!(client: c1, title: "Alpha", starts_at: t0, ends_at: t1)
    Project.create!(client: c1, title: "Zero", starts_at: t1, ends_at: t0)
    Project.create!(client: c2, title: "Solo", starts_at: t0, ends_at: t1)

    assert_equal [ "Alpha", "Solo" ], Project.lasting.named_only.order(:title).pluck(:title)
    assert_equal [ c2.id ], Client.single_project_client_ids
    counts = Client.with_project_counts.order(:name).map { |c| [ c.name, c.read_attribute("projects_count") ] }
    assert_equal [ [ "Acme", 2 ], [ "Beta", 1 ] ], counts
    assert_includes Client.case_rank_sql([ c1.id ]), "CASE clients.id WHEN #{c1.id} THEN #{c1.id * 10} END"
    assert_equal "NOT (clients.id = 1)", Client.arel_table[:id].eq(1).not.to_sql
    assert_includes Project.where(client_id: c1.id).arel.exists.eq(false).to_sql, "EXISTS ("

    # 4. ErrorDetail#[] / #options / #type + Base#to_json / Relation#to_json options
    invalid = Client.new(name: "")
    refute invalid.valid?
    assert_equal [ :blank ], invalid.errors.details[:name].pluck(:error)
    assert_equal [ {} ], invalid.errors.where(:name).map(&:options)

    json = c1.to_json(only: %i[name])
    assert_includes json, "Acme"
    refute_includes json, "top-secret"
    scalar_json = c1.to_json(only: :name)
    assert_equal "{\"name\":\"Acme\"}", scalar_json
    except_json = c1.to_json(except: :secret_key, methods: :summary_label)
    assert_includes except_json, "\"summary_label\":\"client:Acme\""
    refute_includes except_json, "top-secret"
    include_json = c1.to_json(only: :name, include: { projects: { only: :title } })
    assert_includes include_json, "\"projects\":"
    assert_includes include_json, "\"Alpha\""
    rel_json = Client.where(id: c1.id).to_json(except: %i[secret_key])
    assert_includes rel_json, "Acme"
    refute_includes rel_json, "top-secret"

    # 5. root_url with **Rails.application.config.action_mailer.default_url_options, fragment ordering, and stubbing
    assert_equal "http://example.com/?item=42", LinkBuilder.url(42)
    assert_equal "/?ref=mail#details", RouteHelpers._append_extra_query("/#details", { ref: "mail" }, true)
    Rails.application.config.action_mailer.stub(:default_url_options, { host: "app.example.org", protocol: "https" }) do
      assert_equal "https://app.example.org/?item=42", LinkBuilder.url(42)
    end
    assert_equal "http://example.com/?item=42", LinkBuilder.url(42)
  end
end
"#;

const HELPER_TEST_RB: &str = r#"require "test_helper"

class NumbersHelperTest < ActionView::TestCase
  test "number_with_delimiter and number_to_currency use active I18n locale format" do
    assert_equal "12.345", formatted_total(12_345)
    assert_equal "12,345", number_with_delimiter(12_345, locale: :en)
    assert_equal "R$ 1.234,50", number_to_currency(1234.5)
    assert_equal "-R$ 1.234,50", number_to_currency(-1234.5)
    assert_equal "$1,234.50", number_to_currency(1234.5, locale: :en)
  end
end
"#;

#[test]
fn cruby_runtime_arel_titleize_locale_numbers_and_json_pass() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/application.rb", APPLICATION_RB)
        .write("config/environments/test.rb", TEST_ENV_RB)
        .write("config/locales/pt-BR.yml", PT_BR_YML)
        .write("config/routes.rb", "Rails.application.routes.draw do\n  root \"home#index\"\nend\n")
        .write(
            "app/controllers/home_controller.rb",
            "class HomeController < ApplicationController\n  def index\n    render plain: \"ok\"\n  end\nend\n",
        )
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/client.rb", CLIENT_RB)
        .write("app/models/project.rb", PROJECT_RB)
        .write("app/models/link_builder.rb", LINK_BUILDER_RB)
        .write("app/helpers/numbers_helper.rb", NUMBERS_HELPER_RB)
        .write("test/test_helper.rb", TEST_HELPER_RB)
        .write("test/models/runtime_parity_suite_test.rb", SUITE_TEST_RB)
        .write("test/helpers/numbers_helper_test.rb", HELPER_TEST_RB)
        .run_tests(&[
            "test/models/runtime_parity_suite_test.rb",
            "test/helpers/numbers_helper_test.rb",
        ])
        .assert_passes();
}
