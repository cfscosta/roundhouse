//! view_component keeps what a slot holds in one variable and sends it any name (`method_missing`), so Spinel gives the
//! send an arm for every class of the app. Its declaration names `ViewComponent::Base` where each slot of the app is
//! known to hold a component or text, and nothing where one may hold another object with a `render_in`.

use std::collections::HashMap;
use std::path::PathBuf;

const GEM: &str = r#"module ViewComponent
  class Base
    def self.renders_one(name, callable = nil)
    end
  end

  class Slot
    def __vc_component_instance=(value)
      @__vc_component_instance = value
    end

    def method_missing(symbol, *args, &block)
      @__vc_component_instance.public_send(symbol, *args, &block)
    end
  end
end
"#;

const LINK: &str = "class LinkComponent < ViewComponent::Base\n  def initialize(text)\n    @text = text\n  end\nend\n";

/// Whether the slot's writer is declared to take a component, in an app whose `CardComponent` has `body`.
fn typed(body: &str, more: &[(&str, &str)]) -> bool {
    let mut tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    tree.insert("db/schema.rb".into(), b"ActiveRecord::Schema[8.0].define(version: 1) do\nend\n".to_vec());
    tree.insert("app/models/view_component.rb".into(), GEM.as_bytes().to_vec());
    tree.insert("app/components/link_component.rb".into(), LINK.as_bytes().to_vec());
    tree.insert("app/components/card_component.rb".into(), format!("class CardComponent < ViewComponent::Base\n{body}end\n").into_bytes());
    for (path, text) in more {
        tree.insert((*path).into(), text.as_bytes().to_vec());
    }
    let mut app = roundhouse::ingest::ingest_app_from_tree(tree.into_iter().collect()).expect("ingest");
    let gem = app.sources.iter_mut().find(|s| s.path.ends_with("app/models/view_component.rb")).expect("the gem's file");
    gem.path = ".roundhouse/source_gems/view_component-3.23.2/lib/view_component.rb".into();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let files = roundhouse::emit::ruby::emit_library(&app);
    let rbs = files.iter().find(|f| f.path.extension().is_some_and(|e| e == "rbs") && f.content.contains("class Slot")).expect("the slot's sidecar");
    let line = rbs.content.lines().find(|l| l.contains("__vc_component_instance=")).unwrap_or_else(|| panic!("{}", rbs.content));
    line.contains("(ViewComponent::Base value)")
}

#[test]
fn a_slot_of_a_component_class_holds_a_component() {
    assert!(typed("  def __vc_build_link(*args, **kwargs)\n    ::LinkComponent.new(*args, **kwargs)\n  end\n\n  renders_one :link, LinkComponent\n", &[]));
}

#[test]
fn a_slot_with_no_callable_and_a_lambda_that_answers_text_hold_no_other_object() {
    assert!(typed("  renders_one :header\n", &[]));
    assert!(typed("  def _call_footer(note)\n    \"<small>#{note}</small>\".html_safe\n  end\n\n  renders_one :footer, -> { }\n", &[]));
    assert!(typed("  def _call_footer(note)\n    if note\n      \"a\"\n    else\n      LinkComponent.new(\"b\")\n    end\n  end\n\n  renders_one :footer, -> { }\n", &[]));
}

#[test]
fn a_lambda_whose_answer_is_not_known_leaves_the_slot_untyped() {
    assert!(!typed("  def _call_footer(note)\n    note\n  end\n\n  renders_one :footer, -> { }\n", &[]));
    assert!(!typed("  def _call_footer(note)\n    return note if note\n    \"a\"\n  end\n\n  renders_one :footer, -> { }\n", &[]));
    assert!(!typed("  def _call_footer(note)\n    note.html_safe\n  end\n\n  renders_one :footer, -> { }\n", &[]));
}

#[test]
fn a_class_found_as_it_runs_leaves_the_slot_untyped() {
    assert!(!typed("  def __vc_build_link(*args, **kwargs)\n    __vc_slot_component_dynamic(:link, *args, **kwargs)\n  end\n\n  renders_one :link, LinkComponent\n", &[]));
    let plain = ("app/models/plain.rb", "class Plain\n  def render_in(view)\n    \"\"\n  end\nend\n");
    assert!(!typed("  def __vc_build_link(*args, **kwargs)\n    ::Plain.new\n  end\n\n  renders_one :link, Plain\n", &[plain]));
}

#[test]
fn a_slot_this_did_not_read_or_an_app_that_writes_the_variable_leaves_it_untyped() {
    assert!(!typed("  NAMES = [:a]\n  renders_one NAMES.first, LinkComponent\n", &[]));
    let writes = ("app/models/writer.rb", "class Writer\n  def fill(slot, value)\n    slot.__vc_component_instance = value\n  end\nend\n");
    assert!(!typed("  renders_one :header\n", &[writes]));
    let spelled = ("app/models/writer.rb", "class Writer\n  # def __vc_component_instance=\n  def fill(slot, value)\n    slot.__vc_component_instance = value\n  end\nend\n");
    assert!(!typed("  renders_one :header\n", &[spelled]));
}

#[test]
fn a_component_whose_new_may_answer_another_object_leaves_the_slot_untyped() {
    const SLOT: &str = "  def __vc_build_badge(*args, **kwargs)\n    ::BadgeComponent.new(*args, **kwargs)\n  end\n\n  renders_one :badge, BadgeComponent\n";
    let plain = ("app/models/plain.rb", "class Plain\n  def render_in(view)\n    \"\"\n  end\nend\n");
    let badge = |body: &str| format!("class BadgeComponent < ViewComponent::Base\n{body}end\n");
    let file = "app/components/badge_component.rb";
    assert!(typed(SLOT, &[(file, &badge("  def new\n    1\n  end\n"))]));
    assert!(!typed(SLOT, &[plain, (file, &badge("  def self.new(*)\n    Plain.new\n  end\n"))]));
    assert!(!typed(SLOT, &[plain, (file, &badge("  class << self\n    def new(*)\n      Plain.new\n    end\n  end\n"))]));
    let factory = ("app/models/factory.rb", "module Factory\n  def new(*)\n    Plain.new\n  end\nend\n");
    assert!(!typed(SLOT, &[plain, factory, (file, &badge("  extend Factory\n"))]));
    let parent = ("app/components/app_component.rb", "class AppComponent < ViewComponent::Base\n  def self.new(*)\n    Plain.new\n  end\nend\n");
    assert!(!typed(SLOT, &[plain, parent, (file, "class BadgeComponent < AppComponent\nend\n")]));
}
