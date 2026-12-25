//! `Time.zone.today` is a Date, and a time in the app's zone has that zone's name and daylight saving. The first was a
//! Time (`Time.zone.today.to_s` had a clock in it), the others `nil`, an empty `%Z` and `false`. On Spinel `2.days.ago`
//! was in UTC, and `Time.zone.at` raised.
//! The expected values are Active Support 8.1.4's.

use super::emit_and_run;

const MODEL: &str = r##"
  def self.zone_readings
    winter = Time.utc(2020, 1, 31, 10, 20).in_time_zone
    summer = Time.utc(2020, 7, 31, 10, 20).in_time_zone
    far = Time.zone.local(2045, 7, 1)
    [
      winter.zone, summer.zone, far.zone, Time.zone.local(1950, 7, 1).zone,
      winter.strftime("%H:%M %Z"), summer.strftime("%H:%M %Z"),
      winter.dst?.to_s, summer.dst?.to_s, far.dst?.to_s,
      Time.zone.local(2020, 3, 8, 12).seconds_since_midnight.to_i.to_s,
      Time.utc(2020, 1, 1).zone, Time.zone.at(1_580_466_030).to_s, Time.zone.name,
    ]
  end

  def self.zone_days
    today = Time.zone.today
    [
      today.to_s == Date.current.to_s, Time.zone.tomorrow == today + 1, Time.zone.yesterday == today - 1,
      today.beginning_of_month.day == 1, 2.days.from_now.to_date == today + 2, today.to_s.length == 10,
      1.day.ago.utc_offset == (Time.current - 1.day).utc_offset,
    ]
  end
"##;

pub const SCRIPT: &str = r##"want = ["EST", "EDT", "EDT", "EDT", "05:20 EST", "06:20 EDT", "false", "true", "true", "43200", "UTC",
  "2020-01-31 05:20:30 -0500", "Eastern Time (US & Canada)"]
got = Article.zone_readings
raise got.inspect unless got == want
got = Article.zone_days
raise got.inspect unless got == [true] * 7
puts "zone readers passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/application.rb",
            "    # config.time_zone = \"Central Time (US & Canada)\"\n",
            "    config.time_zone = \"Eastern Time (US & Canada)\"\n",
        )
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord\n{MODEL}"))
}
