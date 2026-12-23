//! The apps `emit_and_run::included_block_statements` and its native half
//! run: a Concern whose `included do` mixes the statement shapes.

use super::emit_and_run;
use emit_and_run::Overlay;

/// `Host` includes `Conc`, whose block is `block` and whose class methods
/// are `class_methods`.
pub fn app(block: &str, class_methods: &str) -> Overlay {
    emit_and_run::empty_app()
        .write(
            "app/models/conc.rb",
            &format!(
                "module Conc\n  extend ActiveSupport::Concern\n\n  included do\n{block}  end\n\n  class_methods do\n{class_methods}  end\n\n  def kind\n    :conc\n  end\nend\n"
            ),
        )
        .write("app/models/loud.rb", "module Loud\n  def shout\n    \"hey\"\n  end\nend\n")
        .write("app/models/first_word.rb", "module FirstWord\n  def hello\n    \"pre-\" + super\n  end\nend\n")
        .write(
            "app/models/host.rb",
            "class Host\n  def hello\n    \"hi\"\n  end\n\n  def items\n    [1, 2]\n  end\n\n  include Conc\nend\n",
        )
}

pub const HOOKS: &str = "    def hooks\n      @hooks ||= []\n    end\n\n    def before(event, name)\n      hooks << [event, name, limit]\n    end\n";

pub const MIXED: &str = "    class_attribute :limit, default: 1\n    self.limit = 2\n    before :cache, :check!\n    self.limit = 3\n    before :store, :sweep!\n    extend Loud\n    delegate :size, to: :items\n    alias_method :greet, :hello\n    attr_accessor :note\n";

pub const MIXED_CHECK: &str = r#"
raise Host.hooks.inspect unless Host.hooks == [[:cache, :check!, 2], [:store, :sweep!, 3]]
raise Host.limit.inspect unless Host.limit == 3
raise Host.shout.inspect unless Host.shout == "hey"
host = Host.new
raise host.size.inspect unless host.size == 2
raise host.greet.inspect unless host.greet == "hi"
host.note = 4
raise host.note.inspect unless host.note == 4
puts "ALL OK"
"#;

// One statement of each remaining shape; the values are ActiveSupport 8.1's.
const SHAPES: &str = r#"module Shapes
  extend ActiveSupport::Concern
  LIMIT = 12

  included do
    self.level = 5
    note :x
    note :y
    make :foo
    attr_accessor :secret
    private :secret
    class_attribute :lim, instance_writer: false
    class_attribute :tags, default: [], instance_predicate: false
    self.lim = 2
    mark LIMIT
  end

  class_methods do
    def note(value)
      @notes = notes + [value]
    end

    def notes
      @notes || []
    end

    def make(name)
      define_method("mk_#{name}") { name.to_s }
    end

    def mark(value)
      @mark = value
    end

    def marked
      @mark
    end
  end
end
"#;

const SHAPES_HOST: &str = "class Host\n  class << self\n    attr_accessor :level\n  end\n\n  include Shapes\nend\n";

pub const SHAPES_CHECK: &str = r#"
got = [Host.level, Host.notes, Host.new.mk_foo, Host.new.respond_to?(:secret), Host.new.respond_to?(:secret=),
       Host.lim, Host.tags, Host.new.respond_to?(:lim=), Host.respond_to?(:tags?), Host.marked]
raise got.inspect unless got == [5, [:x, :y], "foo", false, true, 2, [], false, false, 12]
puts "ALL OK"
"#;

pub fn shapes() -> Overlay {
    emit_and_run::empty_app()
        .write("app/models/shapes.rb", SHAPES)
        .write("app/models/host.rb", SHAPES_HOST)
}
