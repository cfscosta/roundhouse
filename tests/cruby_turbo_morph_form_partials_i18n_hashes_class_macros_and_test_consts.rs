//! End-to-end CRuby parity tests for:
//! 1. `turbo_stream.replace` / `update` with `method: :morph` (partial form, block form,
//!    and controller `render turbo_stream:`) emitting `<turbo-stream method="morph" ...>`.
//! 2. Bound form-builder partials preserving explicit `form_with scope:` field names
//!    and materializing `f` when forwarded to an unbound child partial.
//! 3. I18n YAML sequences of mappings (`t("sample.rows")`) returning symbolized Hashes
//!    with String, Symbol, Integer, Float, Boolean, Nil, and nested Array/Hash values.
//! 4. Concern `class_methods` macros combining `define_method` with block-form
//!    `validate do ... end` and `after_save { ... }` declarations.
//! 5. Test class constants referencing earlier `Struct.new(...) do ... end` constants
//!    and nested constants under dynamically required migrations.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"
ActiveRecord::Schema[8.1].define(version: 2026_01_03_000001) do
  create_table "widgets", force: :cascade do |t|
    t.string "title", null: false
    t.integer "price_cents"
    t.datetime "created_at", null: false
    t.datetime "updated_at", null: false
  end
end
"#;

const MIGRATION_RB: &str = r#"
class BackfillWidgetTags < ActiveRecord::Migration[8.1]
  class MigrationWidget < ActiveRecord::Base
    self.table_name = "widgets"
  end

  def up
    MigrationWidget.where(title: "Legacy").update_all(title: "Migrated")
  end

  def down
    MigrationWidget.where(title: "Migrated").update_all(title: "Legacy")
  end
end
"#;

const DECIMAL_PRICE_CONCERN_RB: &str = r##"
module DecimalPrice
  extend ActiveSupport::Concern

  PATTERN = /\A(\d+)(?:\.(\d{1,2}))?\z/

  def self.cents_from(text)
    m = PATTERN.match(text.to_s.strip)
    return nil unless m
    (m[1].to_i * 100) + m[2].to_s.ljust(2, "0").to_i
  end

  def self.text_from(cents)
    return "" if cents.nil?
    format("%d.%02d", cents / 100, cents % 100)
  end

  class_methods do
    def decimal_price(*names)
      names.each { |name| define_decimal_price(name) }
    end

    def install_extra_rule
      extra_rule
    end

    private

    def define_decimal_price(name)
      column = "#{name}_cents"
      typed = "@#{name}_typed"

      define_method(name) do
        instance_variable_defined?(typed) ? instance_variable_get(typed) : DecimalPrice.text_from(self[column])
      end

      define_method("#{name}=") do |text|
        instance_variable_set(typed, text.to_s)
        self[column] = text.to_s.strip.empty? ? nil : DecimalPrice.cents_from(text)
      end

      validate do
        typed_text = instance_variable_get(typed) if instance_variable_defined?(typed)
        errors.add(name, :invalid) if typed_text.present? && DecimalPrice.cents_from(typed_text).nil?
      end

      after_save { remove_instance_variable(typed) if instance_variable_defined?(typed) }
    end
  end
end
"##;

const WIDGET_RB: &str = r#"
class Widget < ApplicationRecord
  include DecimalPrice

  def self.extra_rule
    validates :title, length: { minimum: 2 }
  end

  decimal_price :price
  install_extra_rule
  validates :title, presence: true
end
"#;

const LOCALE_EN_YML: &str = r#"
en:
  sample:
    rows:
      - name: Alpha
        score: 0.97
        count: 3
        active: true
        note: ~
        tags:
          - first
          - :beta
        meta:
          owner: Ada
      - name: Beta
        score: 0.81
        count: 1
        active: false
        note: "ok"
        tags: []
        meta:
          owner: Lin
    templated:
      - :label: "Hi %{who}"
"#;

const ROUTES_RB: &str = r#"
Rails.application.routes.draw do
  resources :widgets, only: [:new, :create, :update] do
    post :inline_morph, on: :member
  end
end
"#;

const WIDGETS_CONTROLLER_RB: &str = r#"
class WidgetsController < ApplicationController
  def new
    @widget = Widget.new(title: "Starter")
  end

  def create
    @widget = Widget.new(title: params.dig(:custom_widget, :title).to_s)
    render plain: @widget.title
  end

  def update
    @widget = Widget.find(params[:id])
    respond_to do |format|
      format.turbo_stream
      format.html { render plain: @widget.title }
    end
  end

  def inline_morph
    @widget = Widget.find(params[:id])
    respond_to do |format|
      format.turbo_stream do
        render turbo_stream: turbo_stream.replace("inline_panel", method: :morph, partial: "widgets/panel", locals: { widget: @widget })
      end
    end
  end
end
"#;

const WIDGET_PANEL_PARTIAL: &str = r#"<div class="panel"><%= widget.title %></div>"#;

const WIDGET_UPDATE_TURBO_STREAM: &str = r##"<%= turbo_stream.replace "widget_panel", method: :morph, partial: "widgets/panel", locals: { widget: @widget } %>
<%= turbo_stream.update "widget_banner", method: :morph do %>
  <span>Banner: <%= @widget.title %></span>
<% end %>
<%= turbo_stream.update("widget_inline_text", method: :morph) { "Quick" } %>
<%= turbo_stream.update("widget_escaped_text", method: :morph) { "<b>hello</b>" } %>
<%= turbo_stream.update("widget_safe_text", method: :morph) { "<b>safe</b>".html_safe } %>
<%= turbo_stream.replace("outer_box", method: :morph) do %>before<%= turbo_stream.update("inner_box") do %>inside<% end %>after<% end %>
<% slot = "before" %><%= turbo_stream.update("widget_#{slot}", method: :morph) do %><% slot = "after" %><span><%= slot %></span><% end %>
"##;

const WIDGET_NEW_HTML: &str = r#"<%= form_with model: @widget, scope: :custom_widget, namespace: :editor, url: widgets_path do |f| %>
  <%= render "widgets/fields", f: f, widget: @widget %>
  <%= render "widgets/static_note", io: f, widget: @widget %>
<% end %>
"#;

const WIDGET_STATIC_NOTE_PARTIAL: &str = r#"<p class="static-note">Read-only</p>"#;

const WIDGET_FIELDS_PARTIAL: &str = r#"<%# locals: (f:, widget:) -%>
<%= render "shared/field_row", form: f, attribute: :title %>
<%= f.hidden_field :price %>
"#;

const SHARED_FIELD_ROW_PARTIAL: &str = r#"<%# locals: (form:, attribute:) -%>
<div class="row"><%= form.text_field attribute %></div>
"#;

const TEST_HELPER_RB: &str = r#"
ENV["RAILS_ENV"] ||= "test"
require_relative "../config/environment"
require "rails/test_help"

class ActiveSupport::TestCase
  parallelize(workers: 1)
end
"#;

const SUITE_TEST_RB: &str = r##"
require "test_helper"
require Rails.root.join("db/migrate/20260103000001_backfill_widget_tags")

class ParityBatchHTest < ActionDispatch::IntegrationTest
  Snapshot = Struct.new(:code, :label, keyword_init: true) do
    def healthy?
      code == :ok
    end
  end
  HEALTHY = Snapshot.new(code: :ok, label: "Green")
  MigrationWidget = BackfillWidgetTags::MigrationWidget

  test "turbo_stream method: :morph renders in template partial, template block, and controller render" do
    widget = Widget.create!(title: "Gear")

    patch widget_path(widget), as: :turbo_stream
    assert_response :success
    assert_includes response.body, '<turbo-stream method="morph" action="replace" target="widget_panel">'
    assert_includes response.body, '<div class="panel">Gear</div>'
    assert_includes response.body, '<turbo-stream method="morph" action="update" target="widget_banner">'
    assert_includes response.body, "<span>Banner: Gear</span>"
    assert_includes response.body, '<turbo-stream method="morph" action="update" target="widget_inline_text"><template>Quick</template></turbo-stream>'
    assert_includes response.body, '<turbo-stream method="morph" action="update" target="widget_escaped_text"><template>&lt;b&gt;hello&lt;/b&gt;</template></turbo-stream>'
    assert_includes response.body, '<turbo-stream method="morph" action="update" target="widget_safe_text"><template><b>safe</b></template></turbo-stream>'
    assert_includes response.body, '<turbo-stream method="morph" action="replace" target="outer_box"><template>before<turbo-stream action="update" target="inner_box"><template>inside</template></turbo-stream>after</template></turbo-stream>'
    assert_includes response.body, '<turbo-stream method="morph" action="update" target="widget_before"><template><span>after</span></template></turbo-stream>'

    post inline_morph_widget_path(widget), as: :turbo_stream
    assert_response :success
    assert_includes response.body, '<turbo-stream method="morph" action="replace" target="inline_panel">'
    assert_includes response.body, '<div class="panel">Gear</div>'
  end

  test "bound form partial keeps explicit scope and materializes f for unbound child partials" do
    get new_widget_path
    assert_response :success
    assert_includes response.body, 'name="custom_widget[title]"'
    assert_includes response.body, 'name="custom_widget[price]"'
    assert_includes response.body, 'id="editor_custom_widget_title"'
    assert_includes response.body, '<p class="static-note">Read-only</p>'
  end

  test "I18n YAML sequence of mappings returns symbolized Hashes with typed values" do
    rows = I18n.t("sample.rows")
    assert_equal 2, rows.length
    first = rows.first
    assert_equal "Alpha", first[:name]
    assert_equal 0.97, first[:score]
    assert_equal 3, first[:count]
    assert_equal true, first[:active]
    assert_nil first[:note]
    assert_equal ["first", :beta], first[:tags]
    assert_equal({ owner: "Ada" }, first[:meta])
    assert_equal false, rows.last[:active]

    key = ["sample.templated"].first
    raw = I18n.t(key, other: "x")
    assert_equal [{ label: "Hi %{who}" }], raw
    deep = I18n.t(key, who: "Ada", deep_interpolation: true)
    assert_equal [{ label: "Hi Ada" }], deep
    skipped = I18n.t(key, who: "Ada", deep_interpolation: true, skip_interpolation: true)
    assert_equal [{ label: "Hi %{who}" }], skipped
  end

  test "concern class_methods macro expands define_method alongside block validate and after_save" do
    widget = Widget.new(title: "Bolt", price: "12.50")
    assert widget.valid?
    widget.save!
    assert_equal 1250, widget.price_cents
    assert_equal "12.50", widget.price

    bad = Widget.new(title: "Broken", price: "not-a-number")
    refute bad.valid?
    assert bad.errors[:price].any?

    short = Widget.new(title: "X", price: "1.00")
    refute short.valid?
    assert short.errors[:title].any?
  end

  test "test class constants resolve earlier Struct.new constants and nested migration constants" do
    assert_equal true, HEALTHY.healthy?
    assert_equal "Green", HEALTHY.label

    Widget.create!(title: "Legacy")
    BackfillWidgetTags.new.up
    assert_equal ["Migrated"], MigrationWidget.order(:id).pluck(:title)
  end
end
"##;

#[test]
fn cruby_turbo_morph_form_partials_i18n_hashes_class_macros_and_test_consts() {
    let app = || {
        emit_and_run::empty_app()
            .write("db/schema.rb", SCHEMA)
            .write("db/migrate/20260103000001_backfill_widget_tags.rb", MIGRATION_RB)
            .write(
                "app/controllers/application_controller.rb",
                "class ApplicationController < ActionController::Base\nend\n",
            )
            .write(
                "app/models/application_record.rb",
                "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\n\n  def self.extra_rule\n    validates :title, length: { minimum: 99 }\n  end\nend\n",
            )
            .write("app/models/concerns/decimal_price.rb", DECIMAL_PRICE_CONCERN_RB)
            .write("app/models/widget.rb", WIDGET_RB)
            .write("config/locales/en.yml", LOCALE_EN_YML)
            .write("config/routes.rb", ROUTES_RB)
            .write("app/controllers/widgets_controller.rb", WIDGETS_CONTROLLER_RB)
            .write("app/views/widgets/_panel.html.erb", WIDGET_PANEL_PARTIAL)
            .write("app/views/widgets/update.turbo_stream.erb", WIDGET_UPDATE_TURBO_STREAM)
            .write("app/views/widgets/new.html.erb", WIDGET_NEW_HTML)
            .write("app/views/widgets/_fields.html.erb", WIDGET_FIELDS_PARTIAL)
            .write("app/views/widgets/_static_note.html.erb", WIDGET_STATIC_NOTE_PARTIAL)
            .write("app/views/shared/_field_row.html.erb", SHARED_FIELD_ROW_PARTIAL)
            .write("test/test_helper.rb", TEST_HELPER_RB)
            .write("test/models/parity_batch_h_test.rb", SUITE_TEST_RB)
    };

    let errors = app().check_errors();
    assert!(errors.is_empty(), "unexpected check errors: {errors:#?}");
    app()
        .run_tests(&["test/models/parity_batch_h_test.rb"])
        .assert_passes();
}

#[test]
fn class_macro_rejects_reassigned_capture_in_block_validate() {
    let errors = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write(
            "app/models/concerns/reassigned_rule.rb",
            r#"
module ReassignedRule
  extend ActiveSupport::Concern

  class_methods do
    def install_rule(flag)
      validate { errors.add(:base, :invalid) if flag }
      flag = true
    end
  end
end
"#,
        )
        .write(
            "app/models/widget.rb",
            "class Widget < ApplicationRecord\n  include ReassignedRule\n  install_rule false\nend\n",
        )
        .check_errors();
    assert!(
        errors.iter().any(|e| e.contains("reassigns `flag`")),
        "expected reassigned capture diagnostic for block validate, got: {errors:#?}"
    );
}

#[test]
fn class_macro_rejects_writes_inside_deferred_block_and_captured_collection_mutations() {
    // 1. Write to captured binding inside deferred validate block
    let write_errors = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write(
            "app/models/concerns/inner_write_rule.rb",
            r#"
module InnerWriteRule
  extend ActiveSupport::Concern

  class_methods do
    def install_rule(flag)
      validate do
        flag = true
        errors.add(:base, :invalid) if flag
      end
    end
  end
end
"#,
        )
        .write(
            "app/models/widget.rb",
            "class Widget < ApplicationRecord\n  include InnerWriteRule\n  install_rule false\nend\n",
        )
        .check_errors();
    assert!(
        write_errors.iter().any(|e| e.contains("changes a local it captures")),
        "expected inner write capture diagnostic, got: {write_errors:#?}"
    );

    // 2. In-place mutation of collection captured by deferred validate block (direct + alias)
    for body in [
        "validate { errors.add(:base, :invalid) if flags.include?(:invalid) }\n      flags << :invalid",
        "other = flags\n      validate { errors.add(:base, :invalid) if flags.include?(:invalid) }\n      other << :invalid",
    ] {
        let mut_errors = emit_and_run::empty_app()
            .write("db/schema.rb", SCHEMA)
            .write(
                "app/models/application_record.rb",
                "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
            )
            .write(
                "app/models/concerns/mutated_flags_rule.rb",
                &format!(
                    "module MutatedFlagsRule\n  extend ActiveSupport::Concern\n  class_methods do\n    def install_rule(flags)\n      {body}\n    end\n  end\nend\n"
                ),
            )
            .write(
                "app/models/widget.rb",
                "class Widget < ApplicationRecord\n  include MutatedFlagsRule\n  install_rule [:allowed]\nend\n",
            )
            .check_errors();
        assert!(
            mut_errors.iter().any(|e| e.contains("changes an Array another name holds")),
            "expected deferred collection mutation diagnostic for `{body}`, got: {mut_errors:#?}"
        );
    }

    // 3. No-mutation captured collection still expands cleanly
    let ok_errors = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write(
            "app/models/concerns/clean_flags_rule.rb",
            r#"
module CleanFlagsRule
  extend ActiveSupport::Concern

  class_methods do
    def install_rule(flags)
      validate { errors.add(:base, :invalid) if flags.include?(:invalid) }
    end
  end
end
"#,
        )
        .write(
            "app/models/widget.rb",
            "class Widget < ApplicationRecord\n  include CleanFlagsRule\n  install_rule [:allowed]\nend\n",
        )
        .check_errors();
    assert!(ok_errors.is_empty(), "clean captured collection should expand: {ok_errors:#?}");
}

#[test]
fn class_macro_applies_model_helper_override_only_after_its_definition() {
    let app = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            r#"class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class

  def self.install
    rules
  end

  def self.rules
    validates :title, length: { minimum: 99 }
  end
end
"#,
        )
        .write(
            "app/models/widget.rb",
            r#"class Widget < ApplicationRecord
  install

  def self.rules
    validates :title, length: { minimum: 2 }
  end
end
"#,
        )
        .write("test/test_helper.rb", TEST_HELPER_RB)
        .write(
            "test/models/override_order_test.rb",
            r#"require "test_helper"

class OverrideOrderTest < ActiveSupport::TestCase
  test "macro call before model override uses ancestor helper" do
    w = Widget.new(title: "TenChars12")
    refute w.valid?, "expected ancestor minimum: 99 to apply before model override"
    assert w.errors[:title].any?
  end
end
"#,
        );
    app.run_tests(&["test/models/override_order_test.rb"])
        .assert_passes();
}
