//! Bare helper `t(...)` Hash subtrees, regional single-locale fallback chains
//! (`pt-BR` with `fallbacks = true` keeping `pt` in `others`), duplicate YAML
//! keys (last-key-wins), and interpolated lazy controller keys (`t(".#{reason}")`).

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const APPLICATION_RB: &str = r#"require "rails"
module SampleApp
  class Application < Rails::Application
    config.i18n.default_locale = :"pt-BR"
    config.i18n.available_locales = [ :"pt-BR" ]
  end
end
"#;

const PRODUCTION_RB: &str = r#"Rails.application.configure do
  config.i18n.fallbacks = true
end
"#;

const EN_YML: &str = r#"en:
  hello: "Hello world"
"#;

const PT_BR_YML: &str = r#"pt-BR:
  calendar:
    weekdays:
      - domingo
      - segunda
      - terça
    number_words:
      "2": dois
      "3": três
  errors_demo:
    duplicate_key: primeiro
    other_key: ok
    duplicate_key: segundo
  admin:
    items:
      show:
        days:
          - mon
          - tue
  items:
    shared_note: "Controller fallback for %{name}"
    show:
      denied: "Access denied"
      expired: "Link expired"
      detail:
        missing: "Missing detail for %{name}"
"#;

const HELPER_RB: &str = r#"module CalendarHelper
  def number_word(n)
    t("calendar.number_words").fetch(n.to_s.to_sym, n.to_s)
  end

  def weekday_name(idx)
    t("calendar.weekdays")[idx]
  end

  def duplicate_value
    t("errors_demo.duplicate_key")
  end

  def i18n_weekday(idx)
    I18n.t("calendar.weekdays")[idx]
  end

  def other_value
    I18n.t("errors_demo.other_key")
  end
end
"#;

const CONTROLLER_RB: &str = r#"class ItemsController < ApplicationController
  def show
    render plain: [
      refuse(params[:reason] || "denied"),
      detail(params[:kind] || "missing", params[:name] || "demo"),
      fallback_msg(params[:fallback] || "shared_note", params[:name] || "demo"),
      scoped_days(params[:days_key] || "days").join(",")
    ].join("|")
  end

  private

  def refuse(reason)
    t(".#{reason}")
  end

  def detail(kind, name)
    t(".detail.#{kind}", name: name)
  end

  def fallback_msg(key, name)
    t(".#{key}", name: name)
  end

  def scoped_days(key)
    t(".#{key}", scope: :admin)
  end
end
"#;

#[test]
fn bare_helper_subtree_regional_fallback_duplicate_yaml_and_lazy_controller_run() {
    emit_and_run::empty_app()
        .write("config/application.rb", APPLICATION_RB)
        .write("config/environments/production.rb", PRODUCTION_RB)
        .write("config/locales/en.yml", EN_YML)
        .write("config/locales/pt-BR.yml", PT_BR_YML)
        .write("app/helpers/calendar_helper.rb", HELPER_RB)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/items_controller.rb", CONTROLLER_RB)
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/items\", to: \"items#show\"\nend\n")
        .run_ruby(
            r#"
raise "number_word(2)" unless CalendarHelper.number_word(2) == "dois"
raise "number_word(9)" unless CalendarHelper.number_word(9) == "9"
raise "weekday_name(1)" unless CalendarHelper.weekday_name(1) == "segunda"
raise "I18n.t array" unless CalendarHelper.i18n_weekday(2) == "terça"
raise "duplicate last-key-wins" unless CalendarHelper.duplicate_value == "segundo"
raise "other_key intact" unless CalendarHelper.other_value == "ok"

status, _headers, body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => "/items", "QUERY_STRING" => "reason=expired&kind=missing&name=Ada")
text = body.each.to_a.join
raise "status=#{status} body=#{text.inspect}" unless status == 200 && text == "Link expired|Missing detail for Ada|Controller fallback for Ada|mon,tue"
puts "ok"
"#,
        )
        .assert_passes();
}

#[test]
fn lazy_dynamic_html_key_in_controller_is_still_refused() {
    let (_tree, errors) = emit_and_run::empty_app()
        .write("config/locales/en.yml", "en:\n  posts:\n    show:\n      ok_html: '<b>ok</b>'\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write(
            "app/controllers/posts_controller.rb",
            "class PostsController < ApplicationController\n  def show\n    render plain: msg('ok')\n  end\n  private\n  def msg(k)\n    t(\".#{k}_html\")\n  end\nend\n",
        )
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/posts\", to: \"posts#show\"\nend\n")
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("_html")),
        "expected _html refusal in controller, got: {errors:?}"
    );
}
