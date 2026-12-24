//! The expected lines are activerecord-typedstore 1.6.0's on Rails 8.1.4, with `Date` in `yaml_column_permitted_classes`.

use super::emit_and_run;

const USER: &str = r##"class User < ApplicationRecord
  typed_store :settings do |s|
    s.date :starts_on, default: Date.new(2026, 1, 2)
    s.date :ends_on
    s.date :sent_on, default: "2026-02-03"
    s.string :y, default: "2026-05-05"
    s.integer :level
  end

  def label
    starts_on.to_fs(:default)
  end

  def ending
    ends_on.to_fs(:default)
  end

  def bare
    starts_on.to_fs
  end
end
"##;

const SCRIPT: &str = r##"def raw(id)
  ActiveRecord::Base.connection.select_value("select settings from users where id = #{id}")
end
got = []
u = User.create!(name: "a")
got << raw(u.id)
got << [u.starts_on, u.ends_on, u.sent_on, u.starts_on?, u.ends_on?, u.label, u.bare].map(&:to_s)
u.update!(ends_on: "2026-03-04")
got << raw(u.id)
v = User.find(u.id)
got << [v.starts_on.class, v.ends_on.class, v.ends_on.year, v.sent_on.class, v.y.class, v.starts_on == Date.new(2026, 1, 2)]
got << ["2026-03-04", "", "x", nil, Time.utc(2026, 5, 6, 7), DateTime.new(2026, 5, 6, 7), Date.new(2026, 1, 1), "3/4/2026", "2026-02-31", "Jan 5 2026"].map { |x| v.ends_on = x; v.ends_on.to_s }
v.ends_on = "2026-03-04"
raise v.ending unless v.ending == "2026-03-04"
v.ends_on = nil
begin
  v.ending
  raise "nil answered to_fs"
rescue NoMethodError
end
v.update!(ends_on: nil, starts_on: Date.new(2027, 1, 1))
got << raw(v.id)
ActiveRecord::Base.connection.execute("insert into users (name, settings) values ('s', '---\nends_on: ''2026-06-07''\nother: 2026-08-09\n')")
w = User.find_by(name: "s")
got << [w.ends_on.class.to_s, w.ends_on.to_s, w.starts_on.to_s]
w.update!(level: "3")
got << raw(w.id)
"##;

const WANT: &[&str] = &[
    r##""---\nstarts_on: 2026-01-02\nsent_on: 2026-02-03\n\"y\": '2026-05-05'\n""##,
    r##"["2026-01-02", "", "2026-02-03", "true", "false", "2026-01-02", "2026-01-02"]"##,
    r##""---\nstarts_on: 2026-01-02\nsent_on: 2026-02-03\n\"y\": '2026-05-05'\nends_on: 2026-03-04\n""##,
    r##"[Date, Date, 2026, Date, String, true]"##,
    r##"["2026-03-04", "", "", "", "2026-05-06", "2026-05-06", "2026-01-01", "2026-04-03", "", "2026-01-05"]"##,
    r##""---\nstarts_on: 2027-01-01\nsent_on: 2026-02-03\n\"y\": '2026-05-05'\nends_on:\n""##,
    r##"["Date", "2026-06-07", "2026-01-02"]"##,
    r##""---\nstarts_on: 2026-01-02\nsent_on: 2026-02-03\n\"y\": '2026-05-05'\nends_on: 2026-06-07\nother: 2026-08-09\nlevel: 3\n""##,
];

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table \"users\", force: :cascade do |t|\n    t.text \"settings\"\n    t.string \"name\"\n  end\nend\n")
        .write("config/initializers/time_formats.rb", "Time::DATE_FORMATS[:default] = \"%Y\"\n")
        .write("app/models/user.rb", USER)
}

pub fn script() -> String {
    let mut out = String::from(SCRIPT);
    for (i, want) in WANT.iter().enumerate() {
        out.push_str(&format!("raise \"want {{0}}, got #{{got[{i}].inspect}}\".sub(\"{{0}}\", {want:?}) unless got[{i}].inspect == {want:?}\n"));
    }
    out
}
