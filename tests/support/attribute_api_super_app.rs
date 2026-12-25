//! A model's own accessor calls `super` into the accessor `attribute` generates (#1362), on an Active Record model and
//! on an `ActiveModel::Attributes` form. The answers are activerecord 8.1.4's. Shared by
//! `emit_and_run::attribute_api_super` (ruby) and `spinel_toolchain::attribute_api_super`.

use super::emit_and_run;

const MODEL: &str = r#"
  attribute :mood, :string
  attribute :tone, :string
  attribute :level, :integer
  attribute :agree, :boolean
  attribute :shade, :string, default: "Dee"

  def mood=(v)
    super(v.to_s.upcase)
  end

  def tone
    super.to_s.downcase
  end

  def level=(v)
    super
  end

  def agree
    super || false
  end

  def shade
    super.upcase
  end
"#;

const FORM: &str = r#"class MoodForm
  include ActiveModel::Model
  include ActiveModel::Attributes

  attribute :mood, :string
  attribute :count, :integer

  def mood=(v)
    super(v.to_s.upcase)
  end

  def count
    super.to_i * 2
  end
end
"#;

const SUBFORM: &str = "class SubMoodForm < MoodForm\n  attribute :extra, :integer\nend\n";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord{MODEL}\n"))
        .write("app/models/mood_form.rb", FORM)
        .write("app/models/sub_mood_form.rb", SUBFORM)
}

pub const SCRIPT: &str = r##"def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
a = Article.new(mood: "happy", tone: "LOUD", level: "7", agree: "0")
check("accessors", [a.mood, a.tone, a.level, a.agree], ["HAPPY", "loud", 7, false])
check("what is stored", [a[:mood], a[:tone]], ["HAPPY", "LOUD"])
bare = Article.new
check("unset", [bare.mood, bare.tone, bare.level, bare.agree], [nil, "", nil, false])
check("a default under the reader", bare.shade, "DEE")
bare.shade = "dim"
check("written over the default", bare.shade, "DIM")
bare.mood = "low"
bare.agree = "1"
check("assigned", [bare.mood, bare.agree], ["LOW", true])
f = MoodForm.new(mood: "happy", count: "4")
check("a form", [f.mood, f.count], ["HAPPY", 8])
s = SubMoodForm.new(mood: "happy", count: "4", extra: "5")
check("a form's subclass", [s.mood, s.count, s.extra], ["HAPPY", 8, 5])
check("a form's subclass, unset", [SubMoodForm.new.mood, SubMoodForm.new.count], [nil, 0])
puts "attribute super passed"
"##;
