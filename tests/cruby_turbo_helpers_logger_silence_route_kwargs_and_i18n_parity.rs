//! End-to-end CRuby regression suite for:
//! 1. `ActionView::ViewHelpers.turbo_refreshes_with`, `turbo_page_requires_reload`,
//!    and dynamic `turbo_frame_tag` with splatted `**attributes`, record `dom_id`,
//!    and block capture.
//! 2. `ActiveSupport::Logger.new` with Ruby `Logger` args/kwargs (`level:`,
//!    `progname:`, `formatter:`), severity gating, `silence`, and
//!    `Rails::Logger#silence` / `ActiveSupport::TaggedLogging#silence`.
//! 3. CRuby `RouteHelpers` accepting path segments by keyword (e.g.
//!    `edit_item_path(id: 0)` and `edit_item_path(id: record)`) while still
//!    raising `ActionController::UrlGenerationError` when a required segment is
//!    omitted.
//! 4. `ActiveRecord::Base#assign_attributes` accepting generated `*Params` and
//!    permitted `ActionController::Parameters` while rejecting unpermitted
//!    parameters and plain Arrays.
//! 5. Template `<%# locals: (page:, message: t("error_pages.show.#{page}.message")) -%>`
//!    defaults rendered with `locals: { page: page, message: message }.compact`.
//! 6. `I18n.t(key, default: nil)` and `default: [:missing, nil]` returning `nil`
//!    on CRuby instead of a missing-translation string or exception.
//! 7. YAML sequence translations containing `~` (null), such as
//!    `date.month_names`, returning a nullable Array with `nil` preserved.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "items", force: :cascade do |t|
    t.string "name", null: false
  end
end
"#;

const ITEM_RB: &str = r#"class Item < ApplicationRecord
  def self.description_of(key)
    I18n.t("catalog.items.#{key}.description", default: nil)
  end

  def self.description_with_chain(key)
    I18n.t("catalog.items.#{key}.description", default: [:"catalog.items.fallback.description", nil])
  end

  def self.description_with_missing_chain(key)
    I18n.t("catalog.items.#{key}.description", default: [:"catalog.items.absent.description", nil])
  end

  def self.description_with_leading_nil(key)
    I18n.t("catalog.items.#{key}.description", default: [nil, "Leading nil fallback"])
  end

  def self.month_name(index)
    I18n.t("date.month_names")[index]
  end

  def self.month_names_all
    I18n.t("date.month_names")
  end
end
"#;

const ITEMS_CONTROLLER_RB: &str = r#"class ItemsController < ApplicationController
  def index
    @item = Item.first
    @frame_attrs = {
      class: "live-results",
      target: "_top",
      data: { controller: "frame-loader", action: "turbo:frame-load->frame-loader#ready" }
    }
  end

  def show
    @item = Item.find(params[:id])
    render plain: "show #{@item.id}"
  end

  def edit
    @item = Item.find(params[:id])
    render plain: "edit #{@item.id}"
  end

  def update
    @item = Item.find(params[:id])
    @item.assign_attributes(item_params)
    @item.save!
    render plain: @item.name
  end

  def missing
    render_error_page(:not_found, status: :not_found, message: params[:custom].presence)
  end

  private

  def item_params
    params.require(:item).permit(:name)
  end

  def render_error_page(page, status:, message: nil)
    render "error_pages/show", status: status, locals: { page: page, message: message }.compact
  end
end
"#;

const LAYOUT_HTML_ERB: &str = r#"<!DOCTYPE html>
<html>
  <head><%= yield :head %></head>
  <body><%= yield %></body>
</html>
"#;

const ITEMS_INDEX_HTML_ERB: &str = r#"<% content_for :head, turbo_refreshes_with(method: :morph, scroll: :preserve) %>
<%= turbo_frame_tag "items-list", **@frame_attrs do %>
  <p class="item-body">Frame content</p>
<% end %>
<% if @item %>
  <%= turbo_frame_tag @item, :card, class: "record-frame" %>
<% end %>
"#;

const ERROR_PAGES_SHOW_HTML_ERB: &str = r#"<%# locals: (page:, message: t("error_pages.show.#{page}.message")) -%>
<h1 class="error-title"><%= t("error_pages.show.#{page}.title") %></h1>
<p class="error-message"><%= message %></p>
"#;

const LOCALE_EN_YML: &str = r#"en:
  date:
    month_names:
      - ~
      - January
      - February
      - March
  catalog:
    items:
      known:
        description: "Known description"
      fallback:
        description: "Fallback description"
  error_pages:
    show:
      not_found:
        title: "Not Found"
        message: "The page could not be found."
"#;

const ROUTES_RB: &str = r#"Rails.application.routes.draw do
  resources :items, only: [:index, :show, :edit, :update]
  get "/accounts/:account_id/items/:id", to: "items#edit", defaults: { id: "latest" }, as: :account_item
  get "/missing", to: "items#missing", as: :missing
  root "items#index"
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
require "tmpdir"

class ItemsControllerTest < ActionDispatch::IntegrationTest
  test "turbo helpers render refreshes meta tags and splatted turbo_frame_tag" do
    item = Item.create!(name: "Initial")
    get items_path
    assert_response :success
    assert_includes response.body, '<meta name="turbo-refresh-method" content="morph">'
    assert_includes response.body, '<meta name="turbo-refresh-scroll" content="preserve">'
    assert_includes response.body, 'id="items-list"'
    assert_includes response.body, 'class="live-results"'
    assert_includes response.body, 'target="_top"'
    assert_includes response.body, 'data-controller="frame-loader"'
    assert_includes response.body, "<p class=\"item-body\">Frame content</p>\n</turbo-frame>"
    assert_includes response.body, %(id="card_item_#{item.id}")
    assert_nil ActionView::ViewHelpers.turbo_page_requires_reload
    assert_includes ActionView::ViewHelpers.content_for_get(:head).to_s, '<meta name="turbo-visit-control" content="reload">'
    class_frame = ActionView::ViewHelpers.turbo_frame_tag(Item, src: item).to_s
    assert_includes class_frame, 'id="new_item"'
    assert_includes class_frame, %(src="/items/#{item.id}")

    assert_equal '<turbo-frame id="empty-bool"></turbo-frame>', ActionView::ViewHelpers.turbo_frame_tag("empty-bool") { false }.to_s
    assert_equal '<turbo-frame id="empty-int"></turbo-frame>', ActionView::ViewHelpers.turbo_frame_tag("empty-int") { 42 }.to_s
    assert_equal '<turbo-frame id="safe-ok"><b>ok</b></turbo-frame>', ActionView::ViewHelpers.turbo_frame_tag("safe-ok") { SafeString.new("<b>ok</b>") }.to_s
    tainted_frame = ActionView::ViewHelpers.turbo_frame_tag("tainted") do
      buf = SafeString.new("<b>ok</b>")
      buf.sub!("ok", "<script>x</script>")
      buf
    end.to_s
    refute_includes tainted_frame, "<script>"
    assert_includes tainted_frame, "&lt;script&gt;"
  end

  test "ActiveSupport::Logger kwargs and silence and Rails.logger.silence" do
    buf = StringIO.new
    logger = ActiveSupport::Logger.new(buf, level: :warn)
    logger.info("skipped_info")
    logger.warn("kept_warn")
    refute_includes buf.string, "skipped_info"
    assert_includes buf.string, "kept_warn"

    logger.silence(::Logger::FATAL) do
      logger.error("silenced_error")
      logger.fatal("kept_fatal")
    end
    refute_includes buf.string, "silenced_error"
    assert_includes buf.string, "kept_fatal"
    assert_equal ::Logger::WARN, logger.level

    buf2 = StringIO.new
    logger2 = ActiveSupport::Logger.new(buf2, 0, 1024)
    logger2.info("two_pos_args_ok")
    assert_includes buf2.string, "two_pos_args_ok"

    tagged = ActiveSupport::TaggedLogging.new(logger2)
    tagged.silence(::Logger::ERROR) do
      tagged.warn("tagged_silenced")
      tagged.error("tagged_kept")
    end
    refute_includes buf2.string, "tagged_silenced"
    assert_includes buf2.string, "tagged_kept"

    before_lvl = Rails.logger.level
    broadcast_buf = StringIO.new
    broadcast_target = ActiveSupport::Logger.new(broadcast_buf, level: :info)
    Rails.logger.broadcast_to(broadcast_target)
    begin
      Rails.logger.silence(::Logger::ERROR) do
        assert_equal 3, Rails.logger.level
        Rails.logger.info("broadcast_silenced_info")
        Rails.logger.error("broadcast_kept_error")
      end
      refute_includes broadcast_buf.string, "broadcast_silenced_info"
      assert_includes broadcast_buf.string, "broadcast_kept_error"
    ensure
      Rails.logger.stop_broadcasting_to(broadcast_target)
    end
    assert_equal before_lvl, Rails.logger.level

    # Primary delivery honors lowered silence level even when shared @level is stricter.
    captured_lines = []
    Rails.logger.level = :fatal
    begin
      Rails.singleton_class.alias_method :_test_orig_log_line, :log_line
      Rails.define_singleton_method(:log_line) { |line| captured_lines << line }
      Rails.logger.silence(:error) do
        assert_equal true, Rails.logger.error?
        Rails.logger.error("lowered_silence_kept")
      end
      assert_equal 4, Rails.logger.level
      assert_equal ["[rails] ERROR lowered_silence_kept"], captured_lines
    ensure
      Rails.singleton_class.alias_method :log_line, :_test_orig_log_line
      Rails.singleton_class.remove_method :_test_orig_log_line
      Rails.logger.level = before_lvl
    end

    # File-backed logger: synchronous writes (shift_age = 0) and rotation (shift_age > 0).
    Dir.mktmpdir do |dir|
      sync_path = File.join(dir, "sync.log")
      sync_logger = ActiveSupport::Logger.new(sync_path, 0, 1024)
      begin
        sync_logger.info("sync_visible_immediately")
        assert_includes File.read(sync_path), "sync_visible_immediately"
      ensure
        sync_logger.close
      end

      rot_path = File.join(dir, "rot.log")
      rot_logger = ActiveSupport::Logger.new(rot_path, 2, 32)
      begin
        rot_logger.info("a" * 40)
        rot_logger.info("b" * 40)
        assert_includes Dir.children(dir), "rot.log.0"
      ensure
        rot_logger.close
      end

      # Stream recovers after a failed rotation rename (e.g. obstacle directory at .0).
      rec_path = File.join(dir, "rec.log")
      obstacle = "#{rec_path}.0"
      Dir.mkdir(obstacle)
      rec_logger = ActiveSupport::Logger.new(rec_path, 2, 32)
      begin
        rec_logger.info("x" * 20)
        assert_raises(SystemCallError) { rec_logger.info("y" * 40) }
        Dir.rmdir(obstacle)
        rec_logger.info("recovered_after_obstacle")
        assert_includes File.read(rec_path), "recovered_after_obstacle"
      ensure
        rec_logger.close
      end

      # Explicitly closed rotating logger stays closed and does not recreate a removed file.
      closed_path = File.join(dir, "closed.log")
      closed_logger = ActiveSupport::Logger.new(closed_path, 2, 32)
      closed_logger.info("before_close")
      closed_logger.close
      File.delete(closed_path)
      closed_logger.info("after_close")
      refute File.exist?(closed_path)
    end
  end

  test "RouteHelpers accept keyword segments and raise UrlGenerationError when missing" do
    item = Item.create!(name: "RouteItem")
    assert_equal "/items/0/edit", RouteHelpers.edit_item_path(id: 0)
    assert_equal "/items/#{item.id}/edit", RouteHelpers.edit_item_path(id: item)
    assert_equal "/items/9/edit", RouteHelpers.edit_item_path(9)
    assert_equal "/items/4/edit?tab=details", RouteHelpers.edit_item_path(id: 4, tab: "details")
    assert_equal "/accounts/1/items/latest", RouteHelpers.account_item_path(1)
    assert_equal "/accounts/1/items/7", RouteHelpers.account_item_path(account_id: 1, id: 7)

    assert_raises(ActionController::UrlGenerationError) do
      RouteHelpers.edit_item_path
    end
  end

  test "assign_attributes accepts generated Params and permitted Parameters and rejects invalid inputs" do
    item = Item.create!(name: "Before")
    patch item_path(item), params: { item: { name: "Renamed" } }
    assert_response :success
    assert_equal "Renamed", response.body
    assert_equal "Renamed", Item.find(item.id).name

    permitted = ActionController::Parameters.new(name: "FromParams").permit(:name)
    item.assign_attributes(permitted)
    assert_equal "FromParams", item.name

    unpermitted = ActionController::Parameters.new(name: "Blocked")
    assert_raises(ActiveModel::ForbiddenAttributesError) do
      item.assign_attributes(unpermitted)
    end

    assert_raises(ArgumentError) do
      item.assign_attributes(["name", "Bad"])
    end
  end

  test "template strict locals default applies with locals compact" do
    get missing_path
    assert_response :not_found
    assert_includes response.body, "Not Found"
    assert_includes response.body, "The page could not be found."

    get missing_path(custom: "Custom explanation")
    assert_response :not_found
    assert_includes response.body, "Custom explanation"
    refute_includes response.body, "The page could not be found."
  end

  test "I18n default nil and nullable YAML sequences" do
    assert_equal "Known description", Item.description_of(:known)
    assert_nil Item.description_of(:missing)
    assert_equal "Fallback description", Item.description_with_chain(:missing)
    assert_nil Item.description_with_missing_chain(:missing)
    assert_equal "Leading nil fallback", Item.description_with_leading_nil(:missing)

    assert_equal [nil, "January", "February", "March"], Item.month_names_all
    assert_equal "January", Item.month_name(1)
    assert_nil Item.month_name(0)
  end
end
"##;

#[test]
fn turbo_helpers_logger_silence_route_kwargs_params_and_i18n_parity() {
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
            .write("app/models/item.rb", ITEM_RB)
            .write("app/controllers/items_controller.rb", ITEMS_CONTROLLER_RB)
            .write("app/views/layouts/application.html.erb", LAYOUT_HTML_ERB)
            .write("app/views/items/index.html.erb", ITEMS_INDEX_HTML_ERB)
            .write("app/views/error_pages/show.html.erb", ERROR_PAGES_SHOW_HTML_ERB)
            .write("config/locales/en.yml", LOCALE_EN_YML)
            .write("config/routes.rb", ROUTES_RB)
            .write("test/test_helper.rb", TEST_HELPER_RB)
            .write("test/controllers/items_controller_test.rb", PARITY_TEST_RB)
    };

    let errors = app().check_errors();
    assert!(errors.is_empty(), "unexpected check errors: {errors:#?}");
    app()
        .run_tests(&["test/controllers/items_controller_test.rb"])
        .assert_passes();
}
