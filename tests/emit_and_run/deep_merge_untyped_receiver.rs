use super::emit_and_run;
use roundhouse::project::BuildTarget;

fn app(widget: &str) -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table \"widgets\", force: :cascade do |t|\n    t.string \"name\"\n    t.json \"settings\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/widget.rb", &format!("class Widget < ApplicationRecord\n{widget}end\n"))
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::API\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :widgets, only: [:update]\nend\n")
}

fn passes(app: emit_and_run::Overlay, script: &str) {
    let run = app.run_ruby(&format!("{script}\nputs \"ALL OK\"\n"));
    run.assert_passes();
    assert!(run.stdout.contains("ALL OK"), "{}", run.stdout);
}

// Checked on the Spinel tree: CRuby's overlay defines `Hash#deep_merge`, so a run there passes with the call left behind.
fn spinel_source(app: emit_and_run::Overlay, path: &str) -> String {
    let (tree, errors) = app.emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    std::fs::read_to_string(tree.join(path)).expect("the emitted file")
}

const UPDATE: &str = r#"class WidgetsController < ApplicationController
  def update
    widget = Widget.find(params[:id])
    widget.update!(settings: (widget.settings || {}).deep_merge({ color: params[:color], theme: { dark: true } }))
    render json: widget.settings
  end
end
"#;

#[test]
fn a_merge_written_to_a_json_column_stores_what_rails_stores() {
    let app = || app("").write("app/controllers/widgets_controller.rb", UPDATE);
    let source = spinel_source(app(), "app/controllers/widgets_controller.rb");
    assert!(source.contains("ActiveSupport.deep_merge_for_json(widget.settings || {}, {"), "{source}");
    passes(
        app(),
        r##"[
  [nil, '{"color":"red","theme":{"dark":true}}'],
  [{ "size" => "m" }, '{"size":"m","color":"red","theme":{"dark":true}}'],
  [{ "color" => "blue", "size" => "m" }, '{"color":"red","size":"m","theme":{"dark":true}}'],
  [{ "theme" => { "dark" => false, "font" => "x" } }, '{"theme":{"dark":true},"color":"red"}'],
].each do |before, after|
  widget = Widget.create!(settings: before)
  status, _headers, body = Main.run_rack("REQUEST_METHOD" => "PATCH", "PATH_INFO" => "/widgets/#{widget.id}", "QUERY_STRING" => "color=red", "rack.input" => StringIO.new(""))
  text = +""
  body.each { |part| text << part }
  raise "#{status} #{text}" unless [status, text] == [200, after]
  stored = JSON.generate(Widget.find(widget.id).settings)
  raise stored unless stored == after
end"##,
    );
}

const PAINT: &str = "  def paint(color)
    self.settings = (settings || { theme: { font: \"y\" } }).deep_merge({ theme: { color: color } })
    save!
  end

  def shade(value)
    update!(settings: (settings || {}).deep_merge({ \"theme\" => { \"shade\" => value } }))
  end
";

#[test]
fn keys_of_one_kind_merge_deeply() {
    let source = spinel_source(app(PAINT), "app/models/widget.rb");
    assert!(!source.contains(").deep_merge("), "{source}");
    passes(
        app(PAINT),
        r#"widget = Widget.create!
widget.paint("red")
raise widget.settings.inspect unless widget.reload.settings == { "theme" => { "font" => "y", "color" => "red" } }
widget.shade(3)
raise widget.settings.inspect unless widget.reload.settings == { "theme" => { "font" => "y", "color" => "red", "shade" => 3 } }"#,
    );
}

#[test]
fn a_merge_the_program_reads_keeps_its_keys() {
    let options = "  def self.options(given)\n    given.deep_merge({ size: { w: 1 } })\n  end\n\n  def self.add!(given)\n    given.deep_merge!({ size: { w: 1 } })\n  end\n\n  def self.same(given)\n    given.deep_merge({})\n  end\n";
    let source = spinel_source(app(options), "app/models/widget.rb");
    for call in ["ActiveSupport.deep_merge(given, { size: { w: 1 } })", "ActiveSupport.deep_merge!(given, { size: { w: 1 } })"] {
        assert!(source.contains(call), "{source}");
    }
    passes(
        app(options),
        r#"got = Widget.options({ size: { h: 2 }, "size" => 0 })
raise got.inspect unless got == { size: { h: 2, w: 1 }, "size" => 0 }
given = { size: { h: 2 } }
raise given.inspect unless Widget.add!(given).equal?(given) && given == { size: { h: 2, w: 1 } }
begin
  answer = Widget.same(nil)
  raise ArgumentError, answer.inspect
rescue NoMethodError => e
  raise e.message unless e.message == "undefined method 'deep_merge' for nil"
end"#,
    );
}

#[test]
fn an_apps_own_deep_merge_is_left_alone() {
    let own = "  def self.options(given)\n    given.deep_merge({ size: 1 })\n  end\n\n  def self.count_all(given, more)\n    given.deep_merge(more)\n  end\n";
    let app = || app(own).write("app/models/bag.rb", "class Bag\n  def deep_merge(other)\n    other.size\n  end\nend\n");
    let source = spinel_source(app(), "app/models/widget.rb");
    assert!(source.contains("given.deep_merge({ size: 1 })"), "{source}");
    passes(app(), "got = [Widget.options(Bag.new), Widget.count_all(Bag.new, [1, 2])]\nraise got.inspect unless got == [1, 2]");
}

#[test]
fn a_form_with_no_safe_answer_is_an_error() {
    for (body, detail) in [
        ("  def view\n    (settings || {}).deep_merge({ color: 1 })\n  end\n", "decoded JSON value"),
        ("  def view\n    kept = settings || {}\n    kept.deep_merge({ \"theme\" => { dark: true } })\n  end\n", "decoded JSON value"),
        ("  def view\n    settings.deep_merge!({ color: 1 })\n    save!\n  end\n", "decoded JSON value"),
        ("  def paint\n    self.settings = (settings || {}).deep_merge({ color: 1 })\n  end\n\n  def view\n    paint.keys\n  end\n", "decoded JSON value"),
        ("  def self.view(given, more)\n    given.deep_merge(more)\n  end\n", "statically typed as a Hash"),
        ("  def self.view(given)\n    given.deep_merge({ a: 1 }) { |_key, old, _new| old }\n  end\n", "no-block"),
    ] {
        let (_tree, errors) = app(body).emit(BuildTarget::Spinel);
        assert!(matches!(errors.as_slice(), [e] if e.contains(detail)), "{body}\n{errors:#?}");
        // CRuby's tree has `Hash#deep_merge`.
        let (_tree, errors) = app(body).emit(BuildTarget::Ruby);
        assert!(errors.is_empty(), "{body}\n{errors:#?}");
    }
}

#[test]
fn a_column_with_its_own_writer_is_no_json_write() {
    let own = "  def settings=(value)\n    super(value.transform_values(&:to_s))\n  end\n\n  def paint\n    self.settings = (settings || {}).deep_merge({ color: 1 })\n    save!\n  end\n";
    let (_tree, errors) = app(own).emit(BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("decoded JSON value")), "{errors:#?}");
}

/// An indifferent receiver holds `"color"` for `:color`: the merge replaces it, rather than keeping the old value.
#[test]
fn an_indifferent_receiver_takes_the_symbol_keyed_value() {
    passes(
        app("").write("app/controllers/widgets_controller.rb", UPDATE),
        r##"left = ActiveSupport::HashWithIndifferentAccess.new("color" => "blue", "theme" => { "font" => "x" })
got = ActiveSupport.deep_merge_for_json(left, { color: "red", theme: { dark: true } })
raise got.inspect unless JSON.generate(got) == '{"color":"red","theme":{"font":"x","dark":true}}'"##,
    );
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_json_column_merge_runs_on_spinel() {
    app(PAINT)
        .run_spinel_with_db(
            r#"widget = Widget.create!
widget.paint("red")
raise widget.settings.inspect unless JSON.generate(Widget.find(widget.id).settings) == '{"theme":{"font":"y","color":"red"}}'
widget.shade(3)
raise widget.settings.inspect unless JSON.generate(Widget.find(widget.id).settings) == '{"theme":{"font":"y","color":"red","shade":3}}'
puts "ALL OK""#,
        )
        .assert_passes();
}
