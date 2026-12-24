//! What a Concern's `included do` runs on the class that includes it, a
//! plain class or a model, one statement kind at a time and mixed. Every
//! expected value is ActiveSupport 8.1's.

use super::emit_and_run;
use super::included_block_app::{app, shapes, HOOKS, MIXED, MIXED_CHECK, SHAPES_CHECK};
use emit_and_run::Overlay;

#[test]
fn a_mixed_block_runs_in_its_own_order() {
    app(MIXED, HOOKS).run_ruby(MIXED_CHECK).assert_passes();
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
            "module Limited\n  extend ActiveSupport::Concern\n\n  included do\n    class_attribute :lim, default: 3\n    self.lim = 7\n    attr_accessor :note\n    class << self\n      attr_accessor :zed\n    end\n    def shout\n      \"hey\"\n    end\n    alias_method :yell, :shout\n    mattr_accessor :mode, default: :fast\n    %w[draft live].each do |state|\n      define_method(\"#{state}_label\") { state }\n    end\n  end\nend\n",
        )
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  include Limited\n")
        .run_ruby(
            "a = Article.new\na.note = 1\nArticle.zed = 4\nraise [a.note, Article.lim, Article.zed].inspect unless [a.note, Article.lim, Article.zed] == [1, 7, 4]\nraise a.yell.inspect unless a.yell == \"hey\"\nraise a.live_label.inspect unless a.draft_label == \"draft\" && a.live_label == \"live\"\nraise Article.mode.inspect unless Article.mode == :fast && a.mode == :fast\nputs \"ALL OK\"\n",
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

#[test]
fn the_remaining_shapes_run() {
    shapes().run_ruby(SHAPES_CHECK).assert_passes();
}

// Ruby only: Spinel refuses an accessor with no `default:`.
#[test]
fn a_class_variable_accessor_with_no_default_sits_beside_an_attribute() {
    app("    class_attribute :limit, default: 3\n    cattr_accessor :mode\n", "")
        .run_ruby("Host.mode = 2\nraise [Host.limit, Host.mode].inspect unless [Host.limit, Host.mode] == [3, 2]\nputs \"ALL OK\"\n")
        .assert_passes();
}

const NOTING: &str = "  def self.note(value)\n    (@notes ||= []) << value\n  end\n\n  def self.notes\n    @notes\n  end\n";

fn concern(name: &str, body: &str) -> String {
    format!("module {name}\n  extend ActiveSupport::Concern\n\n{body}end\n")
}

/// A Concern the block includes runs between the statements above and below that `include`, on a model as on a plain
/// class, and one it includes in turn inside that.
#[test]
fn an_include_in_a_block_runs_where_it_stands() {
    let block = |note: &str, include: &str| format!("  included do\n    self.last = :{note}\n    note :{note}\n{include}    note :{note}_end\n  end\n");
    let base = emit_and_run::real_blog()
        .write("app/models/concerns/outermost.rb", &concern("Outermost", &block("a", "    include Middle\n").replace("    self.last", "    class_attribute :last\n    self.last")))
        .write("app/models/concerns/middle.rb", &concern("Middle", &block("b", "    include Innermost\n")))
        .write("app/models/concerns/innermost.rb", &concern("Innermost", &block("c", "")));
    let host = |parent: &str| format!("class Nesting{parent}\n{NOTING}\n  note :top\n  include Outermost\n  note :bottom\nend\n");
    base.write("app/models/nesting.rb", &host(""))
        .write("app/models/nesting_row.rb", &host(" < ApplicationRecord").replace("Nesting ", "NestingRow ").replace("  note :top", "  self.table_name = \"articles\"\n  note :top"))
        .run_ruby("want = %i[top a b c c_end b_end a_end bottom]\n[Nesting, NestingRow].each { |c| raise [c, c.notes, c.last].inspect unless c.notes == want && c.last == :c }\nputs \"ok\"\n")
        .assert_passes();
}

#[test]
fn a_statement_written_twice_runs_twice() {
    emit_and_run::empty_app()
        .write("app/models/concerns/noted.rb", &concern("Noted", "  included do\n    note :x\n    note :x\n  end\n"))
        .write("app/models/host.rb", &format!("class Host\n{NOTING}\n  include Noted\nend\n"))
        .run_ruby("raise Host.notes.inspect unless Host.notes == %i[x x]\nputs \"ok\"\n")
        .assert_passes();
}

/// Ruby runs the block on the plain module that includes the Concern: what it defines is an ancestor's to the class,
/// behind the class's own method, and there for a class with none.
#[test]
fn a_block_run_on_a_plain_module_defines_an_ancestors_method() {
    emit_and_run::empty_app()
        .write("app/models/concerns/flagged.rb", &concern("Flagged", "  included do\n    alias_method :flag, :base_flag\n  end\n\n  def base_flag\n    :module\n  end\n"))
        .write("app/models/concerns/wrapper.rb", "module Wrapper\n  include Flagged\nend\n")
        .write("app/models/own.rb", "class Own\n  def flag\n    :own\n  end\n\n  include Wrapper\nend\n")
        .write("app/models/bare.rb", "class Bare\n  include Wrapper\nend\n")
        .write("app/models/direct.rb", "class Direct\n  def flag\n    :own\n  end\n\n  include Flagged\nend\n")
        .run_ruby("got = [Own, Bare, Direct].map { |c| c.new.flag }\nraise got.inspect unless got == %i[own module module]\nputs \"ok\"\n")
        .assert_passes();
}

/// One the model reaches through another Concern runs its block on the model too.
/// The model defines `title`: Rails has no method yet for a column, and `undef_method` would raise.
#[test]
fn a_dropped_statement_of_a_concerns_concern_is_an_error_on_the_model() {
    for include in ["Inner", "Outer"] {
        let errors = emit_and_run::real_blog()
            .write("app/models/concerns/inner.rb", &concern("Inner", "  included do\n    undef_method :title\n  end\n"))
            .write("app/models/concerns/outer.rb", &concern("Outer", "  include Inner\n"))
            .write("app/models/story.rb", &format!("class Story < ApplicationRecord\n  self.table_name = \"articles\"\n\n  def title\n    \"own\"\n  end\n\n  include {include}\nend\n"))
            .check_errors();
        assert!(errors.iter().any(|e| e.contains("`undef_method :title`") && e.contains("Story")), "{include}: {errors:#?}");
    }
}

/// Two plain modules that each include a Concern: Ruby's lookup takes the later one, behind what a block runs on the
/// class itself and the class's own method. The values are Ruby's.
#[test]
fn the_later_of_two_plain_modules_wins() {
    let flag = |name: &str, value: &str| concern(name, &format!("  included do\n    alias_method :flag, :{value}\n  end\n\n  def {value}\n    :{value}\n  end\n"));
    let mut app = emit_and_run::empty_app()
        .write("app/models/concerns/first.rb", &flag("First", "one"))
        .write("app/models/concerns/second.rb", &flag("Second", "two"))
        .write("app/models/concerns/wrap_first.rb", "module WrapFirst\n  include First\nend\n")
        .write("app/models/concerns/wrap_second.rb", "module WrapSecond\n  include Second\nend\n")
        .write("app/models/concerns/plain.rb", "module Plain\n  def flag\n    :plain\n  end\nend\n");
    let mut script = String::new();
    for (name, own, includes, want) in [
        ("LaterWrapper", "", "WrapFirst WrapSecond", "two"),
        ("EarlierWrapper", "", "WrapSecond WrapFirst", "one"),
        ("LaterPlain", "", "WrapFirst Plain", "plain"),
        ("DirectFirst", "", "First WrapSecond", "one"),
        ("DirectLast", "", "WrapFirst Second", "two"),
        ("OwnMethod", "  def flag\n    :own\n  end\n", "WrapFirst WrapSecond", "own"),
    ] {
        let includes: String = includes.split(' ').map(|m| format!("  include {m}\n")).collect();
        app = app.write(&format!("app/models/{}.rb", name.chars().flat_map(|c| if c.is_uppercase() { vec!['_', c.to_ascii_lowercase()] } else { vec![c] }).collect::<String>().trim_start_matches('_')), &format!("class {name}\n{own}{includes}end\n"));
        script += &format!("raise [{name}, {name}.new.flag].inspect unless {name}.new.flag == :{want}\n");
    }
    app.run_ruby(&format!("{script}puts \"ok\"\n")).assert_passes();
}

/// An alias copies the method its name has where the alias stands, above or below the block's accessor of the name.
#[test]
fn an_alias_reads_the_method_its_name_has_there() {
    let reader = "    attr_reader :value\n";
    let alias = "    alias_method :saved, :value\n    alias_method :again, :saved\n";
    for (block, want) in [(format!("{alias}{reader}"), "[:original, :original, nil]"), (format!("{reader}{alias}"), "[nil, nil, nil]")] {
        emit_and_run::empty_app()
            .write("app/models/concerns/kept.rb", &concern("Kept", &format!("  included do\n{block}  end\n")))
            .write("app/models/host.rb", "class Host\n  def value\n    :original\n  end\n\n  include Kept\nend\n")
            .run_ruby(&format!("host = Host.new\ngot = [host.saved, host.again, host.value]\nraise got.inspect unless got == {want}\nputs \"ok\"\n"))
            .assert_passes();
    }
}

/// A plain module answers no `before_action`, so the guarded call runs nothing there; it answers `include`
/// and `autoload`, whose statements the output lacks.
#[test]
fn a_guard_a_plain_module_does_not_pass_leaves_nothing_out() {
    for (guarded, dropped) in [("before_action :check if respond_to?(:before_action)", false), ("include Rest.new if respond_to?(:include)", true), ("autoload :Rest, \"rest\" if respond_to?(:autoload)", true)] {
        let errors = emit_and_run::empty_app()
            .write("app/models/rest.rb", "class Rest < Module\nend\n")
            .write("app/models/concerns/guarded.rb", &concern("Guarded", &format!("  included do\n    {guarded}\n  end\n")))
            .write("app/models/concerns/wrapper.rb", "module Wrapper\n  include Guarded\nend\n")
            .write("app/models/host.rb", "class Host\n  include Wrapper\nend\n")
            .check_errors();
        assert_eq!(errors.iter().any(|e| e.contains("Wrapper")), dropped, "{guarded}: {errors:#?}");
    }
}

/// Each statement of a block sees the class as those before it left it: an alias between two definitions of its name
/// copies the first, and a call reaches a class-side writer the block has made by then. The values are Ruby's.
#[test]
fn a_block_takes_its_steps_in_order() {
    let block = "  included do\n    alias_method :before, :value\n    attr_reader :value\n    alias_method :between, :value\n    alias_method :value, :other\n    alias_method :after, :value\n\n    class << self\n      attr_accessor :unit\n    end\n    self.unit = 7\n  end\n";
    emit_and_run::empty_app()
        .write("app/models/concerns/stepped.rb", &concern("Stepped", block))
        .write("app/models/host.rb", "class Host\n  def value\n    :original\n  end\n\n  def other\n    :other\n  end\n\n  include Stepped\nend\n")
        .run_ruby("host = Host.new\ngot = [host.before, host.between, host.after, host.value, Host.unit]\nraise got.inspect unless got == [:original, nil, :other, :other, 7]\nputs \"ok\"\n")
        .assert_passes();
}

/// A Concern nested in the model that includes it runs its block at the `include`, after what the model wrote above.
#[test]
fn a_nested_concerns_block_runs_after_the_models_statements_above_the_include() {
    let nested = "  module Counted\n    extend ActiveSupport::Concern\n\n    included do\n      @count = 10\n    end\n  end\n\n";
    for (body, want) in [("  @count = 1\n  include Counted\n", 10), ("  include Counted\n  @count = 1\n", 1)] {
        emit_and_run::real_blog()
            .write("app/models/tally.rb", &format!("class Tally < ApplicationRecord\n  self.table_name = \"articles\"\n\n{nested}{body}\n  def self.count_now\n    @count\n  end\nend\n"))
            .run_ruby(&format!("raise Tally.count_now.inspect unless Tally.count_now == {want}\nputs \"ok\"\n"))
            .assert_passes();
    }
}

/// `delegate(*Registry.defaults.keys, …)` reads the names at the `include`, however long either file is above it.
#[test]
fn a_blocks_delegate_reads_its_names_at_the_include() {
    let filler = "  # Moves what is below it down the file.\n".repeat(20);
    for (in_concern, in_class) in [("", ""), (filler.as_str(), ""), ("", filler.as_str())] {
        emit_and_run::empty_app()
            .write("app/models/registry.rb", "class Registry\n  def self.log\n    @log ||= []\n  end\n\n  def self.defaults(extra = log.push(:read))\n    { name: 1 }\n  end\nend\n")
            .write("app/models/source.rb", "class Source\n  def name\n    \"n\"\n  end\nend\n")
            .write("app/models/concerns/carried.rb", &concern("Carried", &format!("{in_concern}  included do\n    delegate(*Registry.defaults.keys, to: :source)\n  end\n")))
            .write("app/models/holder.rb", &format!("class Holder\n{in_class}  @above = Registry.log.size\n  include Carried\n  @below = Registry.log.size\n\n  def self.seen\n    [@above, @below]\n  end\n\n  def source\n    Source.new\n  end\nend\n"))
            .run_ruby("got = [Holder.seen, Holder.new.name]\nraise got.inspect unless got == [[0, 1], \"n\"]\nputs \"ok\"\n")
            .assert_passes();
    }
}
