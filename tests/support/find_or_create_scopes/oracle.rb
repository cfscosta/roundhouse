# Writes `rails.txt`: what Rails answers for `thing.rb`'s calls.
require File.expand_path("../rails_oracle", __dir__)
RailsOracle.activate("activerecord", sqlite3: ">= 2.9")
require "active_record"
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
ActiveRecord::Base.belongs_to_required_by_default = true
load File.expand_path("schema.rb", __dir__)
class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
%w[owner thing note calls].each { |file| load File.expand_path("#{file}.rb", __dir__) }
File.write(File.expand_path("rails.txt", __dir__), LINES.join("\n") + "\n")
