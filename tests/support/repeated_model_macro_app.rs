//! A gem macro that accumulates into a class attribute, called more than once: the answers are ActiveRecord 8.1.4's.

use super::emit_and_run;

const GIZMO: &str = r#"module Gizmo
  module Base
    extend ActiveSupport::Concern

    included do
      class_attribute :gizmo_modules, instance_writer: false
      self.gizmo_modules ||= []
    end
  end

  module Tracking
    def tracked?
      true
    end
  end

  module Auditing
    def audited?
      true
    end
  end

  MODULES = { tracking: Tracking, auditing: Auditing }.freeze

  module Models
    def gizmo(*modules)
      include Gizmo::Base
      modules.each { |m| include Gizmo::MODULES.fetch(m) }
      self.gizmo_modules |= modules
    end
  end
end

ActiveSupport.on_load(:active_record) do
  extend Gizmo::Models
end
"#;

pub fn app(article: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("lib/gizmo.rb", GIZMO).edit(
        "app/models/article.rb",
        "class Article < ApplicationRecord\n",
        &format!("class Article < ApplicationRecord\n{article}"),
    )
}

pub const TWICE: &str = "  gizmo :tracking\n  gizmo :auditing\n";

pub const ASSERTIONS: &str = r#"raise Article.gizmo_modules.inspect unless Article.gizmo_modules == [:tracking, :auditing]
article = Article.new(title: "t")
raise "a module is missing" unless article.tracked? && article.audited?
raise article.gizmo_modules.inspect unless article.gizmo_modules == [:tracking, :auditing]
puts "repeated model macro passed"
"#;
