//! What a Concern's `included do` runs on the class that includes it, a
//! plain class or a model, one statement kind at a time and mixed. Every
//! expected value is ActiveSupport 8.1's.

use super::emit_and_run;
use emit_and_run::Overlay;

/// `Host` includes `Conc`, whose block is `block` and whose class methods
/// are `class_methods`.
fn app(block: &str, class_methods: &str) -> Overlay {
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

const HOOKS: &str = "    def hooks\n      @hooks ||= []\n    end\n\n    def before(event, name)\n      hooks << [event, name, limit]\n    end\n";

const MIXED: &str = "    class_attribute :limit, default: 1\n    self.limit = 2\n    before :cache, :check!\n    self.limit = 3\n    before :store, :sweep!\n    extend Loud\n    delegate :size, to: :items\n    alias_method :greet, :hello\n    attr_accessor :note\n";

const MIXED_CHECK: &str = r#"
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

#[test]
fn a_mixed_block_runs_in_its_own_order() {
    app(MIXED, HOOKS).run_ruby(MIXED_CHECK).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_mixed_block_runs_in_its_own_order_on_spinel() {
    app(MIXED, HOOKS).run_spinel(MIXED_CHECK).assert_passes();
}

#[test]
fn a_named_module_is_prepended() {
    app("    prepend FirstWord\n", "")
        .run_ruby("raise Host.new.hello.inspect unless Host.new.hello == \"pre-hi\"\nputs \"ALL OK\"\n")
        .assert_passes();
}

#[test]
fn small_declarations_reach_the_class() {
    app(
        "    mattr_accessor :mode, default: :fast\n    cattr_accessor :level, default: 2\n    attr_reader :open\n    private\n    attr_reader :shut\n",
        "",
    )
    .run_ruby(
        r#"
raise Host.mode.inspect unless Host.mode == :fast && Host.new.mode == :fast
Host.level = 5
raise Host.new.level.inspect unless Host.new.level == 5
raise "open" unless Host.new.respond_to?(:open)
raise "shut" if Host.new.respond_to?(:shut)
raise "the class's own" unless Host.new.respond_to?(:hello)
puts "ALL OK"
"#,
    )
    .assert_passes();
}

#[test]
fn the_singleton_class_gets_its_accessors() {
    app("    class << self\n      attr_accessor :depth\n    end\n    self.depth = 4\n", "")
        .run_ruby("raise Host.depth.inspect unless Host.depth == 4\nputs \"ALL OK\"\n")
        .assert_passes();
}

#[test]
fn the_concerns_method_is_aliased() {
    app("    alias_method :sort_of, :kind\n", "")
        .run_ruby("raise Host.new.sort_of.inspect unless Host.new.sort_of == :conc\nputs \"ALL OK\"\n")
        .assert_passes();
}

const NOTES: &str = "class Notes\n  def self.log\n    @log ||= []\n  end\nend\n";

/// A Concern whose block notes `name`, with `head` above it.
fn noting(module: &str, head: &str, name: &str) -> String {
    format!(
        "module {module}\n  extend ActiveSupport::Concern\n{head}\n  included do\n    note_{name} :{name}\n  end\n\n  class_methods do\n    def note_{name}(value)\n      Notes.log << value\n    end\n  end\nend\n"
    )
}

#[test]
fn blocks_run_in_rubys_include_order() {
    for (host, tail, log) in [
        // A Concern's own Concerns first.
        ("class Host\n  include Outer\nend\n", "", "[:inner, :outer]"),
        // The last argument first.
        ("class Host\n  include Inner, Other\nend\n", "", "[:other, :inner]"),
        ("class Host\n  include Inner\n  include Other\nend\n", "", "[:inner, :other]"),
        // A subclass that includes it again runs no hook.
        ("class Host\n  include Inner\nend\n", "class SubHost < Host\n  include Inner\nend\n", "[:inner]"),
    ] {
        let mut app = emit_and_run::empty_app()
            .write("app/models/notes.rb", NOTES)
            .write("app/models/inner.rb", &noting("Inner", "", "inner"))
            .write("app/models/other.rb", &noting("Other", "", "other"))
            .write("app/models/outer.rb", &noting("Outer", "  include Inner\n", "outer"))
            .write("app/models/host.rb", host);
        if !tail.is_empty() {
            app = app.write("app/models/sub_host.rb", tail);
        }
        app.run_ruby(&format!("Host\nraise Notes.log.inspect unless Notes.log == {log}\nputs \"ALL OK\"\n")).assert_passes();
    }
}

// carrierwave's shape: `before` is another Concern's, included above.
#[test]
fn a_class_method_may_come_from_another_concern() {
    app("    before :cache, :check!\n", "")
        .write(
            "app/models/hooked.rb",
            "module Hooked\n  extend ActiveSupport::Concern\n\n  included do\n    class_attribute :hooks, default: []\n  end\n\n  module ClassMethods\n    def before(event, name)\n      self.hooks = hooks + [[event, name]]\n    end\n  end\nend\n",
        )
        .write("app/models/host.rb", "class Host\n  include Hooked\n  include Conc\nend\n")
        .run_ruby("raise Host.hooks.inspect unless Host.hooks == [[:cache, :check!]]\nputs \"ALL OK\"\n")
        .assert_passes();
}

#[test]
fn the_block_runs_between_the_classes_statements() {
    app("    self.limit = limit * 10\n", "")
        .write(
            "app/models/host.rb",
            "class Host\n  class_attribute :limit\n  self.limit = 2\n  include Conc\n  self.limit = limit + 1\nend\n",
        )
        .run_ruby("raise Host.limit.inspect unless Host.limit == 21\nputs \"ALL OK\"\n")
        .assert_passes();
}

#[test]
fn a_carried_block_reports_nothing_dropped() {
    let warnings = app(MIXED, HOOKS).emit_warnings(roundhouse::project::BuildTarget::Ruby);
    assert!(!warnings.iter().any(|w| w.message.contains("`included`")), "{warnings:#?}");
}

// A model is given what its own body would read, and what it is not given
// is an error naming the statement.
#[test]
fn a_models_uncarried_statement_is_an_error_naming_it() {
    let errors = |block: &str| {
        app(block, "").write("app/models/host.rb", "class Host < ActiveRecord::Base\n  include Conc\nend\n").check_errors()
    };
    let errors_of = errors("    scope :named, -> { where(name: 1) }\n    if ENV[\"LOUD\"]\n      self.table_name = \"loud\"\n    end\n");
    assert!(errors_of.len() == 1 && errors_of[0].contains("if ENV[\"LOUD\"]") && errors_of[0].contains("Host"), "{errors_of:#?}");
    assert!(errors("    before_save :kind\n").is_empty());
}

// The forms only a class body's walk reads (`class << self`, an
// `alias_method` of the block's own `def`) and an accessor beside carried
// statements reach a model as they would written in its body. (A keyword
// `alias` here still stops ingest: the module's own walk reads the block as
// an expression, which has no form for it.)
#[test]
fn a_models_block_reads_as_its_body_does() {
    emit_and_run::real_blog()
        .write(
            "app/models/concerns/limited.rb",
            "module Limited\n  extend ActiveSupport::Concern\n\n  included do\n    class_attribute :lim, default: 3\n    self.lim = 7\n    attr_accessor :note\n    class << self\n      attr_accessor :zed\n    end\n    def shout\n      \"hey\"\n    end\n    alias_method :yell, :shout\n    mattr_accessor :mode, default: :fast\n  end\nend\n",
        )
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  include Limited\n")
        .run_ruby(
            "a = Article.new\na.note = 1\nArticle.zed = 4\nraise [a.note, Article.lim, Article.zed].inspect unless [a.note, Article.lim, Article.zed] == [1, 7, 4]\nraise a.yell.inspect unless a.yell == \"hey\"\nraise Article.mode.inspect unless Article.mode == :fast && a.mode == :fast\nputs \"ALL OK\"\n",
        )
        .assert_passes();
}

// The module defines the name too, where Ruby answers the block's.
#[test]
fn a_def_the_module_shadows_is_an_error() {
    let errors = app("    def kind\n      :block\n    end\n", "").check_errors();
    assert!(errors.iter().any(|e| e.contains("def kind")), "{errors:#?}");
}

#[test]
fn what_is_not_carried_is_an_error_naming_it() {
    for statement in ["define_method(:five) { 5 }", "Loud.freeze", "unheard_of :thing", "include_something :thing"] {
        let errors = app(&format!("    {statement}\n    attr_accessor :note\n"), "").check_errors();
        let name = statement.split(['(', ' ']).next().unwrap();
        assert!(errors.len() == 1 && errors[0].contains(name), "{statement}: {errors:#?}");
    }
}

/// `Steps::One` and `Steps::Two`, each adding its name to `steps` and a
/// `before_validation` that appends it to the title.
fn stepping(app: Overlay) -> Overlay {
    let concern = |name: &str| {
        let low = name.to_lowercase();
        format!(
            "module {name}\n  extend ActiveSupport::Concern\n\n  included do\n    before_validation :mark_{low}\n    self.steps = steps + [:{low}]\n  end\n\n  def mark_{low}\n    self.title = title.to_s + \"{low} \"\n  end\nend\n"
        )
    };
    app.write("app/models/concerns/one.rb", &concern("One")).write("app/models/concerns/two.rb", &concern("Two"))
}

// A model runs `include One, Two` last argument first, as Ruby does, and
// the blocks' writes after the model's own `class_attribute` above them.
#[test]
fn a_models_blocks_run_in_rubys_order_after_what_the_model_declares_above() {
    stepping(emit_and_run::real_blog())
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  class_attribute :steps, default: []\n  include One, Two\n",
        )
        .run_ruby(
            "a = Article.new\na.valid?\nraise Article.steps.inspect unless Article.steps == [:two, :one]\nraise a.title.inspect unless a.title.start_with?(\"two one \")\nputs \"ALL OK\"\n",
        )
        .assert_passes();
}

// Controllers are not given these yet, so the block must still be reported.
#[test]
fn a_controllers_block_is_still_reported_as_dropped() {
    let shared_with_a_model = "class Host < ActiveRecord::Base\n  include Limited\nend\n";
    for host in [None, Some("class Host\n  include Limited\nend\n"), Some(shared_with_a_model)] {
        let mut app = emit_and_run::empty_app()
            .write(
                "app/controllers/concerns/limited.rb",
                "module Limited\n  extend ActiveSupport::Concern\n\n  included do\n    class_attribute :lim\n  end\nend\n",
            )
            .write(
                "app/controllers/things_controller.rb",
                "class ThingsController < ApplicationController\n  include Limited\nend\n",
            );
        if let Some(host) = host {
            app = app.write("app/models/host.rb", host);
        }
        let warnings = app.emit_warnings(roundhouse::project::BuildTarget::Ruby);
        assert!(warnings.iter().any(|w| w.message.contains("`included`")), "{host:?}: {warnings:#?}");
    }
}
