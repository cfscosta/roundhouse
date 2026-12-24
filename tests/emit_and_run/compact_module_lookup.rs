use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/record.rb", "class Record < ApplicationRecord\n  self.abstract_class = true\nend\n")
        .write("app/models/export/record.rb", "module Export\n  class Record < ApplicationRecord\n    self.abstract_class = true\n    self.table_name_prefix = \"export_\"\n  end\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"items\", force: :cascade do |t|\n    t.string \"name\"\n  end\n\n  create_table \"export_wides\", force: :cascade do |t|\n    t.string \"name\"\n  end\nend\n")
}

fn passes(app: emit_and_run::Overlay, got: &str, expected: &str) {
    let run = app.run_ruby(&format!("got = {got}\nraise got.inspect unless got == {expected}\nputs \"probe passed\"\n"));
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
fn a_compact_module_skips_the_module_its_name_goes_through() {
    passes(
        app()
            .write("app/models/export/inner/item.rb", "module Export::Inner\n  class Item < Record\n  end\nend\n")
            .write("app/models/export/inner/wide.rb", "module Export\n  module Inner\n    class Wide < Record\n    end\n  end\nend\n"),
        "[Export::Inner::Item, Export::Inner::Wide].map { |k| k.create!(name: \"n\"); [k.superclass.name, k.table_name, k.count] }",
        "[[\"Record\", \"items\", 1], [\"Export::Record\", \"export_wides\", 1]]",
    );
}

#[test]
fn a_rooted_reopening_of_a_compact_module_skips_it_too() {
    passes(
        app().write("app/models/export/inner/item.rb", "module Export::Inner\n  module ::Export::Inner\n    class Item < Record\n    end\n  end\nend\n"),
        "[Export::Inner::Item.superclass.name, Export::Inner::Item.table_name]",
        "[\"Record\", \"items\"]",
    );
}

#[test]
fn a_compact_class_name_opens_no_scope_for_its_superclass() {
    passes(
        app().write("app/models/export/item.rb", "class Export::Item < Record\nend\n"),
        "[Export::Item.superclass.name, Export::Item.table_name]",
        "[\"Record\", \"items\"]",
    );
}

fn forms() -> emit_and_run::Overlay {
    app()
        .write("app/models/form.rb", "class Form\n  include ActiveModel::Model\n  attr_accessor :title\n  validates :title, presence: true\nend\n")
        .write("app/models/export/form.rb", "module Export\n  class Form\n    include ActiveModel::Model\n    attr_accessor :label\n    validates :label, presence: true\n  end\nend\n")
}

#[test]
fn a_form_object_inherits_from_the_form_ruby_finds() {
    passes(
        forms()
            .write("app/models/export/inner/sheet.rb", "module Export::Inner\n  class Sheet < Form\n    attr_accessor :size\n  end\nend\n")
            .write("app/models/export/inner/page.rb", "module Export\n  module Inner\n    class Page < Form\n      attr_accessor :size\n    end\n  end\nend\n"),
        "[Export::Inner::Sheet.new(title: \"t\"), Export::Inner::Sheet.new, Export::Inner::Page.new(label: \"l\"), Export::Inner::Page.new].map { |f| [f.class.superclass.name, f.valid?, f.errors.full_messages] }",
        "[[\"Form\", true, []], [\"Form\", false, [\"Title can't be blank\"]], [\"Export::Form\", true, []], [\"Export::Form\", false, [\"Label can't be blank\"]]]",
    );
}

const REGISTRIES: &str = r##"module Registry
  def self.kind
    "top"
  end
end

module Kit
  module Registry
    def self.kind
      "kit"
    end
  end

  module Labels
    def label
      "#{kind} label"
    end
  end
end

module Kit::Hooks
  class Engine < ::Rails::Engine
    initializer "kit.registry" do
      ActiveSupport.on_load :active_record do
        Registry.extend Kit::Labels
      end
    end
  end
end
"##;

#[test]
fn a_load_hook_in_a_compact_module_extends_the_constant_ruby_finds() {
    let labels = |receiver: &str| {
        emit_and_run::real_blog()
            .write("lib/registry.rb", REGISTRIES)
            .write("app/controllers/registries_controller.rb", &format!("class RegistriesController < ApplicationController\n  def show\n    render plain: {receiver}.label\n  end\nend\n"))
            .check_errors()
            .into_iter()
            .filter(|e| e.contains("`label`"))
            .collect::<Vec<_>>()
    };
    assert_eq!(labels("Registry"), Vec::<String>::new());
    let kit = labels("Kit::Registry");
    assert!(matches!(kit.as_slice(), [e] if e.contains("no known method `label` on Kit::Registry")), "{kit:#?}");
}

const TESTS: &str = r#"require "test_helper"

class BaseTest < ActiveSupport::TestCase
end

module Mailers
  class BaseTest < ActionMailer::TestCase
  end
end

module Mailers::Deep
  class NumberTest < BaseTest
    test "adds" do
      assert_equal 3, 1 + 2
    end
  end
end
"#;

#[test]
fn a_test_class_in_a_compact_module_runs_on_the_base_ruby_finds() {
    let (tree, _) = emit_and_run::real_blog().write("test/models/number_test.rb", TESTS).emit(roundhouse::project::BuildTarget::Ruby);
    let emitted = tree.join("test/models/mailers_deep_number_test.rb");
    assert!(emitted.exists(), "the tests of Mailers::Deep::NumberTest were left out");
}
