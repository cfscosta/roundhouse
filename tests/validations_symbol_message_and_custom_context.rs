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
    t.integer "quota"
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
            quota:
              min_quota:
                one: "needs at least %{count} unit"
                other: "needs at least %{count} units"
  activemodel:
    errors:
      messages:
        blank: "cannot be empty"
"#;

const CLIENT_RB: &str = r#"class Client < ApplicationRecord
  def valid?
    super
  end

  def save
    super
  end

  def check_surface
    [!invalid?, validate!]
  end
end
"#;

const PROJECT_RB: &str = r#"class Project < ApplicationRecord
  belongs_to :client, optional: true

  validates :client, presence: { message: :required }
  validates :ends_on, comparison: { greater_than_or_equal_to: :starts_on, message: :before_start }, if: :starts_on?
  validates :quota, comparison: { greater_than_or_equal_to: 1, message: :min_quota }, allow_nil: true
  validates :quota, comparison: { less_than: 100.0 }, allow_nil: true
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
  attribute :boom, :boolean
  validates :role, inclusion: { in: %w[lead member], message: :blank }
  validates :note, presence: true, on: :audit
  validate :maybe_boom

  def self.validation_context
    :class_level
  end

  def maybe_boom
    raise "exploded" if boom
  end
end
"#;

const ZERO_ARG_FORM_RB: &str = r#"class ZeroArgForm
  include ActiveModel::Model
  attr_accessor :name

  def valid?
    !name.to_s.empty?
  end

  def check_surface
    [!invalid?, validate!]
  end
end
"#;

const VALIDATIONS_ONLY_RB: &str = r#"class PlainCheck
  include ActiveModel::Validations
  attr_accessor :code

  validates :code, presence: true, on: :create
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
        .write("app/models/zero_arg_form.rb", ZERO_ARG_FORM_RB)
        .write("app/models/plain_check.rb", VALIDATIONS_ONLY_RB)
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
p2 = Project.new(client: client, starts_on: Date.new(2026, 5, 10), ends_on: Date.new(2026, 5, 2), quota: 0)
raise "p2 should be invalid" if p2.valid?
raise "p2 msg=#{p2.errors.inspect}" unless p2.errors.any? { |m| m.include?("cannot be before start (2026-05-10)") }
raise "p2 plural msg=#{p2.errors.inspect}" unless p2.errors.any? { |m| m.include?("needs at least 1 unit") && !m.include?("units") }

# A Float bound keeps its `.0`
p_float = Project.new(client: client, starts_on: Date.new(2026, 5, 10), quota: 200)
raise "p_float should be invalid" if p_float.valid?
raise "p_float msg=#{p_float.errors.inspect}" unless p_float.errors.any? { |m| m.include?("must be less than 100.0") }

# Zero-arg valid?/save overrides on ActiveRecord still work through save!/invalid?/validate!
raise "client surface" unless client.check_surface == [true, true]
client.name = "Acme 2"
client.save!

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

# Ensure restores validation_context when ActiveModel validate raises
f_boom = RoleForm.new(role: "lead", note: "ok", boom: true)
boom_raised = false
begin
  f_boom.valid?(:audit)
rescue RuntimeError
  boom_raised = true
end
raise "boom must raise" unless boom_raised
raise "form context not restored after raise: #{f_boom.validation_context.inspect}" unless f_boom.validation_context.nil?

# Zero-arg valid? override on ActiveModel::Model works through invalid? and validate!
zf = ZeroArgForm.new
zf.name = "ok"
raise "zf surface" unless zf.check_surface == [true, true]

# Plain ActiveModel::Validations (no persisted?) does not raise NoMethodError on default valid?
pc = PlainCheck.new
raise "pc default valid? should skip on: :create" unless pc.valid?
raise "pc valid?(:create) should run on: :create" if pc.valid?(:create)
puts "ok"
"#,
        )
        .assert_passes();
}

#[test]
fn roda_preserves_combined_create_and_update_on_context_validation() {
    use std::collections::HashMap;
    use std::path::PathBuf;

    let files = HashMap::from([
        (PathBuf::from("db/schema.rb"), SCHEMA.as_bytes().to_vec()),
        (
            PathBuf::from("app/models/application_record.rb"),
            b"class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n".to_vec(),
        ),
        (
            PathBuf::from("app/models/client.rb"),
            b"class Client < ApplicationRecord\n  validates :name, presence: true, on: [:create, :update]\nend\n".to_vec(),
        ),
    ]);
    let app = roundhouse::ingest::ingest_app_from_tree(files).expect("ingest");
    let emitted = roundhouse::emit::roda::emit(&app);
    let roda = emitted
        .iter()
        .find(|f| f.path.ends_with("client.rb"))
        .expect("emitted client.rb");
    assert!(
        roda.content.contains("validates_presence [:name]"),
        "Roda must preserve on: [:create, :update]:\n{}",
        roda.content
    );
}

#[test]
fn rust_model_shim_provides_validation_context_for_on_create_and_update() {
    let rust_schema = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "clients", force: :cascade do |t|
    t.string "name"
  end
end
"#;
    let (emitted, errors) = emit_and_run::empty_app()
        .write("db/schema.rb", rust_schema)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write(
            "app/models/client.rb",
            "class Client < ApplicationRecord\n  validates :name, presence: true, on: :create\nend\n",
        )
        .emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.is_empty(), "rust emit errors: {errors:?}");
    let client_rs = std::fs::read_to_string(emitted.join("src/models/client.rs")).expect("emitted src/models/client.rs");
    assert!(
        client_rs.contains("pub fn validation_context(&self) -> Option<String> { None }"),
        "Rust model shim must provide validation_context:\n{client_rs}"
    );
    assert!(
        client_rs.contains(r#"self.validation_context().as_deref() == Some("create")"#),
        "a bare `Option<String> == &str` does not compile:\n{client_rs}"
    );
}
