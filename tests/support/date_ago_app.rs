//! `ago`, `since` and `in` of a Date and of a Time, against what Rails 8.1.4 answers in Tokyo's zone
//! (`date_ago/oracle.rb`).

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("config/application.rb", "module Dated\n  class Application < Rails::Application\n    config.load_defaults 8.1\n    config.time_zone = \"Tokyo\"\n  end\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table(:items) { |t| t.string :name; t.date :day; t.datetime :at }\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/item.rb", include_str!("date_ago/item.rb"))
}

pub fn script() -> String {
    format!(
        r##"{}
WANT = {:?}.split("\n")
raise "#{{LINES.size}} lines, want #{{WANT.size}}" unless LINES.size == WANT.size
apart = WANT.zip(LINES).reject {{ |want, got| want == got }}
raise apart.map {{ |want, got| "want #{{want}}\n got #{{got}}" }}.join("\n") unless apart.empty?
puts "ago and since passed"
"##,
        include_str!("date_ago/probe.rb"),
        include_str!("date_ago/rails.txt")
    )
}
