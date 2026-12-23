//! The app and script `emit_and_run::errors_message` and its Spinel lane share: `errors.add` with a type and a `message:`
//! of its own. Every expected answer is Rails 8.1's.

use super::emit_and_run;

pub(crate) fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"parcels\", force: :cascade do |t|\n    t.string \"name\"\n    t.integer \"weight\"\n  end\nend\n")
        .write(
            "app/models/parcel.rb",
            r#"class Parcel < ApplicationRecord
  validate :told_why

  def told_why
    errors.add(:name, :invalid, message: "is wrong") if name == "literal"
    errors.add(:name, :taken, message: "is #{name}") if name == "built"
    errors.add(:weight, :too_heavy, message: limit_text) if name == "called"
    errors.add(:base, :closed, message: "All shut") if name == "base"
    errors.add(:weight, :too_big, message: "over %{count}", count: 3) if name == "counted"
  end

  def limit_text
    "must be under " + weight.to_s
  end
end
"#,
        )
}

pub(crate) const SCRIPT: &str = r##"def check(what, got, want)
  raise "#{what}: #{got.inspect}, want #{want.inspect}" unless got == want
end
told = ->(name) { parcel = Parcel.new(name: name, weight: 5); parcel.valid?; [parcel.errors.to_a, parcel.errors.map { |e| e.type }] }
check "a literal", told.call("literal"), [["Name is wrong"], [:invalid]]
check "a built one", told.call("built"), [["Name is built"], [:taken]]
check "one a method answers", told.call("called"), [["Weight must be under 5"], [:too_heavy]]
check "on the record", told.call("base"), [["All shut"], [:closed]]
check "with an interpolation", told.call("counted"), [["Weight over 3"], [:too_big]]
"##;
