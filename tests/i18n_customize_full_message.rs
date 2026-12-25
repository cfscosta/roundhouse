//! `config.active_model.i18n_customize_full_message = true`: per-attribute and
//! per-model `format` keys under `<scope>.errors.models.<key>...` apply to
//! static validations, dynamic `errors.add(..., **opts)`, `errors.full_message`,
//! and `errors.merge!`, and are ignored when unset.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "tokens", force: :cascade do |t|
    t.string "name"
    t.string "scope"
    t.string "note"
  end
  create_table "format_onlies", force: :cascade do |t|
    t.string "code"
  end
end
"#;

const LOCALES_YML: &str = r#"en:
  activerecord:
    attributes:
      token:
        name: Application name
        scope: Permission scope
        note: Memo
    errors:
      models:
        token:
          format: "%{attribute}: %{message}"
          attributes:
            name:
              format: "%{message}"
              blank: "Enter an application name."
            scope:
              format: "%{message}"
              unknown_scope: "Unknown scope: %{key}."
        token/address:
          format: "[%{attribute}] %{message}"
          attributes:
            street:
              format: "%{message}"
        format_only:
          attributes:
            code:
              format: "%{message}"
  activemodel:
    errors:
      models:
        signup_form:
          attributes:
            title:
              format: "%{message}"
              blank: "Provide a title."
"#;

const TOKEN_RB: &str = r#"class Token < ApplicationRecord
  validates :name, presence: true
  validates :note, presence: true

  def add_bad_scope(key)
    errors.add(:scope, :unknown_scope, key: key)
  end

  def formatted_name(msg)
    errors.full_message(:name, msg)
  end

  def formatted_note(msg)
    errors.full_message(:note, msg)
  end

  def add_nested_errors
    errors.add(:"address.street", :blank)
    errors.add(:"address[0].city", :blank)
    errors.add(:"other.label", :blank)
  end

  def merge_blank_token
    other = Token.new
    other.valid?
    errors.merge!(other.errors)
  end
end
"#;

const FORM_RB: &str = r#"class SignupForm
  include ActiveModel::Model
  attr_accessor :title

  validates :title, presence: true
end
"#;

const FORMAT_ONLY_RB: &str = r#"class FormatOnly < ApplicationRecord
  def add_dynamic(min)
    errors.add(:code, :too_short, count: min)
  end
end
"#;

const APP_CONFIG_ON: &str = r#"module Dummy
  class Application < Rails::Application
    config.active_model.i18n_customize_full_message = true
  end
end
"#;

const APP_CONFIG_OFF: &str = r#"module Dummy
  class Application < Rails::Application
  end
end
"#;

#[test]
fn i18n_customize_full_message_applies_attribute_and_model_formats() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/application.rb", APP_CONFIG_ON)
        .write("config/locales/en.yml", LOCALES_YML)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/token.rb", TOKEN_RB)
        .write("app/models/signup_form.rb", FORM_RB)
        .write("app/models/format_only.rb", FORMAT_ONLY_RB)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .run_ruby(
            r#"
t = Token.new
raise "token should be invalid" if t.valid?
raise "name format=#{t.errors.inspect}" unless t.errors.include?("Enter an application name.")
raise "note model format=#{t.errors.inspect}" unless t.errors.include?("Memo: can't be blank")

# Dynamic errors.add with interpolation options respects attribute format: "%{message}"
t.add_bad_scope("admin")
raise "dynamic scope format=#{t.errors.inspect}" unless t.errors.include?("Unknown scope: admin.")

# Dynamic errors.full_message respects attribute and model formats
raise "full_message name=#{t.formatted_name('too short').inspect}" unless t.formatted_name("too short") == "too short"
raise "full_message note=#{t.formatted_note('too short').inspect}" unless t.formatted_note("too short") == "Memo: too short"

# Nested dotted/indexed attribute formats respect namespace precedence and do not fall back to top-level model format
nested = Token.new
nested.add_nested_errors
raise "nested street=#{nested.errors.inspect}" unless nested.errors.include?("can't be blank")
raise "nested city=#{nested.errors.inspect}" unless nested.errors.include?("[Address city] can't be blank")
raise "nested other=#{nested.errors.inspect}" unless nested.errors.include?("Other label can't be blank")

# Model with only format overrides (no message overrides) still applies format in dynamic errors.add
fo = FormatOnly.new
fo.add_dynamic(3)
raise "format_only=#{fo.errors.inspect}" unless fo.errors.include?("is too short (minimum is 3 characters)")

# errors.merge! applies importer's custom format
target = Token.new
target.merge_blank_token
raise "merge format=#{target.errors.inspect}" unless target.errors.include?("Enter an application name.")
raise "merge model format=#{target.errors.inspect}" unless target.errors.include?("Memo: can't be blank")

# ActiveModel::Model scope respects attribute format
f = SignupForm.new
raise "form should be invalid" if f.valid?
raise "form format=#{f.errors.inspect}" unless f.errors.include?("Provide a title.")
puts "ok"
"#,
        )
        .assert_passes();
}

#[test]
fn i18n_customize_full_message_defaults_to_disabled() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/application.rb", APP_CONFIG_OFF)
        .write("config/locales/en.yml", LOCALES_YML)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/token.rb", TOKEN_RB)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .run_ruby(
            r#"
t = Token.new
raise "token should be invalid" if t.valid?
raise "default format=#{t.errors.inspect}" unless t.errors.include?("Application name Enter an application name.")
raise "default note format=#{t.errors.inspect}" unless t.errors.include?("Memo can't be blank")
puts "ok"
"#,
        )
        .assert_passes();
}
