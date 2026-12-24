# frozen_string_literal: true
# The Rails side of the association probes of tests/support/differential_probes_associations.rs: what
# ActiveRecord answers.
#
#   ruby differential_probes_association_oracle.rb <cells.json>
#
# Input: {"schema": "<a db/schema.rb>", "models": [["<path>", "<source>"]...], "selects": <n>,
# "cells": [{"id", "tuples", "asks"}]}, each ask the Ruby that puts the cell to an owner in one state.
# The models are loaded in a `config.load_defaults 8.1` application on an SQLite database in memory,
# their rows are written, and each ask is evaluated, as the emitted Ruby's driver does
# (differential_probes_association_calls.rb). A tuple whose ask raises is dropped.
#
# Output, one JSON document on stdout: {"<id>": {"tuples": [...], "answers": [...]}} for the cells with
# a kept tuple, and under each one's id + <n> the same with the number of SELECTs each ask ran. Exit 3,
# with the reason on stderr, when the gems are not installed.
require "json"
require "fileutils"
require "logger"
require "tmpdir"
require_relative "rails_oracle"

COMPONENTS = %w[activesupport activemodel activerecord actionpack actionview railties].freeze
COMPONENTS.each do |c|
  next if RailsOracle.available?(c)
  warn "#{RailsOracle.label}: #{c} is not installed"
  exit 3
end
unless RailsOracle.available?(sqlite3: ">= 2.9")
  warn "sqlite3 >= 2.9 is not installed"
  exit 3
end
RailsOracle.activate(*COMPONENTS, sqlite3: ">= 2.9")
ENV["DATABASE_URL"] = "sqlite3::memory:"
require "rails"
require "active_record/railtie"

class AssociationOracle < Rails::Application
  config.load_defaults 8.1
  # A test's own key, as the view oracle's: this application signs nothing and serves no one.
  config.secret_key_base = "roundhouse-differential-probes-association-oracle"
  config.eager_load = false
  config.logger = Logger.new(nil)
end
AssociationOracle.initialize!

class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class
end

input = JSON.parse(File.read(ARGV.fetch(0)))
Dir.mktmpdir("differential-probes-associations") do |dir|
  ActiveRecord::Schema.verbose = false
  [["db/schema.rb", input.fetch("schema")], *input.fetch("models")].each do |path, source|
    full = File.join(dir, path)
    FileUtils.mkdir_p(File.dirname(full))
    File.write(full, source)
    load full
  end
end
require_relative "differential_probes_association_calls"
fz_seed

# Each ask is Ruby the harness wrote (`association_ask`), never a value read from anywhere else.
out = {}
input.fetch("cells").each do |cell|
  asked = cell.fetch("asks").map { |ask| eval(ask) }
  kept = cell.fetch("tuples").zip(asked).reject { |_, (answer, _)| answer.start_with?("raised ") }
  next if kept.empty?
  tuples, (answers, counts) = kept.map(&:first), kept.map(&:last).transpose
  out[cell.fetch("id").to_s] = { "tuples" => tuples, "answers" => answers }
  out[(cell.fetch("id") + input.fetch("selects")).to_s] = { "tuples" => tuples, "answers" => counts }
end
puts JSON.generate(out)
