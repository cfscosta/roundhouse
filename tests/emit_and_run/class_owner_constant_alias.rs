//! A class named through a constant its class owner assigns (`Parts = Gizmo` in `class Net::Widget`, then
//! `class Net::Widget::Parts::Addon`) is `Gizmo::Addon`. The owner's file holds it under `class Parts::Addon`:
//! `module Parts` there is a TypeError.

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("lib/gizmo.rb", "class Gizmo\n  def self.kind\n    \"gizmo\"\n  end\nend\n")
        .write("lib/net/widget.rb", "module Net\n  class Widget\n    Parts = Gizmo\n\n    module Deep\n      Other = Gizmo\n    end\n  end\nend\n")
        .write("lib/net/widget/parts/addon.rb", "class Net::Widget::Parts::Addon\n  def self.label\n    Gizmo.kind + \" addon\"\n  end\nend\n")
        .write("lib/net/widget/deep/other/point.rb", "class Net::Widget::Deep::Other::Point < StandardError\n  def self.label\n    \"point\"\n  end\nend\n")
}

#[test]
fn a_class_below_its_class_owners_constant_alias_is_the_aliased_classs() {
    let run = app().run_ruby(
        "got = Net::Widget::Parts::Addon.label\nraise got.inspect unless got == \"gizmo addon\"\nraise \"not the alias\" unless Gizmo::Addon.equal?(Net::Widget::Parts::Addon)\nraise \"not the deep alias\" unless Gizmo::Point.equal?(Net::Widget::Deep::Other::Point) && Gizmo::Point.superclass == StandardError\nputs \"class owner alias passed\"\n",
    );
    run.assert_passes();
    assert!(run.stdout.contains("class owner alias passed"), "{}", run.stdout);
}
