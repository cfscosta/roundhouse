//! Jbuilder templates over one small app; each expected body is what Rails 8.1.4 + jbuilder 2.15.1 render.

use super::emit_and_run;

/// `(action, template, body)`.
pub type Case = (&'static str, &'static str, &'static str);

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "widgets", force: :cascade do |t|
    t.string "name"
    t.string "kind"
    t.integer "size"
    t.date "due_on"
    t.datetime "created_at"
  end
  create_table "gadgets", force: :cascade do |t|
    t.string "name"
    t.integer "widget_id"
    t.datetime "made_at"
  end
end
"#;

const IVARS: &str = r#"    @widget = Widget.find(1)
    @other = Widget.find(2)
    @widgets = Widget.order(:id).to_a
    @gadget = Gadget.find(1)
"#;

const SEED: &str = r#"at = Time.at(1796637670, 123456, :usec).utc
Widget.create!(name: "alpha", size: 3, due_on: "2026-12-07", created_at: at)
Widget.create!(name: "beta", kind: "k", size: 5, created_at: at)
Gadget.create!(name: "g1", widget_id: 1, made_at: at)
def render(action)
  env = { "REQUEST_METHOD" => "GET", "PATH_INFO" => "/#{action}", "QUERY_STRING" => "", "rack.input" => StringIO.new("") }
  body = +""
  Main.run_rack(env)[2].each { |part| body << part }
  body
end
"#;

pub fn app(templates: &[(&str, &str)], partials: &[(&str, &str)]) -> emit_and_run::Overlay {
    let mut controller = String::from("class WidgetsController < ApplicationController\n");
    let mut routes = String::from("Rails.application.routes.draw do\n");
    let mut overlay = emit_and_run::empty_app();
    for (action, template) in templates {
        controller.push_str(&format!("  def {action}\n{IVARS}  end\n\n"));
        routes.push_str(&format!("  get \"{action}\", to: \"widgets#{action}\", defaults: {{ format: :json }}\n"));
        overlay = overlay.write(&format!("app/views/widgets/{action}.json.jbuilder"), template);
    }
    for (path, template) in partials {
        overlay = overlay.write(&format!("app/views/{path}.json.jbuilder"), template);
    }
    controller.push_str("end\n");
    routes.push_str("end\n");
    overlay
        .write("db/schema.rb", SCHEMA)
        .write("config/routes.rb", &routes)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/widget.rb", "class Widget < ApplicationRecord\n  has_many :gadgets\nend\n")
        .write("app/models/gadget.rb", "class Gadget < ApplicationRecord\n  belongs_to :widget\nend\n")
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("app/controllers/widgets_controller.rb", &controller)
}

pub fn assert_renders(cases: &[Case], partials: &[(&str, &str)]) {
    let templates: Vec<(&str, &str)> = cases.iter().map(|(action, template, _)| (*action, *template)).collect();
    let mut checks = String::from("wrong = []\n");
    for (action, _, body) in cases {
        checks.push_str(&format!(
            "got = begin; render({action:?}); rescue StandardError => e; e.message; end\nwrong << \"{action}: #{{got}}\" unless got == {}\n",
            ruby_string(body)
        ));
    }
    checks.push_str("raise wrong.join(\"\\n\") unless wrong.empty?\n");
    app(&templates, partials).run_ruby(&format!("{SEED}{checks}")).assert_passes();
}

pub fn assert_refused(templates: &[(&str, &str)], construct: &str) {
    let mut checks = String::from("wrong = []\n");
    for (action, _) in templates {
        checks.push_str(&format!(
            "got = begin; render({action:?}); rescue RuntimeError => e; e.message; end\nwrong << \"{action}: #{{got}}\" unless got.start_with?({:?})\n",
            format!("roundhouse: {construct} not supported")
        ));
    }
    checks.push_str("raise wrong.join(\"\\n\") unless wrong.empty?\n");
    app(templates, &[]).run_ruby(&format!("{SEED}{checks}")).assert_passes();
}

fn ruby_string(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}
