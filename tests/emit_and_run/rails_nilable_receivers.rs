//! Rails' methods on a value that may be nil, or on whatever a request parameter held.
//! The expected values are Rails 8.1.4's own.

#[test]
fn a_nilable_value_answers_as_rails_does() {
    let run = super::emit_and_run::real_blog()
        .write(
            "app/models/figure.rb",
            r#"class Figure
  def self.half(n)
    n > 1 ? n / 2.0 : nil
  end

  def self.whole(n)
    n > 1 ? n * 1000 : nil
  end

  def self.shown(n)
    [half(n).to_fs(:delimited), whole(n).to_fs(:delimited, delimiter: "."), whole(n).to_fs(:human_size)]
  end

  def self.day(text)
    text.to_date
  end

  def self.touch_first
    article = Article.find_by(title: "figures")
    article.increment!(:id, 0)
    article.title
  end
end
"#,
        )
        .run_ruby(
            r##"def check(name, got, want) = got == want || raise("#{name}: want #{want.inspect}, got #{got.inspect}")
def raised = (yield; "nothing")
check "numbers", Figure.shown(5000), ["2,500.0", "5.000.000", "4.77 MB"]
error = begin; Figure.shown(1); rescue NoMethodError => e; e.message; end
check "nil", error, "undefined method 'to_fs' for nil"
check "a day", Figure.day("2020-02-29").to_s, "2020-02-29"
check "a day in words", Figure.day("3rd Feb 2001 04:05").to_s, "2001-02-03"
check "two digits", Figure.day("20-02-01").to_s, "0020-02-01"
check "blank", [Figure.day(""), Figure.day(" \n")], [nil, nil]
check "no day", (begin; Figure.day("x"); rescue Date::Error => e; e.message; end), "invalid date"
Article.create!(title: "figures", body: "long enough a body")
check "a record", Figure.touch_first, "figures"
puts "nilable receivers passed"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("nilable receivers passed"), "{}", run.stdout);
}

#[test]
fn a_request_parameter_is_read_as_a_day() {
    super::emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"/day\" => \"days#show\"\n")
        .write(
            "app/controllers/days_controller.rb",
            r#"class DaysController < ApplicationController
  def show
    from = params[:from]&.to_date || Date.new(2000, 1, 1)
    till = params[:till].present? ? params[:till].to_date.end_of_month : nil
    at = params[:q] ? Date.parse(params[:q][:at]) : nil
    render plain: [from, till, at].map(&:to_s).join(",")
  end
end
"#,
        )
        .write(
            "test/controllers/days_controller_test.rb",
            r#"require "test_helper"

class DaysControllerTest < ActionDispatch::IntegrationTest
  test "days" do
    get "/day"
    assert_equal "2000-01-01,,", response.body
    get "/day", params: { from: "2020-02-03", till: "2020-02-03", q: { at: "2021-05-06" } }
    assert_equal "2020-02-03,2020-02-29,2021-05-06", response.body
    get "/day", params: { from: "" }
    assert_equal "2000-01-01,,", response.body
  end
end
"#,
        )
        .run_test("test/controllers/days_controller_test.rb")
        .assert_passes();
}
