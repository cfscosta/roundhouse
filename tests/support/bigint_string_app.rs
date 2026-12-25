//! A bigint column keeps every digit of a String, where a 4-byte one reads 16 bytes (#2471). The expected values are
//! Rails 8.1.4's. Shared by `emit_and_run::bigint_string` (ruby) and the Spinel lane.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/entry.rb", "class Entry < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema.define do\n  create_table :entries do |t|\n    t.bigint :external_id\n    t.integer :wide_id, limit: 8\n    t.integer :small\n  end\nend\n",
        )
}

pub const SCRIPT: &str = r##"
def same!(what, got, expected)
  raise "#{what}: #{got.inspect}, not #{expected.inspect}" unless got == expected
end

entry = Entry.create!(external_id: "1234567890123456789", wide_id: "1234567890123456788")
same!("create", entry.reload.external_id, 1234567890123456789)
same!("limit: 8", entry.wide_id, 1234567890123456788)
entry.external_id = "-1234567890123456781"
entry.save!
same!("writer", entry.reload.external_id, -1234567890123456781)
entry.update(external_id: "1234567890123456782")
same!("update", entry.reload.external_id, 1234567890123456782)
entry.attributes = { "external_id" => "1234567890123456783" }
same!("attributes=", entry.external_id, 1234567890123456783)
entry.external_id = "00000000000000000000000000000012"
same!("32 bytes", entry.external_id, 12)
entry.external_id = "000000000000000000000000000000012"
same!("33 bytes", entry.external_id, 1)
entry.external_id = " 12abc"
same!("prefix", entry.external_id, 12)
entry.external_id = " "
same!("blank", entry.external_id, nil)
entry.external_id = 7.9
same!("Float", entry.external_id, 7)
entry.external_id = true
same!("true", entry.external_id, 1)
entry.small = "0000000000000012"
same!("integer, 16 bytes", entry.small, 12)
same!("a 4-byte cast, 17 bytes", ActiveSupport.cast_integer("00000000000000012"), 1)
puts "bigint strings passed"
"##;
