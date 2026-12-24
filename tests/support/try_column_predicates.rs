//! An override on one STI subclass must not hide the predicates generated
//! on the parent from its other descendants.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "widgets" do |t|
    t.string "type"
    t.boolean "completed", default: false
    t.string "title"
  end
end
"#)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/widget.rb", "class Widget < ApplicationRecord\nend\n")
        .write("app/models/gadget.rb", "class Gadget < Widget\n  def completed? = true\n  def title? = true\nend\n")
        .write("app/models/ordinary_widget.rb", "class OrdinaryWidget < Widget\nend\n")
        .write("app/models/probe.rb", r#"class Probe
  def self.completed(record)
    record.try(:completed?)
  end

  def self.take(records)
    records.shift.try(:completed?)
  end

  def self.titled(record)
    record.try(:title?)
  end
end
"#)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

pub const ASSERTIONS: &str = r#"raise "override" unless Probe.completed(Gadget.new(completed: false)) == true
raise "base" unless Probe.completed(Widget.new(completed: true)) == true
raise "sibling" unless Probe.completed(OrdinaryWidget.new(completed: true)) == true
raise "false" unless Probe.completed(OrdinaryWidget.new(completed: false)) == false
records = [Widget.new(completed: true), Widget.new(completed: false)]
raise "receiver evaluated twice" unless Probe.take(records) == true && records.size == 1
raise "nil" unless Probe.completed(nil).nil?
raise "unrelated" unless Probe.completed(Probe.new).nil?
raise "string" unless Probe.titled(OrdinaryWidget.new(title: "Draft")) == true
raise "blank" unless Probe.titled(OrdinaryWidget.new(title: "")) == false
"#;
