//! aasm hands the record its machine belongs to from method to method and sends it names only the run knows. No call
//! site types it, so the declarations Spinel reads name the class every `include AASM` shares.

use std::collections::HashMap;
use std::path::PathBuf;

const AASM: &str = r#"module AASM
  class InstanceBase
    def initialize(instance, name = :default)
      @instance = instance
      @name = name
    end

    def fire(event_name, *args, &block)
      @instance.send(event_name, *args, &block)
    end
  end

  module Core
    class Invoker
      attr_reader :record

      def initialize(subject, record, args)
        @subject = subject
        @record = record
        @args = args
      end

      def invoke
        record.send(@subject, *@args)
      end
    end
  end
end
"#;

/// The declaration of `AASM::InstanceBase#initialize` in an app with `models`.
fn initialize(models: &[(&str, &str)]) -> String {
    declared(models, "InstanceBase", "def initialize")
}

/// The line of `class`'s declaration that starts with `start`.
fn declared(models: &[(&str, &str)], class: &str, start: &str) -> String {
    let mut tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    tree.insert("db/schema.rb".into(), b"ActiveRecord::Schema[8.0].define(version: 1) do\n  create_table \"articles\" do |t|\n    t.string \"status\"\n  end\n  create_table \"orders\" do |t|\n    t.string \"status\"\n  end\nend\n".to_vec());
    tree.insert("app/models/application_record.rb".into(), b"class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n".to_vec());
    tree.insert("app/models/aasm.rb".into(), AASM.as_bytes().to_vec());
    for (path, text) in models {
        tree.insert((*path).into(), text.as_bytes().to_vec());
    }
    let mut app = roundhouse::ingest::ingest_app_from_tree(tree.into_iter().collect()).expect("ingest");
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let files = roundhouse::emit::ruby::emit_library(&app);
    let rbs: Vec<_> = files.iter().filter(|f| f.path.extension().is_some_and(|e| e == "rbs") && f.content.contains(&format!("class {class}\n"))).collect();
    assert_eq!(rbs.len(), 1, "{:?}", files.iter().map(|f| &f.path).collect::<Vec<_>>());
    rbs[0].content.lines().find(|l| l.trim().starts_with(start)).unwrap_or_else(|| panic!("{}", rbs[0].content)).trim().to_string()
}

const ARTICLE: (&str, &str) = ("app/models/article.rb", "class Article < ApplicationRecord\n  include AASM\nend\n");
const ORDER: (&str, &str) = ("app/models/order.rb", "class Order < ApplicationRecord\n  include AASM\nend\n");

#[test]
fn the_record_is_the_one_model_that_includes_aasm() {
    assert_eq!(initialize(&[ARTICLE]), "def initialize: (Article instance, ?untyped name) -> untyped");
}

#[test]
fn the_record_of_several_models_is_the_class_they_share() {
    assert_eq!(initialize(&[ARTICLE, ORDER]), "def initialize: (ApplicationRecord instance, ?untyped name) -> untyped");
}

#[test]
fn a_module_that_includes_aasm_leaves_the_record_untyped() {
    let concern = ("app/models/concerns/stateful.rb", "module Stateful\n  include AASM\nend\n");
    assert_eq!(initialize(&[ARTICLE, concern]), "def initialize: (untyped instance, ?untyped name) -> untyped");
}

/// Spinel trusts a declaration, so an include this does not read must leave the record untyped.
#[test]
fn an_include_written_another_way_leaves_the_record_untyped() {
    let untyped = "def initialize: (untyped instance, ?untyped name) -> untyped";
    let controller = ("app/controllers/orders_controller.rb", "class OrdersController < ApplicationController\n  include AASM\nend\n");
    assert_eq!(initialize(&[ARTICLE, controller]), untyped);
    let included = ("app/models/concerns/stateful.rb", "module Stateful\n  extend ActiveSupport::Concern\n\n  included do\n    include AASM\n  end\nend\n");
    assert_eq!(initialize(&[ARTICLE, included]), untyped);
    let sent = ("app/models/order.rb", "class Order < ApplicationRecord\nend\nOrder.include(AASM)\n");
    assert_eq!(initialize(&[ARTICLE, sent]), untyped);
    let named = ("app/models/order.rb", "class Order < ApplicationRecord\n  STATES = AASM\n  include STATES\nend\n");
    assert_eq!(initialize(&[ARTICLE, named]), untyped);
}

#[test]
fn an_app_that_hands_aasm_a_value_itself_leaves_the_record_untyped() {
    let calls = ("app/models/order.rb", "class Order < ApplicationRecord\n  def shout\n    AASM::Core::Invoker.new(:upcase, \"a\", []).invoke\n  end\nend\n");
    assert_eq!(initialize(&[ARTICLE, calls]), "def initialize: (untyped instance, ?untyped name) -> untyped");
}

#[test]
fn naming_a_constant_of_aasm_is_no_include() {
    let rescues = ("app/models/order.rb", "class Order < ApplicationRecord\n  # Not one of AASM's.\n  def close\n    save!\n  rescue AASM::InvalidTransition\n    false\n  end\nend\n");
    assert_eq!(initialize(&[ARTICLE, rescues]), "def initialize: (Article instance, ?untyped name) -> untyped");
}

#[test]
fn classes_that_share_no_class_of_the_app_leave_the_record_untyped() {
    let job = ("app/models/ticket.rb", "class Ticket\n  include AASM\nend\n");
    assert_eq!(initialize(&[ARTICLE, job]), "def initialize: (untyped instance, ?untyped name) -> untyped");
}

/// Declared `untyped`, the reader would hold the ivar as any value whatever `initialize` says.
#[test]
fn the_reader_of_the_record_is_declared_too() {
    assert_eq!(declared(&[ARTICLE], "Invoker", "def initialize"), "def initialize: (untyped subject, Article record, untyped args) -> untyped");
    assert_eq!(declared(&[ARTICLE], "Invoker", "attr_reader record"), "attr_reader record: Article");
}
