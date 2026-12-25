use super::emit_and_run;
use roundhouse::expr::{Expr, ExprNode};
use roundhouse::ident::{ClassId, Symbol};
use roundhouse::project::BuildTarget;
use roundhouse::ty::Ty;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "widgets", force: :cascade do |t|
    t.string "name", null: false
    t.integer "parent_id"
  end

  create_table "gadgets", force: :cascade do |t|
    t.string "name", null: false
    t.integer "widget_id"
  end
end
"#;

const CONTROLLER: &str = r#"class WidgetsController < ApplicationController
  def index
    @widgets = Widget.order(:id)
  end

  def show
    @widget = Widget.find(params[:id])
    @gadget = Gadget.find_by!(widget_id: @widget.id)
  end
end
"#;

fn app(templates: &[(&str, &str)]) -> emit_and_run::Overlay {
    let base = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/widget.rb", "class Widget < ApplicationRecord\n  has_many :gadgets\n  has_many :children, class_name: \"Widget\", foreign_key: :parent_id\nend\n")
        .write("app/models/gadget.rb", "class Gadget < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/widgets_controller.rb", CONTROLLER)
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :widgets, only: [:index, :show]\nend\n");
    templates.iter().fold(base, |app, (name, source)| app.write(&format!("app/views/widgets/{name}.jbuilder"), source))
}

fn renders(templates: &[(&str, &str)], pages: &[(&str, &str)]) {
    let mut script = String::from(
        r##"w = Widget.create!(name: "abc")
Widget.create!(name: "de", parent_id: w.id)
Gadget.create!(name: "g", widget_id: w.id)
fetch = ->(path) do
  status, _headers, body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "", "rack.input" => StringIO.new(""))
  text = +""
  body.each { |part| text << part }
  raise "#{path}: #{status} #{text}" unless status == 200
  JSON.parse(text)
end
"##,
    );
    for (path, json) in pages {
        script.push_str(&format!("got = fetch.call(\"{path}\")\nraise \"{path}: #{{got.inspect}}\" unless got == JSON.parse('{json}')\n"));
    }
    script.push_str("puts \"ALL OK\"\n");
    let run = app(templates).run_ruby(&script);
    run.assert_passes();
    assert!(run.stdout.contains("ALL OK"), "{}", run.stdout);
}

fn local_type(templates: &[(&str, &str)], partial: &str, name: &str) -> Ty {
    fn find(e: &Expr, name: &Symbol) -> Option<Ty> {
        let read = match &*e.node {
            ExprNode::Var { name: read, .. } => read == name,
            ExprNode::Send { recv: None, method, args, .. } => method == name && args.is_empty(),
            _ => false,
        };
        if read {
            return Some(e.ty.clone().unwrap_or(Ty::Untyped));
        }
        let mut out = None;
        e.node.for_each_child(&mut |c| out = out.take().or_else(|| find(c, name)));
        out
    }
    let (_tree, app, _) = app(templates).emit_with_app(BuildTarget::Ruby);
    let view = app.views.iter().find(|v| v.jbuilder && v.name.as_str() == partial).expect("the partial");
    find(&view.body, &Symbol::from(name)).expect("a read of the local")
}

fn class(name: &str) -> Ty {
    Ty::Class { id: ClassId(Symbol::from(name)), args: vec![].into() }
}

fn holds(ty: &Ty, wanted: &[Ty]) -> bool {
    matches!(ty, Ty::Union { variants } if variants.len() == wanted.len() && wanted.iter().all(|w| variants.contains(w)))
}

const WIDGET: (&str, &str) = ("_widget.json", "json.name widget.name\njson.fresh widget.name.exclude?(\"z\")\n");
const INDEX: (&str, &str) = ("index.json", "json.array! @widgets, partial: \"widgets/widget\", as: :widget\n");

#[test]
fn a_partial_reads_the_type_its_caller_passes() {
    let templates = [
        WIDGET,
        INDEX,
        ("show.json", "json.one do\n  json.partial! \"widgets/widget\", widget: @widget\nend\njson.two @widget, partial: \"widgets/widget\", as: :widget\njson.many [@widget] do |w|\n  json.partial! \"widgets/widget\", widget: w\nend\n"),
    ];
    assert_eq!(local_type(&templates, "widgets/_widget", "widget"), class("Widget"));
    let (tree, _) = app(&templates).emit(BuildTarget::Spinel);
    let partial = std::fs::read_to_string(tree.join("app/views/widgets/_widget.json.rb"))
        .or_else(|_| std::fs::read_to_string(tree.join("app/views/widgets/_widget_json.rb")))
        .expect("the emitted partial");
    assert!(!partial.contains("exclude?"), "{partial}");
    let one = r#"{"name":"abc","fresh":true}"#;
    renders(
        &templates,
        &[
            ("/widgets.json", r#"[{"name":"abc","fresh":true},{"name":"de","fresh":true}]"#),
            ("/widgets/1.json", &format!(r#"{{"one":{one},"two":{one},"many":[{one}]}}"#)),
        ],
    );
}

#[test]
fn callers_passing_two_classes_give_their_union() {
    let templates = [
        ("_item.json", "json.name item.name\njson.kind item.is_a?(Widget) ? \"widget\" : \"gadget\"\n"),
        ("index.json", "json.array! @widgets, partial: \"widgets/item\", as: :item\n"),
        ("show.json", "json.first do\n  json.partial! \"widgets/item\", item: @widget\nend\njson.second do\n  json.partial! \"widgets/item\", item: @gadget\nend\n"),
    ];
    let ty = local_type(&templates, "widgets/_item", "item");
    assert!(holds(&ty, &[class("Widget"), class("Gadget")]), "{ty:?}");
    renders(
        &templates,
        &[
            ("/widgets.json", r#"[{"name":"abc","kind":"widget"},{"name":"de","kind":"widget"}]"#),
            ("/widgets/1.json", r#"{"first":{"name":"abc","kind":"widget"},"second":{"name":"g","kind":"gadget"}}"#),
        ],
    );
}

#[test]
fn a_local_one_caller_leaves_out_may_be_nil() {
    let templates = [
        ("_widget.json", "json.name widget.name\njson.label label.upcase if local_assigns[:label]\n"),
        INDEX,
        ("show.json", "json.partial! \"widgets/widget\", widget: @widget, label: \"new\"\n"),
    ];
    let ty = local_type(&templates, "widgets/_widget", "label");
    assert!(holds(&ty, &[Ty::Str, Ty::Nil]), "{ty:?}");
    assert_eq!(local_type(&templates, "widgets/_widget", "widget"), class("Widget"));
    renders(
        &templates,
        &[("/widgets.json", r#"[{"name":"abc"},{"name":"de"}]"#), ("/widgets/1.json", r#"{"name":"abc","label":"NEW"}"#)],
    );
}

#[test]
fn a_caller_passing_an_unknown_value_leaves_the_local_unknown() {
    let templates = [
        ("_value.json", "json.value value.to_s\n"),
        ("index.json", "json.partial! \"widgets/value\", value: \"text\"\n"),
        ("show.json", "json.partial! \"widgets/value\", value: JSON.parse(\"{\\\"a\\\":[1]}\")[\"a\"]\n"),
    ];
    let ty = local_type(&templates, "widgets/_value", "value");
    assert!(ty.is_unknown(), "{ty:?}");
    renders(&templates, &[("/widgets.json", r#"{"value":"text"}"#), ("/widgets/1.json", r#"{"value":"[1]"}"#)]);
}

#[test]
fn a_nested_and_a_recursive_partial_are_typed() {
    let templates = [
        ("_gadget.json", "json.name gadget.name\njson.fresh gadget.name.exclude?(\"g\")\n"),
        ("_node.json", "json.name node.name\njson.children node.children, partial: \"widgets/node\", as: :node\njson.gadgets node.gadgets, partial: \"widgets/gadget\", as: :gadget\n"),
        ("index.json", "json.count @widgets.size\n"),
        ("show.json", "json.partial! \"widgets/node\", node: @widget\n"),
    ];
    assert_eq!(local_type(&templates, "widgets/_node", "node"), class("Widget"));
    assert_eq!(local_type(&templates, "widgets/_gadget", "gadget"), class("Gadget"));
    renders(
        &templates,
        &[("/widgets/1.json", r#"{"name":"abc","children":[{"name":"de","children":[],"gadgets":[]}],"gadgets":[{"name":"g","fresh":false}]}"#)],
    );
}

#[test]
fn a_run_time_path_counts_as_a_render_of_each_partial_it_may_name() {
    let by_name = |call: &'static str| {
        [("_card_gadget.json", "json.card subject.name\n"), ("_card_widget.json", "json.name subject.name\n"), ("index.json", "json.partial! \"widgets/card_widget\", subject: @widgets.first\n"), ("show.json", call)]
    };
    let templates = by_name("json.partial! \"widgets/card_#{@gadget.class.name.downcase}\", subject: @gadget\n");
    assert_eq!(local_type(&templates, "widgets/_card_gadget", "subject"), class("Gadget"));
    let both = local_type(&templates, "widgets/_card_widget", "subject");
    assert!(matches!(&both, Ty::Union { variants } if variants.contains(&class("Widget")) && variants.contains(&class("Gadget"))), "{both:?}");
    renders(&templates, &[("/widgets.json", r#"{"name":"abc"}"#), ("/widgets/1.json", r#"{"card":"g"}"#)]);
    let named = by_name("json.partial! \"widgets/card_#{@gadget.name}\", @gadget.name.to_sym => 1\n");
    assert!(local_type(&named, "widgets/_card_widget", "subject").is_unknown());
}

#[test]
fn a_controllers_render_of_the_partial_counts() {
    let app = app(&[WIDGET, INDEX, ("show.json", "json.partial! \"widgets/widget\", widget: @widget\n")]).write(
        "app/models/exporter.rb",
        "class Exporter\n  def self.run(value)\n    ApplicationController.render(partial: \"widgets/widget\", formats: [:json], locals: { widget: value })\n  end\nend\n",
    );
    let (_tree, app, _) = app.emit_with_app(BuildTarget::Ruby);
    let view = app.views.iter().find(|v| v.name.as_str() == "widgets/_widget").expect("the partial");
    let mut typed = false;
    fn any_widget(e: &Expr, typed: &mut bool) {
        *typed |= matches!(&e.ty, Some(Ty::Class { id, .. }) if id.0.as_str() == "Widget");
        e.node.for_each_child(&mut |c| any_widget(c, typed));
    }
    any_widget(&view.body, &mut typed);
    assert!(!typed, "`value` has no known type, so `widget` has none: {:?}", view.body);
}
