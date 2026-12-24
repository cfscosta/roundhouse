//! Symbol `message:` keys on validations (presence, comparison, inclusion) and
//! custom `on: :context` validation contexts (`valid?(:ctx)` / `save!(context: :ctx)`).

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "clients", force: :cascade do |t|
    t.string "name", null: false
  end
  create_table "projects", force: :cascade do |t|
    t.integer "client_id"
    t.date "starts_on"
    t.date "ends_on"
    t.string "reason"
  end
end
"#;

const LOCALES_YML: &str = r#"en:
  activerecord:
    errors:
      messages:
        required: "must be chosen"
      models:
        project:
          attributes:
            ends_on:
              before_start: "cannot be before start (%{count})"
  activemodel:
    errors:
      messages:
        blank: "cannot be empty"
"#;

const CLIENT_RB: &str = r#"class Client < ApplicationRecord
end
"#;

const PROJECT_RB: &str = r#"class Project < ApplicationRecord
  belongs_to :client, optional: true

  validates :client, presence: { message: :required }
  validates :ends_on, comparison: { greater_than_or_equal_to: :starts_on, message: :before_start }, if: :starts_on?
  validates :reason, presence: true, on: :reason
  validates :starts_on, presence: true, on: :create

  def record_reason!(text)
    assign_attributes(reason: text)
    save!(context: :reason)
  end
end
"#;

const FORM_RB: &str = r#"class RoleForm
  include ActiveModel::Model
  include ActiveModel::Attributes

  attribute :role, :string
  attribute :note, :string
  validates :role, inclusion: { in: %w[lead member], message: :blank }
  validates :note, presence: true, on: :audit
end
"#;

#[test]
fn symbol_messages_and_custom_validation_context_run() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/locales/en.yml", LOCALES_YML)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/client.rb", CLIENT_RB)
        .write("app/models/project.rb", PROJECT_RB)
        .write("app/models/role_form.rb", FORM_RB)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .run_ruby(
            r#"
client = Client.create!(name: "Acme")

# Presence with Symbol message: :required uses :required I18n key while preserving :blank kind
p1 = Project.new
raise "p1 should be invalid" if p1.valid?
raise "p1 msg=#{p1.errors.inspect}" unless p1.errors.include?("Client must be chosen")
raise "p1 kind=#{p1.error_details.first.kind.inspect}" unless p1.error_details.first.kind == "blank"

# Comparison with Symbol message: :before_start interpolates %{count}
p2 = Project.new(client: client, starts_on: Date.new(2026, 5, 10), ends_on: Date.new(2026, 5, 2))
raise "p2 should be invalid" if p2.valid?
raise "p2 msg=#{p2.errors.inspect}" unless p2.errors.any? { |m| m.include?("cannot be before start (2026-05-10)") }

# Custom on: :reason on a new record must NOT trigger on: :create validation
p_custom_new = Project.new(client: client, starts_on: nil, reason: "manual")
raise "p_custom_new valid?(:reason) should pass, got #{p_custom_new.errors.inspect}" unless p_custom_new.valid?(:reason)
raise "p_custom_new valid? default should fail on :create" if p_custom_new.valid?

# Custom on: :reason does not block default create!/save!
p3 = Project.create!(client: client, starts_on: Date.new(2026, 5, 10), ends_on: Date.new(2026, 5, 12))
raise "p3 valid? default" unless p3.valid?
raise "p3 valid?(:reason) must fail" if p3.valid?(:reason)
raise "p3 validation_context must reset" unless p3.validation_context.nil?

raised = false
begin
  p3.record_reason!(nil)
rescue ActiveRecord::RecordInvalid
  raised = true
end
raise "record_reason!(nil) must raise RecordInvalid" unless raised
raise "p3 validation_context must reset after raise" unless p3.validation_context.nil?

p3.record_reason!("approved")
raise "p3 reason not saved" unless p3.reload.reason == "approved"

# ActiveModel::Model inclusion with Symbol message: :blank and custom on: :audit context
f = RoleForm.new(role: "unknown")
raise "form should be invalid" if f.valid?
raise "form msg=#{f.errors.inspect}" unless f.errors.include?("Role cannot be empty")
f2 = RoleForm.new(role: "lead")
raise "form2 valid? default" unless f2.valid?
raise "form2 valid?(:audit) must fail" if f2.valid?(:audit)
raise "form2 context reset" unless f2.validation_context.nil?
f2.note = "checked"
raise "form2 valid?(:audit) with note" unless f2.valid?(:audit)
puts "ok"
"#,
        )
        .assert_passes();
}
