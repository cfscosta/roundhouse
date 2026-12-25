//! An app class that includes `Comparable` and defines `<=>`, compared
//! from another app class, for the CRuby run (`tests/comparable_view.rs`)
//! and the Spinel run (`tests/spinel_toolchain/comparable_view.rs`).

pub const CLOCK: &str = "class Clock\n  include Comparable\n\n  attr_reader :total\n\n  def initialize(total = 0)\n    @total = total\n  end\n\n  def <=>(other)\n    total <=> other.total\n  end\nend\n";

const SLOT: &str = "class Slot\n  def initialize(starts_at, ends_at)\n    @starts_at = Clock.new(starts_at)\n    @ends_at = Clock.new(ends_at)\n  end\n\n  def ordered?\n    @starts_at < @ends_at && @ends_at >= @starts_at && !(@starts_at > @ends_at) && @starts_at <= @starts_at\n  end\nend\n";

pub const SCRIPT: &str = "raise \"ordered\" unless Slot.new(60, 90).ordered?\nraise \"unordered\" if Slot.new(90, 60).ordered?\nputs \"comparable passed\"\n";

pub fn overlay() -> super::emit_and_run::Overlay {
    super::emit_and_run::empty_app()
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        // Not without a model: Spinel cannot type the runtime's `schema_columns` when no class answers it.
        .write("app/models/shift.rb", "class Shift < ApplicationRecord\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"shifts\", force: :cascade do |t|\n    t.string \"name\"\n  end\nend\n")
        .write("app/models/clock.rb", CLOCK)
        .write("app/models/slot.rb", SLOT)
}
