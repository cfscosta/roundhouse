//! A String given to a datetime column is read in `Time.zone`, whichever writer takes it (#2970). The expected values are
//! Rails 8.1.4's. Shared by `emit_and_run::zoned_datetime_input` (ruby) and the Spinel lane.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/events_controller_test.rb";

const SCHEMA: &str = "ActiveRecord::Schema.define do\n  create_table :events do |t|\n    t.string :title\n    t.datetime :starts_at\n    t.time :opens_at\n    t.timestamps\n  end\nend\n";

const MODEL: &str = r#"class Event < ApplicationRecord
  ZONE = "America/Los_Angeles"

  def self.created(text)
    Time.use_zone(ZONE) { Event.create!(title: "A", starts_at: text).reload.starts_at }
  end

  def self.assigned(text)
    event = Event.create!(title: "A")
    Time.use_zone(ZONE) do
      event.starts_at = text
      event.save!
    end
    event.reload.starts_at
  end

  def self.indexed(text)
    event = Event.create!(title: "A")
    Time.use_zone(ZONE) do
      event[:starts_at] = text
      event.save!
    end
    event.reload.starts_at
  end

  def self.updated(text)
    event = Event.create!(title: "A")
    Time.use_zone(ZONE) { event.update(starts_at: text) }
    event.reload.starts_at
  end

  def self.timed(time)
    Time.use_zone(ZONE) { Event.create!(title: "A", starts_at: time).reload.starts_at }
  end

  def self.copied(text)
    Time.use_zone(ZONE) do
      event = Event.create!(title: "A", starts_at: text)
      Event.create!(title: "B", starts_at: event[:starts_at]).reload.starts_at
    end
  end
end
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/event.rb", MODEL)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :events, only: [:create, :update]\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/controllers/events_controller.rb",
            r#"class EventsController < ApplicationController
  around_action :use_zone

  def create
    @event = Event.new(event_params)
    @event.save
    head :ok
  end

  def update
    @event = Event.find(params[:id])
    @event.update(event_params)
    head :ok
  end

  private

  def use_zone
    Time.use_zone("America/Los_Angeles") { yield }
  end

  def event_params
    params.require(:event).permit(:title, :starts_at)
  end
end
"#,
        )
        .write(
            TEST,
            r#"require "test_helper"

class EventsControllerTest < ActionDispatch::IntegrationTest
  test "a submitted time is read in Time.zone" do
    post events_url, params: { event: { title: "A", starts_at: "2027-03-01T18:00" } }
    event = Event.last
    assert_equal Time.utc(2027, 3, 2, 2, 0), event.starts_at

    patch event_url(event), params: { event: { starts_at: "2027-07-01T18:00" } }
    assert_equal Time.utc(2027, 7, 2, 1, 0), Event.last.starts_at

    patch event_url(event), params: { event: { starts_at: "2027-03-01T18:00:00+09:00" } }
    assert_equal Time.utc(2027, 3, 1, 9, 0), Event.last.starts_at

    patch event_url(event), params: { event: { title: "B" } }
    assert_equal Time.utc(2027, 3, 1, 9, 0), Event.last.starts_at

    patch event_url(event), params: { event: { starts_at: "" } }
    assert_nil Event.last.starts_at
  end

  test "every writer reads a String in Time.zone" do
    assert_equal Time.utc(2027, 3, 2, 2, 0), Event.created("2027-03-01 18:00")
    assert_equal Time.utc(2027, 3, 2, 2, 0, 5), Event.assigned("2027-03-01T18:00:05")
    assert_equal Time.utc(2027, 3, 2, 2, 0), Event.indexed("2027-03-01T18:00")
    assert_equal Time.utc(2027, 3, 1, 8, 0), Event.updated("2027-03-01")
    # The hour the clocks skip, and the first of the hour they repeat.
    assert_equal Time.utc(2027, 3, 14, 10, 30), Event.updated("2027-03-14T02:30")
    assert_equal Time.utc(2027, 11, 7, 8, 30), Event.updated("2027-11-07T01:30")
    assert_nil Event.updated("abc")
    assert_nil Event.updated("2027-03-01 25:00")
  end

  test "a Time and a record's own stored text are stored unchanged" do
    assert_equal Time.utc(2027, 3, 1, 8, 30), Event.timed(Time.utc(2027, 3, 1, 8, 30))
    assert_equal Time.utc(2027, 3, 2, 2, 0), Event.copied("2027-03-01T18:00")
  end

  test "the default zone is UTC" do
    event = Event.create!(title: "A", starts_at: "2027-03-01T18:00")
    assert_equal Time.utc(2027, 3, 1, 18, 0), event.reload.starts_at
  end
end
"#,
        )
}
