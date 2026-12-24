//! End-to-end CRuby regression suite for:
//! 1. `ActionDispatch::IntegrationTest#session`, `#options`, and `ActionDispatch::Session#dig`.
//! 2. Cross-table `ActiveRecord::Relation#merge` ordering qualification (`merge_orders!`),
//!    `Relation#scope` / `CollectionProxy#scope`, `ActiveRecord::Base.logger`, and
//!    `ActiveRecord::DatabaseConfigurations::ConnectionUrlResolver`.
//! 3. `SafeString#html_safe` on frozen safe strings, `ActiveSupport::SafeBuffer`,
//!    `Date#next_occurring` / `#prev_occurring`, and `ActiveSupport::TimeZoneInfo#utc_to_local`.
//! 4. `Rails.application.x` / `Rails.configuration.x` / `Rails.application.config.x`
//!    shared `ConfigXProxy` with `stub(...)`, plus `eager_load!`, `reload_routes!`,
//!    and `Rails.application.routes.draw_paths`.
//! 5. Helper-module `current_page?`, `ActionController::HelperProxy#t`, and CRuby I18n
//!    subtree Hash return for dynamic keys.
//! 6. Transitive superclass carrying and ordering in `carry_included_test_helpers`.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "boards", force: :cascade do |t|
    t.string "name", null: false
    t.integer "position", null: false
  end

  create_table "cards", force: :cascade do |t|
    t.integer "board_id", null: false
    t.string "title", null: false
  end
end
"#;

const CONFIG_APPLICATION_RB: &str = r#"require_relative "boot"
require "rails/all"

module SampleApp
  class Application < Rails::Application
    config.load_defaults 8.1
    config.x.api_token = ENV["SAMPLE_API_TOKEN"] || "default-token"
  end
end
"#;

const ROUTES_RB: &str = r#"Rails.application.routes.draw do
  post "/sign_in", to: "sessions#create", as: :sign_in
  get "/dashboard", to: "sessions#show", as: :dashboard
  match "/ping", to: "sessions#ping", via: [ :get, :options ]
end
"#;

const LOCALE_YML: &str = r#"en:
  greeting: "Hello"
  reasons:
    missing: "Missing item"
    other: "Unknown reason"
"#;

const BOARD_RB: &str = r#"class Board < ApplicationRecord
  has_many :cards
  scope :ordered, -> { order(position: :desc) }
end
"#;

const CARD_RB: &str = r##"class Card < ApplicationRecord
  belongs_to :board

  def self.by_board_order
    joins(:board).merge(Board.ordered)
  end

  def self.reason_for(code)
    I18n.t("reasons.#{code}", default: I18n.t("reasons.other"))
  end
end
"##;

const NAV_HELPER_RB: &str = r#"module NavHelper
  def nav_active?(path)
    current_page?(path)
  end
end
"#;

const SESSIONS_CONTROLLER_RB: &str = r##"class SessionsController < ApplicationController
  def create
    session[:user_id] = params[:user_id].to_i
    session[:filters] = { "tab" => params[:tab].to_s }
    render plain: Rails.configuration.x.api_token.to_s
  end

  def show
    tab = session.dig(:filters, :tab)
    active = helpers.nav_active?(dashboard_path)
    render plain: "#{session[:user_id]}:#{tab}:#{active}:#{helpers.t("greeting")}"
  end

  def ping
    render plain: "pong"
  end
end
"##;

const BASE_STUB_RB: &str = r#"class BaseStubClient
  def greeting
    "from-base"
  end
end
"#;

const CHILD_STUB_RB: &str = r##"class ChildStubClient < BaseStubClient
  def full_greeting
    "#{greeting}-child"
  end
end
"##;

const TEST_HELPER_RB: &str = r#"ENV["RAILS_ENV"] ||= "test"
require_relative "../config/environment"
require "rails/test_help"
require_relative "support/base_stub_client"
require_relative "support/child_stub_client"
"#;

const PARITY_TEST_RB: &str = r##"require "test_helper"

class RuntimeParityTest < ActionDispatch::IntegrationTest
  test "session, options, merge_orders!, config.x stub, current_page?, i18n subtree, date calc, tzinfo, and transitive helper parent" do
    # 1. Integration session + Session#dig + options verb + config.x stub + current_page? + helpers.t
    Rails.configuration.x.stub(:api_token, "stubbed-secret") do
      assert_equal "stubbed-secret", Rails.application.config.x.api_token
      post sign_in_path, params: { user_id: 42, tab: "mine" }
      assert_response :success
      assert_equal "stubbed-secret", response.body
      assert_equal 42, session[:user_id]
      assert_equal "mine", session.dig(:filters, :tab)
    end
    assert_equal "default-token", Rails.configuration.x.api_token
    Rails.configuration.x.stub(:dynamic_flag, "enabled") do
      assert_equal "enabled", Rails.application.config.x.dynamic_flag
      assert_equal "enabled", Rails.application.x[:dynamic_flag]
    end
    assert_nil Rails.application.config.x.dynamic_flag

    get dashboard_path
    assert_response :success
    assert_equal "42:mine:true:Hello", response.body
    assert_equal "2026", ActionController::Base.helpers.l(Time.utc(2026, 12, 2, 15, 0, 0), format: "%Y")

    options "/ping"
    assert_response :success
    assert_equal "pong", response.body

    # 2. Cross-table Relation#merge ordering + CollectionProxy#scope + Base.logger + ConnectionUrlResolver
    b1 = Board.create!(name: "First", position: 1)
    b2 = Board.create!(name: "Second", position: 2)
    c1 = b1.cards.create!(title: "Alpha")
    c2 = b2.cards.create!(title: "Beta")
    assert_equal [ c2.id, c1.id ], Card.by_board_order.pluck(:id)
    assert_equal [ "Alpha" ], b1.cards.scope.map(&:title)
    assert_equal Rails.logger, Card.logger
    resolved = ActiveRecord::DatabaseConfigurations::ConnectionUrlResolver.new("sqlite3:///tmp/sample.sqlite3").to_hash
    assert_equal "sqlite3", resolved[:adapter]
    assert_equal "/tmp/sample.sqlite3", resolved[:database]

    # 3. Frozen SafeString#html_safe + ActiveSupport::SafeBuffer + Date#next_occurring + TimeZoneInfo#utc_to_local
    frozen_safe = "<b>ok</b>".html_safe.freeze
    assert_equal frozen_safe, frozen_safe.html_safe
    assert_equal SafeString, ActiveSupport::SafeBuffer
    assert_equal Date.new(2026, 12, 7), Date.new(2026, 12, 2).next_occurring(:monday)
    assert_equal Date.new(2026, 11, 30), Date.new(2026, 12, 2).prev_occurring(:monday)
    local_time = ActiveSupport::TimeZone["America/Sao_Paulo"].tzinfo.utc_to_local(Time.utc(2026, 12, 2, 15, 0, 0))
    assert_equal 12, local_time.hour

    # 4. Rails.application.eager_load! / reload_routes! / RouteSet.draw_paths
    assert_nil Rails.application.eager_load!
    assert_nil Rails.application.reload_routes!
    assert Rails.application.routes.draw_paths.is_a?(Array)

    # 5. CRuby I18n subtree Hash return for dynamic key ending on subtree node
    assert_equal "Missing item", Card.reason_for(:missing)
    subtree = Card.reason_for(nil)
    assert subtree.is_a?(Hash)
    assert_equal "Missing item", subtree[:missing]

    # 6. Transitive superclass carry + ordering (`ChildStubClient < BaseStubClient`)
    assert_equal "from-base-child", ChildStubClient.new.full_greeting
  end
end
"##;

#[test]
fn cruby_integration_session_relation_merge_and_runtime_parity_pass() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/application.rb", CONFIG_APPLICATION_RB)
        .write("config/routes.rb", ROUTES_RB)
        .write("config/locales/en.yml", LOCALE_YML)
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("app/controllers/sessions_controller.rb", SESSIONS_CONTROLLER_RB)
        .write("app/helpers/nav_helper.rb", NAV_HELPER_RB)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/board.rb", BOARD_RB)
        .write("app/models/card.rb", CARD_RB)
        .write("test/support/base_stub_client.rb", BASE_STUB_RB)
        .write("test/support/child_stub_client.rb", CHILD_STUB_RB)
        .write("test/test_helper.rb", TEST_HELPER_RB)
        .write("test/models/runtime_parity_test.rb", PARITY_TEST_RB)
        .run_tests(&["test/models/runtime_parity_test.rb"])
        .assert_passes();
}
