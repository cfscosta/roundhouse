//! A form builder's date, month, week and time fields: a column's value, one given, and `min:` and `max:`. The expected
//! lines are Action View 8.1.4's own.

use super::emit_and_run;

const MODEL: &str = r##"class Entry < ApplicationRecord
end
"##;

const CONTROLLER: &str = r##"class EntriesController < ApplicationController
  def show
    @entry = Entry.find(params[:id])
  end
end
"##;

const VIEW: &str = r##"<%= form_with(model: @entry, url: "/x") do |f| %>
[1]<%= f.date_field :on_date %>
[2]<%= f.date_field :at_time, class: "c" %>
[3]<%= f.month_field :on_date %>
[4]<%= f.month_field :at_time %>
[5]<%= f.week_field :on_date %>
[6]<%= f.week_field :at_time %>
[7]<%= f.time_field :at_time %>
[8]<%= f.time_field :at_clock %>
[9]<%= f.date_field :on_date, value: "2020-01-02" %>
[10]<%= f.date_field :on_date, value: nil %>
[11]<%= f.date_field :title %>
[12]<%= f.date_field :on_date, min: "2020-01-01", max: Date.new(2020, 12, 31) %>
[13]<%= f.date_field :on_date, value: Date.new(2021, 1, 3), min: nil %>
[14]<%= f.date_field :on_date, value: Time.utc(2021, 1, 3, 4, 5, 6) %>
[15]<%= f.month_field :on_date, value: Date.new(2021, 1, 3), max: Date.new(2022, 2, 3) %>
[16]<%= f.week_field :on_date, value: Date.new(2021, 1, 3) %>
[17]<%= f.week_field :on_date, value: Date.new(2020, 12, 31), required: true %>
[18]<%= f.time_field :at_time, value: Time.utc(2021, 1, 3, 4, 5, 6), step: 60 %>
[19]<%= f.datetime_local_field :at_time, min: Date.new(2020, 1, 1), max: Time.utc(2021, 1, 3, 4, 5, 6) %>
[20]<%= f.datetime_field :at_time, value: Date.new(2020, 1, 1), min: "2020-01-01T00:00:00" %>
[21]<%= f.time_field :at_time, value: Time.utc(2026, 11, 1, 9, 30, 15.123r), max: "10:00:00.000" %>
[22]<%= f.week_field :on_date, min: "2026-W44" %>
<% end %>
"##;

const WANT: &str = r##"[1]<input value="2026-11-01" type="date" name="entry[on_date]" id="entry_on_date" />
[2]<input class="c" value="2026-11-01" type="date" name="entry[at_time]" id="entry_at_time" />
[3]<input value="2026-11" type="month" name="entry[on_date]" id="entry_on_date" />
[4]<input value="2026-11" type="month" name="entry[at_time]" id="entry_at_time" />
[5]<input value="2026-W44" type="week" name="entry[on_date]" id="entry_on_date" />
[6]<input value="2026-W44" type="week" name="entry[at_time]" id="entry_at_time" />
[7]<input value="09:30:15.000" type="time" name="entry[at_time]" id="entry_at_time" />
[8]<input value="08:05:00.000" type="time" name="entry[at_clock]" id="entry_at_clock" />
[9]<input value="2020-01-02" type="date" name="entry[on_date]" id="entry_on_date" />
[10]<input type="date" name="entry[on_date]" id="entry_on_date" />
[11]<input value="t" type="date" name="entry[title]" id="entry_title" />
[12]<input min="2020-01-01" max="2020-12-31" value="2026-11-01" type="date" name="entry[on_date]" id="entry_on_date" />
[13]<input value="2021-01-03" type="date" name="entry[on_date]" id="entry_on_date" />
[14]<input value="2021-01-03" type="date" name="entry[on_date]" id="entry_on_date" />
[15]<input value="2021-01" max="2022-02" type="month" name="entry[on_date]" id="entry_on_date" />
[16]<input value="2020-W53" type="week" name="entry[on_date]" id="entry_on_date" />
[17]<input value="2020-W53" required="required" type="week" name="entry[on_date]" id="entry_on_date" />
[18]<input value="04:05:06.000" step="60" type="time" name="entry[at_time]" id="entry_at_time" />
[19]<input min="2020-01-01T00:00:00" max="2021-01-03T04:05:06" value="2026-11-01T09:30:15" type="datetime-local" name="entry[at_time]" id="entry_at_time" />
[20]<input value="2020-01-01T00:00:00" min="2020-01-01T00:00:00" type="datetime-local" name="entry[at_time]" id="entry_at_time" />
[21]<input value="09:30:15.123" max="10:00:00.000" type="time" name="entry[at_time]" id="entry_at_time" />
[22]<input min="2026-W44" value="2026-W44" type="week" name="entry[on_date]" id="entry_on_date" />
"##;

const BLANK: &str = r##"[1]<input type="date" name="entry[on_date]" id="entry_on_date" />
[2]<input class="c" type="date" name="entry[at_time]" id="entry_at_time" />
[3]<input type="month" name="entry[on_date]" id="entry_on_date" />
[4]<input type="month" name="entry[at_time]" id="entry_at_time" />
[5]<input type="week" name="entry[on_date]" id="entry_on_date" />
[6]<input type="week" name="entry[at_time]" id="entry_at_time" />
[7]<input type="time" name="entry[at_time]" id="entry_at_time" />
[8]<input type="time" name="entry[at_clock]" id="entry_at_clock" />
[9]<input value="2020-01-02" type="date" name="entry[on_date]" id="entry_on_date" />
[10]<input type="date" name="entry[on_date]" id="entry_on_date" />
[11]<input type="date" name="entry[title]" id="entry_title" />
[12]<input min="2020-01-01" max="2020-12-31" type="date" name="entry[on_date]" id="entry_on_date" />
[13]<input value="2021-01-03" type="date" name="entry[on_date]" id="entry_on_date" />
[14]<input value="2021-01-03" type="date" name="entry[on_date]" id="entry_on_date" />
[15]<input value="2021-01" max="2022-02" type="month" name="entry[on_date]" id="entry_on_date" />
[16]<input value="2020-W53" type="week" name="entry[on_date]" id="entry_on_date" />
[17]<input value="2020-W53" required="required" type="week" name="entry[on_date]" id="entry_on_date" />
[18]<input value="04:05:06.000" step="60" type="time" name="entry[at_time]" id="entry_at_time" />
[19]<input min="2020-01-01T00:00:00" max="2021-01-03T04:05:06" type="datetime-local" name="entry[at_time]" id="entry_at_time" />
[20]<input value="2020-01-01T00:00:00" min="2020-01-01T00:00:00" type="datetime-local" name="entry[at_time]" id="entry_at_time" />
[21]<input value="09:30:15.123" max="10:00:00.000" type="time" name="entry[at_time]" id="entry_at_time" />
[22]<input min="2026-W44" type="week" name="entry[on_date]" id="entry_on_date" />
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/entry.rb", MODEL)
        .write("app/controllers/entries_controller.rb", CONTROLLER)
        .write("app/views/entries/show.html.erb", VIEW)
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  get \"/entries/:id\", to: \"entries#show\"\n")
        .edit("db/schema.rb", "  create_table \"articles\"", "  create_table \"entries\", force: :cascade do |t|\n    t.string \"title\"\n    t.date \"on_date\"\n    t.datetime \"at_time\"\n    t.time \"at_clock\"\n  end\n\n  create_table \"articles\"")
}

pub fn script() -> String {
    format!(
        "entry = Entry.new(title: \"t\", on_date: Date.new(2026, 11, 1), at_time: Time.utc(2026, 11, 1, 9, 30, 15), at_clock: Time.utc(2000, 1, 1, 8, 5, 0))\nentry.save!\n\
         check = ->(page, want) {{ page.lines.select {{ |line| line.start_with?(\"[\") }}.then {{ |got| got.zip(want.lines).each {{ |line, other| raise \"want #{{other}}got  #{{line}}\" unless line == other }}; raise \"size\" unless got.size == want.lines.size }} }}\n\
         check.(Views::Entries.show(Entry.find(entry.id)), {WANT:?})\ncheck.(Views::Entries.show(Entry.new), {BLANK:?})\nputs \"temporal fields passed\"\n"
    )
}
