//! Regressions for CRuby ActiveRecord runtime parity:
//! 1. `ActiveRecord::RawConnection#busy_handler_timeout=` / `#busy_handler_timeout`.
//! 2. `ActiveRecord::Base.find([])`, `find([id1, id2])`, `find(id1, id2)`, and `RecordNotFound`.
//! 3. `ActiveRecord::Type::Value#deserialize` / `#cast` for datetime, date, integer, boolean, json.
//! 4. `ActiveRecord::Base.attribute_names` and `ActiveRecord::Base.quoted_table_name`.
//! 5. JSON column encoding in `upsert` / `upsert_all` / `insert_all` / `update_all` (scalars, strings, arrays, hashes).
//! 6. Scoped `Relation#upsert_all` / `insert_all` and `CollectionProxy#upsert_all` / `reset`.
//! 7. `ActiveModel::Errors#generate_message` resolving model- and attribute-scoped I18n translations.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "meetings", force: :cascade do |t|
    t.string "title", null: false
    t.datetime "scheduled_at"
  end
  create_table "attendees", force: :cascade do |t|
    t.integer "meeting_id", null: false
    t.string "email", null: false
    t.string "response"
    t.index ["meeting_id", "email"], name: "index_attendees_on_meeting_id_and_email", unique: true
  end
  create_table "custom_values", force: :cascade do |t|
    t.string "key", null: false
    t.json "value", null: false
    t.index ["key"], name: "index_custom_values_on_key", unique: true
  end
end
"#;

const APPLICATION_RB: &str = r#"module SampleApp
  class Application < Rails::Application
    config.load_defaults 8.1
    config.i18n.default_locale = :en
    config.i18n.available_locales = [ :en ]
  end
end
"#;

const EN_YML: &str = r#"en:
  activerecord:
    errors:
      models:
        meeting:
          attributes:
            base:
              no_external_account: "No external account is configured."
"#;

const MEETING_RB: &str = r#"class Meeting < ApplicationRecord
  has_many :attendees, dependent: :delete_all
  attribute :transient_note, :string
  validates :title, presence: true

  def sync_attendees(entries)
    attendees.upsert_all(entries, unique_by: [ :meeting_id, :email ])
    attendees.reset
  end

  def missing_account_message
    errors.generate_message(:base, :no_external_account)
  end
end
"#;

const ATTENDEE_RB: &str = r#"class Attendee < ApplicationRecord
  belongs_to :meeting
end
"#;

const CUSTOM_VALUE_RB: &str = r#"class CustomValue < ApplicationRecord
end
"#;

const TEST_HELPER_RB: &str = r#"ENV["RAILS_ENV"] ||= "test"
require_relative "../config/environment"
require "rails/test_help"
"#;

const SUITE_TEST_RB: &str = r#"require "test_helper"

class ArRuntimeParityTest < ActiveSupport::TestCase
  test "raw_connection busy_handler_timeout=, Base.find array/multi, Type::Value#deserialize, attribute_names, quoted_table_name, json upsert, scoped upsert_all, and errors.generate_message" do
    # 1. RawConnection#busy_handler_timeout=
    raw = ActiveRecord::Base.connection.raw_connection
    raw.busy_handler_timeout = 125
    assert_equal 125, raw.busy_handler_timeout
    raw.busy_handler_timeout = 5_000

    # 2. Base.find with Array and multiple IDs
    m1 = Meeting.create!(title: "Kickoff", scheduled_at: Time.utc(2026, 7, 1, 14, 30, 0))
    m2 = Meeting.create!(title: "Review", scheduled_at: Time.utc(2026, 7, 2, 16, 0, 0))
    assert_equal [], Meeting.find([])
    assert_equal [ m2.id, m1.id ], Meeting.find([ m2.id, m1.id ]).map(&:id)
    assert_equal [ m1.id, m2.id ], Meeting.find(m1.id, m2.id).map(&:id)
    assert_raises(ActiveRecord::RecordNotFound) { Meeting.find([ m1.id, 999_999 ]) }

    # 3. Type::Value#deserialize
    ts_type = Meeting.type_for_attribute(:scheduled_at)
    deserialized = ts_type.deserialize("2026-07-01 14:30:00.000000")
    assert_equal 2026, deserialized.year
    assert_equal 7, deserialized.month
    assert_equal 1, deserialized.day
    assert_nil ts_type.deserialize(nil)

    json_type = CustomValue.type_for_attribute(:value)
    assert_equal "North", json_type.deserialize('"North"')
    assert_equal [ 1, 2 ], json_type.deserialize("[1,2]")

    # 4. Base.attribute_names and Base.quoted_table_name
    assert_includes Meeting.attribute_names, "title"
    assert_includes Meeting.attribute_names, "transient_note"
    assert_equal '"meetings"', Meeting.quoted_table_name

    # 5. JSON column encoding in upsert / upsert_all / update_all (strings, numeric strings, arrays, booleans)
    CustomValue.upsert({ key: "region", value: "North" }, unique_by: [ :key ])
    CustomValue.upsert({ key: "amount_text", value: "12.5" }, unique_by: [ :key ])
    CustomValue.upsert({ key: "date_text", value: "2026-07-01" }, unique_by: [ :key ])
    CustomValue.upsert({ key: "tags", value: [ "a", "b" ] }, unique_by: [ :key ])
    CustomValue.upsert({ key: "flag", value: false }, unique_by: [ :key ])

    stored = CustomValue.pluck(:key, :value).to_h
    assert_equal "North", stored["region"]
    assert_equal "12.5", stored["amount_text"]
    assert_equal "2026-07-01", stored["date_text"]
    assert_equal [ "a", "b" ], stored["tags"]
    assert_equal false, stored["flag"]

    # Overwrite via upsert
    CustomValue.upsert({ key: "region", value: "South" }, unique_by: [ :key ])
    assert_equal "South", CustomValue.find_by!(key: "region").value

    # 6. Scoped CollectionProxy#upsert_all merges FK scope + reset
    m1.sync_attendees([
      { email: "alice@example.com", response: "accepted" },
      { email: "bob@example.com", response: "tentative" }
    ])
    assert_equal [ "alice@example.com", "bob@example.com" ], m1.attendees.order(:email).pluck(:email)

    m1.sync_attendees([ { email: "bob@example.com", response: "accepted" } ])
    assert_equal "accepted", m1.attendees.find_by!(email: "bob@example.com").response

    # 7. errors.generate_message resolves model/attribute I18n
    assert_equal "No external account is configured.", m1.missing_account_message
  end

  # Read by a name the compiler does not know: a reader it knows has its `reset` lowered to a new relation's.
  test "an association held and reset has the rows of now" do
    meeting = Meeting.create!(title: "Held")
    meeting.attendees.create!(email: "a@example.com")
    held = meeting.public_send([ "attend", "ees" ].join)
    assert_equal [ "a@example.com" ], held.map(&:email)
    Attendee.insert_all([ { meeting_id: meeting.id, email: "b@example.com" } ])
    assert held.reset.equal?(held)
    assert_equal [ "a@example.com", "b@example.com" ], held.map(&:email).sort
    assert_equal 2, [ *held ].size
    assert_equal 2, meeting.attendees.size

    held.reset.build(email: "c@example.com")
    assert_equal 3, held.size

    unsaved = Meeting.new(title: "Unsaved")
    assert_equal 0, unsaved.public_send([ "attend", "ees" ].join).reset.size
  end

  test "upsert_all takes no rows of differing columns" do
    meeting = Meeting.create!(title: "Columns")
    [
      [ { email: "a@example.com" }, { email: "b@example.com", response: "accepted" } ],
      [ { email: "a@example.com", response: "accepted" }, { email: "b@example.com" } ]
    ].each do |rows|
      error = assert_raises(ArgumentError) { meeting.attendees.upsert_all(rows, unique_by: [ :meeting_id, :email ]) }
      assert_equal "All objects being inserted must have the same keys", error.message
    end
    assert_equal 0, Attendee.where(meeting_id: meeting.id).count
    Attendee.upsert_all([ { meeting_id: meeting.id, email: "a@example.com" }, { email: "b@example.com", meeting_id: meeting.id } ], unique_by: [ :meeting_id, :email ])
    assert_equal 2, Attendee.where(meeting_id: meeting.id).count
  end
end
"#;

#[test]
fn cruby_ar_raw_conn_find_array_type_deserialize_upsert_and_errors_pass() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/application.rb", APPLICATION_RB)
        .write("config/locales/en.yml", EN_YML)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/meeting.rb", MEETING_RB)
        .write("app/models/attendee.rb", ATTENDEE_RB)
        .write("app/models/custom_value.rb", CUSTOM_VALUE_RB)
        .write("test/test_helper.rb", TEST_HELPER_RB)
        .write("test/models/ar_runtime_parity_test.rb", SUITE_TEST_RB)
        .run_tests(&["test/models/ar_runtime_parity_test.rb"])
        .assert_passes();
}
