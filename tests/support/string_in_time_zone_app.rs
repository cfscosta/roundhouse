//! `String#in_time_zone`: ActiveSupport's `Time.zone.parse(self)`. The expected values are Rails 8.1.4's under the
//! default UTC zone. Shared by `emit_and_run::string_in_time_zone` (ruby) and the Spinel lane.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().edit(
        "app/models/article.rb",
        "class Article < ApplicationRecord\n",
        "class Article < ApplicationRecord\n  def self.zone_probe(text)\n    t = \"#{text}\".in_time_zone\n    t.nil? ? \"nil\" : t.strftime(\"%F %T %z\")\n  end\n",
    )
}

pub const SCRIPT: &str = r#"got = [Article.zone_probe("2026-12-01 09:30:00"), Article.zone_probe(""), Article.zone_probe("2026-12-01")]
raise "got #{got.inspect}" unless got == ["2026-12-01 09:30:00 +0000", "nil", "2026-12-01 00:00:00 +0000"]
puts "in_time_zone passed"
"#;
