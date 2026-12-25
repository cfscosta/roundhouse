//! `<%= record.rich_text %>` writes Action Text's rendered markup, and nothing else unescaped (#2972). The expected
//! values are Rails 8.1.4's. Shared by `emit_and_run::rich_text_markup` (ruby) and the Spinel lane.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/events_controller_test.rb";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/event.rb", "class Event < ApplicationRecord\n  has_rich_text :description\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/events_controller.rb", "class EventsController < ApplicationController\n  def show\n    @event = Event.find(params[:id])\n  end\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :events, only: [:show]\nend\n")
        .write(
            "db/schema.rb",
            r#"ActiveRecord::Schema.define do
  create_table :events do |t|
    t.string :title
  end
  create_table :action_text_rich_texts do |t|
    t.string :name, null: false
    t.text :body
    t.string :record_type, null: false
    t.bigint :record_id, null: false
    t.timestamps
  end
end
"#,
        )
        .write("app/views/layouts/application.html.erb", "<html><body><%= yield %></body></html>\n")
        .write(
            "app/views/events/show.html.erb",
            r#"<h1><%= @event.title %></h1>
<div id="value"><%= @event.description %></div>
<div id="to_s"><%= @event.description.to_s %></div>
<% held = @event.description %><div id="held"><%= held %></div>
<div id="plain"><%= @event.description.to_plain_text %></div>
<div id="html"><%= @event.description.to_html %></div>
<% [@event].each do |held| %><p id="shadow"><%= held.title %></p><% end %>
"#,
        )
        .write(
            TEST,
            r#"require "test_helper"

class EventsControllerTest < ActionDispatch::IntegrationTest
  test "rich text renders as markup and other text is escaped" do
    event = Event.create!(title: "<b>A</b>", description: "<p>Hello &lt;x&gt; <strong>there</strong><script>alert(1)</script></p>")
    get event_url(event)
    body = response.body
    assert_equal 4, body.split("Hello &lt;x&gt; <strong>there</strong>").length
    assert_not_includes body, "<script>"
    assert_includes body, "<div id=\"plain\">Hello &lt;x&gt; there"
    assert_includes body, "&lt;strong&gt;there&lt;/strong&gt;"
    assert_includes body, "<h1>&lt;b&gt;A&lt;/b&gt;</h1>"
    assert_includes body, "<p id=\"shadow\">&lt;b&gt;A&lt;/b&gt;</p>"
  end
end
"#,
        )
}
