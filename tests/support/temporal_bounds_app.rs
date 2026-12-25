//! The expected lines are Action View 8.1.4's own.

use super::emit_and_run;

const VIEW: &str = r##"<%= form_with(model: @entry, url: "/x") do |f| %>
<% day = "2026-12-25" %>
<% stamp = @entry.at_time.iso8601 %>
<% zoned = "2026-01-02T03:04+09:00" %>
<% none = @entry.title %>
[1]<%= f.datetime_local_field :at_time, min: stamp, max: Time.utc(2026, 12, 25, 1, 2, 3).beginning_of_day.iso8601 %>
[2]<%= f.datetime_local_field :at_time, min: day, max: zoned %>
[3]<%= f.datetime_local_field :at_time, required: true, min: "2026-12-25", max: "2026-12-25 10:20" %>
[4]<%= f.datetime_local_field :at_time, min: "2026-02-30".to_s, max: none %>
[5]<%= f.date_field :at_time, min: zoned, max: stamp %>
[6]<%= f.month_field :at_time, min: zoned, max: "2026-12-25" %>
[7]<%= f.week_field :at_time, min: zoned, max: day %>
[8]<%= f.time_field :at_time, min: "10:00".to_s, max: "2026-12-25 10:20:30.123456 UTC".to_s %>
[9]<%= f.color_field :title %>
[10]<%= f.color_field :title, value: "#FF0000", class: "c" %>
[11]<%= f.time_field :at_time, min: "10:00:00.123".to_s, max: "23:59:59".to_s %>
[12]<%= f.week_field :at_time, min: "2026-W01".to_s, max: "2026-W53".to_s %>
[14]<%= f.week_field :at_time, min: "2025-W53".to_s, max: "2026-W00".to_s %>
[13]<%= f.month_field :at_time, min: "2026-01".to_s %>
<% end %>
"##;

const WANT: &str = r##"[1]<input min="2026-11-01T09:30:15" max="2026-12-25T00:00:00" value="2026-11-01T09:30:15" type="datetime-local" name="entry[at_time]" id="entry_at_time" />
[2]<input min="2026-12-25T00:00:00" max="2026-01-02T03:04:00" value="2026-11-01T09:30:15" type="datetime-local" name="entry[at_time]" id="entry_at_time" />
[3]<input required="required" min="2026-12-25T00:00:00" max="2026-12-25T10:20:00" value="2026-11-01T09:30:15" type="datetime-local" name="entry[at_time]" id="entry_at_time" />
[4]<input value="2026-11-01T09:30:15" type="datetime-local" name="entry[at_time]" id="entry_at_time" />
[5]<input min="2026-01-02" max="2026-11-01" value="2026-11-01" type="date" name="entry[at_time]" id="entry_at_time" />
[6]<input min="2026-01" max="2026-12" value="2026-11" type="month" name="entry[at_time]" id="entry_at_time" />
[7]<input min="2026-W01" max="2026-W52" value="2026-W44" type="week" name="entry[at_time]" id="entry_at_time" />
[8]<input min="10:00:00.000" max="10:20:30.123" value="09:30:15.000" type="time" name="entry[at_time]" id="entry_at_time" />
[9]<input value="#000000" type="color" name="entry[title]" id="entry_title" />
[10]<input value="#FF0000" class="c" type="color" name="entry[title]" id="entry_title" />
[11]<input min="10:00:00.123" max="23:59:59.000" value="09:30:15.000" type="time" name="entry[at_time]" id="entry_at_time" />
[14]<input value="2026-W44" type="week" name="entry[at_time]" id="entry_at_time" />
[12]<input min="2026-W01" max="2026-W53" value="2026-W44" type="week" name="entry[at_time]" id="entry_at_time" />
[13]<input value="2026-11" type="month" name="entry[at_time]" id="entry_at_time" />
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/entry.rb", "class Entry < ApplicationRecord\nend\n")
        .write("app/controllers/entries_controller.rb", "class EntriesController < ApplicationController\n  def show\n    @entry = Entry.find(params[:id])\n  end\nend\n")
        .write("app/views/entries/show.html.erb", VIEW)
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  get \"/entries/:id\", to: \"entries#show\"\n")
        .edit("db/schema.rb", "  create_table \"articles\"", "  create_table \"entries\", force: :cascade do |t|\n    t.string \"title\"\n    t.datetime \"at_time\"\n  end\n\n  create_table \"articles\"")
}

pub fn render(title: &str, want: &str) -> String {
    format!(
        "entry = Entry.new(title: {title}, at_time: Time.utc(2026, 11, 1, 9, 30, 15))\nentry.save!\n\
         got = Views::Entries.show(Entry.find(entry.id)).lines.select {{ |line| line.start_with?(\"[\") }}\n\
         {want:?}.lines.each {{ |line| raise \"want #{{line}}got  #{{got.join}}\" unless got.include?(line) }}\n"
    )
}

pub fn script() -> String {
    render("nil", WANT)
}
