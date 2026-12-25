//! A send of a parameter every caller passes a Symbol literal (#2180), in an app's module and class. Answers are
//! CRuby 4.0.9's for the same files.

use super::emit_and_run;

const DESCRIBE: &str = r##"module Describe
  def self.direct(gadget, role)
    gadget.public_send(role)
  end

  def self.direct_name(gadget, role)
    gadget.public_send("#{role}_name")
  end

  def self.outer(gadget, role)
    direct(gadget, role)
  end

  def self.hidden(gadget, role)
    gadget.send(role)
  end
end
"##;

const PART: &str = r#"class Part
  def owner = "own"
  def maker = "make"
  def owner_name = "Olga"
  def maker_name = "Max"

  def summary
    [Describe.direct(self, :owner), Describe.outer(self, :maker), Describe.direct_name(self, :owner),
     Describe.direct_name(self, :maker), Describe.hidden(self, :secret), pick(:owner)]
  end

  def pick(role) = public_send(role)

  private

  def secret = "hush"
end
"#;

pub const SCRIPT: &str = r#"
got = Part.new.summary
raise "summary: #{got.inspect}" unless got == ["own", "make", "Olga", "Max", "hush", "own"]
puts "param selector passed"
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/describe.rb", DESCRIBE)
        .write("app/models/part.rb", PART)
}
