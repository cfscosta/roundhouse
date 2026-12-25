# Writes `rails.txt`: what Rails answers for the same model, in Tokyo's zone.
require_relative "../rails_oracle"
RailsOracle.activate("activerecord", sqlite3: ">= 2.9")
require "active_support/all"
require "active_record"
Time.zone = "Tokyo"
ActiveRecord.default_timezone = :utc
ActiveRecord::Base.time_zone_aware_attributes = true
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
ActiveRecord::Schema.define { create_table(:items) { |t| t.string :name; t.date :day; t.datetime :at } }
class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
%w[item probe].each { |file| load File.join(__dir__, "#{file}.rb") }
File.write(File.join(__dir__, "rails.txt"), LINES.join("\n") + "\n")
