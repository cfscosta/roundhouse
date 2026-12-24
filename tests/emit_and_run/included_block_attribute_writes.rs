//! A Concern's `included do` that declares `class_attribute`s and then
//! gives them values, by `self.name =` or through one of its class
//! methods that only writes them. Every includer gets the attributes
//! with those values (responders' `ActionController::RespondWith`).

use super::emit_and_run;
use emit_and_run::Overlay;
use roundhouse::project::BuildTarget;

const CONCERN: &str = r#"module Sized
  extend ActiveSupport::Concern

  included do
    class_attribute :page_size, :unit
    self.page_size = 50
    reset_unit
  end

  class_methods do
    def reset_unit
      self.unit = "items"
    end
  end
end
"#;

const OTHER_STATEMENT: &str = r#"module Sized
  extend ActiveSupport::Concern

  included do
    class_attribute :page_size
    self.page_size = 50
    Registry.note(self)
  end
end
"#;

fn app(concern: &str) -> Overlay {
    emit_and_run::empty_app()
        .write("app/models/sized.rb", concern)
        .write("app/models/registry.rb", "class Registry\n  def self.note(klass)\n    klass\n  end\nend\n")
        .write("app/models/listing.rb", "class Listing\n  include Sized\nend\n")
        .write("app/models/short_listing.rb", "class ShortListing < Listing\n  self.page_size = 5\nend\n")
}

#[test]
fn values_written_in_the_block_reach_every_includer() {
    app(CONCERN)
        .run_ruby(
            r#"
raise "page_size #{Listing.page_size.inspect}" unless Listing.page_size == 50
raise "unit #{Listing.unit.inspect}" unless Listing.unit == "items"
raise "instance #{Listing.new.page_size.inspect}" unless Listing.new.page_size == 50
raise "subclass #{ShortListing.page_size.inspect}" unless ShortListing.page_size == 5
raise "parent moved" unless Listing.page_size == 50
raise "inherited unit" unless ShortListing.unit == "items"
puts "ALL OK"
"#,
        )
        .assert_passes();
}

#[test]
fn the_block_is_expanded_for_spinel() {
    let (emitted, _errors) = app(CONCERN).emit(BuildTarget::Spinel);
    let source = std::fs::read_to_string(emitted.join("app/models/listing.rb")).expect("listing.rb emitted");
    assert!(source.contains("def self.page_size"), "no reader on the includer:\n{source}");
    assert!(source.contains("def self.unit"), "no reader on the includer:\n{source}");
}

// The write is carried; the call on another receiver is not, and says so.
#[test]
fn a_statement_the_block_cannot_carry_is_an_error() {
    let errors = app(OTHER_STATEMENT).check_errors();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("Registry.note(self)") && errors[0].contains("Listing"), "{errors:#?}");
}

/// Runs `listing` with the Concern and asserts what the block leaves in
/// `[page_size, unit]`, the value ActiveSupport 8.1 gives.
fn leaves(app: Overlay, page_size: &str, unit: &str) {
    app.run_ruby(&format!(
        "got = [Listing.page_size, Listing.unit]\nraise got.inspect unless got == [{page_size}, {unit}]\nputs \"ALL OK\"\n"
    ))
    .assert_passes();
}

const ROWED: &str = "module Rowed\n  extend ActiveSupport::Concern\n\n  class_methods do\n    def reset_unit\n      self.unit = \"rows\"\n    end\n  end\nend\n";

// Ruby calls the includer's own class method, when the class has it by the `include`.
#[test]
fn an_includers_own_method_above_the_include_is_the_one_called() {
    let own = "  def self.reset_unit\n    self.unit = \"rows\"\n  end\n";
    leaves(app(CONCERN).write("app/models/listing.rb", &format!("class Listing\n{own}\n  include Sized\nend\n")), "50", "\"rows\"");
}

#[test]
fn a_written_value_may_read_the_class() {
    for write in ["self.page_size = self.unit", "self.page_size = unit"] {
        let concern = format!(
            "module Sized\n  extend ActiveSupport::Concern\n\n  included do\n    class_attribute :unit, :page_size\n    self.unit = 7\n    {write}\n  end\nend\n"
        );
        leaves(app(&concern), "7", "7");
    }
}

// ActiveSupport keeps the value in no ivar: `@unit` is nil there, and would be 7 here.
#[test]
fn a_written_value_that_reads_the_attributes_ivar_is_an_error() {
    let concern = "module Sized\n  extend ActiveSupport::Concern\n\n  included do\n    class_attribute :unit, :page_size\n    self.unit = 7\n    self.page_size = @unit\n  end\nend\n";
    let errors = app(concern).check_errors();
    assert!(errors.iter().any(|e| e.contains("self.page_size = @unit")), "{errors:#?}");
}

#[test]
fn writes_run_in_the_blocks_order() {
    let registry = "class Registry\n  def self.log\n    @log ||= []\n  end\n\n  def self.note(value)\n    log << value\n    value\n  end\nend\n";
    for (body, got) in [
        ("class_attribute :page_size, default: 10\n    class_attribute :unit\n    self.page_size = 20", "[20, nil, []]"),
        ("class_attribute :unit\n    class_attribute :page_size, default: Registry.note(1)\n    self.unit = Registry.note(2)", "[1, 2, [1, 2]]"),
        ("class_attribute :page_size, :unit\n    self.page_size = Registry.note(1)\n    self.page_size = 5", "[5, nil, [1]]"),
        ("class_attribute :page_size, :unit\n    self.unit = Registry.note(1)\n    self.page_size = Registry.note(2)", "[2, 1, [1, 2]]"),
        ("class_attribute :unit, :page_size\n    class_attribute :page_size\n    self.page_size = Registry.note(1)", "[1, nil, [1]]"),
    ] {
        let concern = format!("module Sized\n  extend ActiveSupport::Concern\n\n  included do\n    {body}\n  end\nend\n");
        app(&concern)
            .write("app/models/registry.rb", registry)
            .run_ruby(&format!(
                "got = [Listing.page_size, Listing.unit, Registry.log]\nraise got.inspect unless got == {got}\nputs \"ALL OK\"\n"
            ))
            .assert_passes();
    }
}

// NoMethodError in Ruby.
#[test]
fn a_write_before_its_declaration_is_an_error() {
    let concern = "module Sized\n  extend ActiveSupport::Concern\n\n  included do\n    self.page_size = 7\n    class_attribute :page_size\n  end\nend\n";
    let errors = app(concern).check_errors();
    assert!(errors.iter().any(|e| e.contains("self.page_size = 7")), "{errors:#?}");
}

// The Concern's class methods are extended just before its block runs, so they win over what was there.
#[test]
fn the_concerns_own_method_wins_over_an_extended_modules() {
    let plain = "module Rowed\n  def reset_unit\n    self.unit = \"rows\"\n  end\nend\n";
    let inherited = "module Rowed\n  include Other\nend\n";
    let other = plain.replace("Rowed", "Other");
    for rowed in [plain, inherited] {
        let app = app(CONCERN)
            .write("app/models/rowed.rb", rowed)
            .write("app/models/other.rb", &other)
            .write("app/models/listing.rb", "class Listing\n  extend Rowed\n  include Sized\nend\n");
        leaves(app, "50", "\"items\"");
    }
}

// Ruby calls the last one included; the copy an includer gets is the first one's.
#[test]
fn a_method_two_concerns_define_is_not_called_silently() {
    let both = "module Both\n  extend ActiveSupport::Concern\n\n  include Rowed\n  include Sized\nend\n";
    for listing in ["class Listing\n  include Rowed\n  include Sized\nend\n", "class Listing\n  include Both\nend\n"] {
        let errors = app(CONCERN)
            .write("app/models/rowed.rb", ROWED)
            .write("app/models/both.rb", both)
            .write("app/models/listing.rb", listing)
            .check_errors();
        assert!(errors.iter().any(|e| e.contains("`reset_unit`")), "{errors:#?}");
    }
}

/// The values are the block's, each read where it stands and from the Concern's constants, whether or not a
/// controller includes the Concern too.
#[test]
fn a_block_shared_with_a_controller_runs_the_same_on_a_plain_class() {
    let concern = "module Sized\n  extend ActiveSupport::Concern\n\n  DEFAULT = 7\n\n  included do\n    class_attribute :page_size, :unit\n    @seen = page_size\n    self.page_size = DEFAULT\n    reset_unit\n  end\n\n  class_methods do\n    def reset_unit\n      self.unit = DEFAULT\n    end\n\n    def seen\n      @seen\n    end\n  end\nend\n";
    for controller in ["", "  include Sized\n"] {
        app(concern)
            .write("app/controllers/things_controller.rb", &format!("class ThingsController < ActionController::Base\n{controller}end\n"))
            .write("app/models/listing.rb", "class Listing\n  DEFAULT = 9\n  include Sized\nend\n")
            .run_ruby("got = [Listing.seen, Listing.page_size, Listing.unit]\nraise got.inspect unless got == [nil, 7, 7]\nputs \"ALL OK\"\n")
            .assert_passes();
    }
}
