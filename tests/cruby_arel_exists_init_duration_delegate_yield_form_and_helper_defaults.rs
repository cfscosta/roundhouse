//! End-to-end CRuby regression suite for:
//! 1. Keeping Arel query receivers as Relations ahead of `.exists?` and across
//!    `Class.new(Model.all)` when `initialize` stores the argument in an `@ivar`
//!    refined by another instance method (e.g. `@scope.distinct`, `rows = @scope;
//!    rows.where(...)`).
//! 2. Preserving duration-unit names declared via `Data.define`, `Struct.new`,
//!    `attr_reader`/`attr_accessor`, or table columns in `duration::app_defined_units`.
//! 3. Expanding `delegate ..., to: :file` on `has_one_attached` / `has_many_attached`
//!    / `has_rich_text` targets.
//! 4. Stripping synthetic `__yieldN_` local prefixes in `form_with` route/model
//!    inference and `__yieldN` view suffixes in lazy I18n scope calculation.
//! 5. Qualifying bare route helpers inside helper method parameter defaults.
//! 6. Rewriting `form.field_id` (both static literals and dynamic attributes) and
//!    rewriting `form.object` / `form.field_id` inside partial `strict_locals`
//!    parameter defaults.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "groups", force: :cascade do |t|
    t.string "name", null: false
    t.boolean "admin", default: false, null: false
    t.string "category"
  end

  create_table "documents", force: :cascade do |t|
    t.string "title", null: false
  end

  create_table "active_storage_blobs", force: :cascade do |t|
    t.string "key", null: false
    t.string "filename", null: false
    t.string "content_type"
    t.text "metadata"
    t.string "service_name", null: false
    t.bigint "byte_size", null: false
    t.string "checksum"
    t.datetime "created_at", null: false
  end

  create_table "active_storage_attachments", force: :cascade do |t|
    t.string "name", null: false
    t.string "record_type", null: false
    t.bigint "record_id", null: false
    t.bigint "blob_id", null: false
    t.datetime "created_at", null: false
  end
end
"#;

const GROUP_RB: &str = r#"class Group < ApplicationRecord
  def self.any_admin?
    Group.where(admin: true).exists?
  end
end
"#;

const DOCUMENT_RB: &str = r#"class Document < ApplicationRecord
  has_one_attached :file

  delegate :filename, :byte_size, :content_type, to: :file
end
"#;

const GROUP_SEARCH_RB: &str = r#"class GroupSearch
  def initialize(scope, category: nil)
    @scope = scope
    @category = category
  end

  def categories
    @scope.distinct.order(:category).pluck(:category)
  end

  def matched_names
    rows = @scope
    rows = rows.where(category: @category) if @category
    rows.order(:name).pluck(:name)
  end
end
"#;

const SCHEDULE_BOARD_RB: &str = r#"class ScheduleBoard
  Row = Data.define(:label, :weeks)
  Slot = Data.define(:minutes)

  def self.summary
    row = Row.new(label: "Team", weeks: [Slot.new(minutes: 90), Slot.new(minutes: 45)])
    {
      week_count: row.weeks.length,
      total_minutes: row.weeks.sum(&:minutes),
      two_weeks_seconds: 2.weeks.to_i
    }
  end
end
"#;

const PANELS_HELPER_RB: &str = r#"module PanelsHelper
  def preview_data(url: admin_groups_path)
    { url: url }
  end
end
"#;

const ADMIN_GROUPS_CONTROLLER_RB: &str = r##"module Admin
  class GroupsController < ApplicationController
    def index
      @search = GroupSearch.new(Group.all, category: params[:category].presence)
      @preview = helpers.preview_data
      render plain: "#{@search.categories.join(",")}|#{@search.matched_names.join(",")}|#{@preview[:url]}"
    end

    def new
      @group = Group.new(name: "Starter")
    end

    def edit
      @group = Group.find(params[:id])
    end

    def create
      head :created
    end

    def update
      head :ok
    end
  end
end
"##;

const DOCS_CONTROLLER_RB: &str = r#"class DocsController < ApplicationController
  def index
  end
end
"#;

const ADMIN_FRAME_HTML_ERB: &str = r#"<section class="admin-frame">
  <%= yield %>
</section>
"#;

const ADMIN_GROUPS_NEW_HTML_ERB: &str = r#"<% group = @group %>
<%= render layout: "admin/frame" do %>
  <%= form_with model: [:admin, group] do |form| %>
    <%= render "admin/groups/text_field", form: form, attribute: :name %>
  <% end %>
<% end %>
"#;

const ADMIN_GROUPS_EDIT_HTML_ERB: &str = r#"<% group = @group %>
<%= render layout: "admin/frame" do %>
  <%= form_with model: [:admin, group] do |form| %>
    <%= render "admin/groups/text_field", form: form, attribute: :name %>
  <% end %>
<% end %>
"#;

const ADMIN_GROUPS_TEXT_FIELD_HTML_ERB: &str = r#"<%# locals: (form:, attribute:, value: form.object.public_send(attribute)) -%>
<% field_id = form.field_id(attribute) %>
<% hint_id = form.field_id(:name, :hint) %>
<div class="field" data-field-id="<%= field_id %>" data-hint-id="<%= hint_id %>">
  <%= form.text_field attribute, value: value %>
</div>
"#;

const DOCS_PAGE_HTML_ERB: &str = r#"<article class="docs-page">
  <h1><%= t(".title") %></h1>
  <%= yield %>
</article>
"#;

const DOCS_INDEX_HTML_ERB: &str = r#"<%= render layout: "docs/page" do %>
  <p>Welcome</p>
<% end %>
"#;

const LOCALE_EN_YML: &str = r#"en:
  docs:
    page:
      title: "API Reference"
"#;

const ROUTES_RB: &str = r#"Rails.application.routes.draw do
  namespace :admin do
    resources :groups, only: [:index, :new, :create, :edit, :update]
  end
  get "/docs", to: "docs#index", as: :docs
  root "docs#index"
end
"#;

const TEST_HELPER_RB: &str = r#"require "rails/test_help"

module ActiveSupport
  class TestCase
  end
end
"#;

const PARITY_TEST_RB: &str = r##"require "test_helper"
require "stringio"

class DocsControllerTest < ActionDispatch::IntegrationTest
  test "arel keeps relation before exists? and across Class.new ivar refinement" do
    refute Group.any_admin?
    Group.create!(name: "Beta", admin: false, category: "ops")
    Group.create!(name: "Alpha", admin: true, category: "eng")
    Group.create!(name: "Gamma", admin: false, category: "eng")
    assert Group.any_admin?

    get admin_groups_path(category: "eng")
    assert_response :success
    assert_equal "eng,ops|Alpha,Gamma|/admin/groups", response.body
  end

  test "Data.define duration-named members are not rewritten to ActiveSupport::Duration" do
    info = ScheduleBoard.summary
    assert_equal 2, info[:week_count]
    assert_equal 135, info[:total_minutes]
    assert_equal 1_209_600, info[:two_weeks_seconds]
  end

  test "delegate to has_one_attached forwards filename, byte_size, and content_type" do
    doc = Document.create!(title: "Spec")
    doc.file.attach(io: StringIO.new("hello world"), filename: "spec.txt", content_type: "text/plain")
    assert_equal "spec.txt", doc.filename.to_s
    assert_equal 11, doc.byte_size
    assert_equal "text/plain", doc.content_type
  end

  test "yield-specialized partials preserve form_with routes, lazy i18n scope, form.field_id, and form.object defaults" do
    get new_admin_group_path
    assert_response :success
    assert_includes response.body, 'action="/admin/groups"'
    assert_includes response.body, 'data-field-id="group_name"'
    assert_includes response.body, 'data-hint-id="group_name_hint"'
    assert_includes response.body, 'value="Starter"'

    group = Group.create!(name: "Existing", admin: false, category: "eng")
    get edit_admin_group_path(group)
    assert_response :success
    assert_includes response.body, %(action="/admin/groups/#{group.id}")
    assert_includes response.body, 'data-field-id="group_name"'
    assert_includes response.body, 'value="Existing"'

    get docs_path
    assert_response :success
    assert_includes response.body, "<h1>API Reference</h1>"
    assert_includes response.body, "<p>Welcome</p>"
  end
end
"##;

#[test]
fn arel_exists_init_duration_delegate_yield_form_and_helper_defaults() {
    let app = || {
        emit_and_run::empty_app()
            .write("db/schema.rb", SCHEMA)
            .write(
                "app/controllers/application_controller.rb",
                "class ApplicationController < ActionController::Base\nend\n",
            )
            .write(
                "app/models/application_record.rb",
                "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
            )
            .write("app/models/group.rb", GROUP_RB)
            .write("app/models/document.rb", DOCUMENT_RB)
            .write("app/models/group_search.rb", GROUP_SEARCH_RB)
            .write("app/models/schedule_board.rb", SCHEDULE_BOARD_RB)
            .write("app/helpers/panels_helper.rb", PANELS_HELPER_RB)
            .write("app/controllers/admin/groups_controller.rb", ADMIN_GROUPS_CONTROLLER_RB)
            .write("app/controllers/docs_controller.rb", DOCS_CONTROLLER_RB)
            .write("app/views/admin/_frame.html.erb", ADMIN_FRAME_HTML_ERB)
            .write("app/views/admin/groups/new.html.erb", ADMIN_GROUPS_NEW_HTML_ERB)
            .write("app/views/admin/groups/edit.html.erb", ADMIN_GROUPS_EDIT_HTML_ERB)
            .write("app/views/admin/groups/_text_field.html.erb", ADMIN_GROUPS_TEXT_FIELD_HTML_ERB)
            .write("app/views/docs/_page.html.erb", DOCS_PAGE_HTML_ERB)
            .write("app/views/docs/index.html.erb", DOCS_INDEX_HTML_ERB)
            .write("config/locales/en.yml", LOCALE_EN_YML)
            .write("config/routes.rb", ROUTES_RB)
            .write("test/test_helper.rb", TEST_HELPER_RB)
            .write("test/controllers/docs_controller_test.rb", PARITY_TEST_RB)
    };

    let (_emitted, errors) = app().emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.is_empty(), "unexpected Ruby emit errors: {errors:#?}");
    app()
        .run_tests(&["test/controllers/docs_controller_test.rb"])
        .assert_passes();
}
