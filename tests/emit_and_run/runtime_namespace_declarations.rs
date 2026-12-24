//! A compound header under a namespace the runtime owns (`class
//! ActionText::Attachables::MissingAttachable::Addon`) looks every outer
//! constant up, and the emitter declares the ones no file defines. A prefix
//! the runtime defines is never declared, even when the app reopens a
//! namespace above it: the runtime's `MissingAttachable` is a class, and an
//! empty `module` reopening it is a TypeError at load.

use roundhouse::build_target::BuildTarget;

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("lib/action_text/attachables.rb", "module ActionText\n  module Attachables\n    LABEL = \"attachables\"\n  end\nend\n")
        .write(
            "lib/action_text/attachables/missing_attachable/addon.rb",
            "class ActionText::Attachables::MissingAttachable::Addon\n  def self.label\n    ActionText::Attachables::LABEL + \" addon\"\n  end\nend\n",
        )
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

/// The emitted class, by its path: the tree also carries the app's own file
/// under `lib/`, which declares no namespace.
fn emitted_addon(tree: &std::path::Path, namespace: &str) -> String {
    let path = tree.join("app/models").join(namespace).join("addon.rb");
    let addon = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("the addon is not in the Spinel tree: {}: {error}", path.display()));
    assert!(addon.contains("::Addon"), "{} does not define the addon:\n{addon}", path.display());
    addon
}

#[test]
fn a_class_the_runtime_defines_under_a_reopened_namespace_is_not_declared_a_module() {
    let (tree, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let addon = emitted_addon(&tree, "action_text/attachables/missing_attachable");
    assert!(
        !addon.lines().any(|l| l.trim() == "module ActionText::Attachables::MissingAttachable"),
        "the addon declares the runtime's class a module:\n{addon}"
    );
}

#[test]
fn a_class_the_runtime_defines_under_a_reopened_namespace_loads_on_ruby() {
    app()
        .run_ruby("got = ActionText::Attachables::MissingAttachable::Addon.label\nraise got.inspect unless got == \"attachables addon\"\nputs \"runtime class namespace passed\"\n")
        .assert_passes();
}

/// A namespace segment the program writes as a constant (`Parts = Gizmo` in
/// `module Net::Widget`) is that constant, here a class: it is never declared
/// a module, nor is anything below it.
fn alias_app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("lib/gizmo.rb", "class Gizmo\n  def self.kind\n    \"gizmo\"\n  end\nend\n")
        .write("lib/net/widget.rb", "module Net\n  module Widget\n    Parts = Gizmo\n  end\nend\n")
        .write(
            "lib/net/widget/parts/addon.rb",
            "class Net::Widget::Parts::Addon\n  def self.label\n    Gizmo.kind + \" addon\"\n  end\nend\n",
        )
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

#[test]
fn a_namespace_the_program_writes_as_a_constant_is_not_declared_a_module() {
    let (tree, errors) = alias_app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let addon = emitted_addon(&tree, "net/widget/parts");
    assert!(
        !addon.lines().any(|l| l.trim() == "module Net::Widget::Parts"),
        "the addon declares the program's constant a module:\n{addon}"
    );
}

#[test]
fn a_namespace_the_program_writes_as_a_constant_loads_on_ruby() {
    alias_app()
        .run_ruby("got = Net::Widget::Parts::Addon.label\nraise got.inspect unless got == \"gizmo addon\"\nraise \"not the alias\" unless Gizmo::Addon.equal?(Net::Widget::Parts::Addon)\nputs \"constant namespace passed\"\n")
        .assert_passes();
}
