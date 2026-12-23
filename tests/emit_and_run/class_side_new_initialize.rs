//! A value object built by its own class-side factory (`def self.parse =
//! new(…)`), whose readers a view formats. Before the bare `new` counted
//! as evidence for `initialize`, those readers were untyped (and a
//! `form.date_field value:` on one was refused); now they are typed and
//! the emitted view must render what Rails does.

use super::emit_and_run;

const PERIOD: &str = r#"class Period
  attr_reader :key, :from_date

  def self.parse(key)
    return custom(Date.new(2026, 1, 1)) if key.blank?

    new(key: key.to_s, from_date: Date.new(2026, 12, 1))
  end

  def self.custom(date)
    self.new(key: "custom", from_date: date)
  end

  def initialize(key:, from_date: nil)
    @key = key
    @from_date = from_date
  end
end
"#;

const TEST: &str = r#"require "test_helper"

class PeriodFieldControllerTest < ActionDispatch::IntegrationTest
  test "the factory-built period's readers render" do
    get new_article_url
    assert_response :success
    assert_select "p#from", "01/01/2026"
    assert_select "p#upto", "2026-12-01"
    assert_select "p#key", "custom"
  end
end
"#;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/period.rb", PERIOD).edit(
        "app/views/articles/_form.html.erb",
        "    <%= form.label :body %>\n",
        concat!(
            "    <p id=\"from\"><%= Period.parse(nil).from_date&.strftime(\"%d/%m/%Y\") %></p>\n",
            "    <p id=\"upto\"><%= Period.parse(\"30d\").from_date&.iso8601 %></p>\n",
            "    <p id=\"key\"><%= Period.parse(\"\").key %></p>\n",
            "    <%= form.label :body %>\n",
        ),
    )
}

#[test]
fn a_class_side_factory_types_the_readers_a_view_formats() {
    let errors = app().check_errors();
    assert!(errors.is_empty(), "{errors:?}");
    app()
        .write("test/controllers/period_field_controller_test.rb", TEST)
        .run_test("test/controllers/period_field_controller_test.rb")
        .assert_passes();
}
