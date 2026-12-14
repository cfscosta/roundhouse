//! Two `X = Struct.new(…) do … end` constants whose block's defs were left
//! at expression position, each a `nested def` raise the class body ran as
//! it loaded: members splatted from a sibling constant (`Struct.new(*KEYS)`),
//! and a block that defines `initialize` over the generated one, which its
//! `super` reaches.

use super::emit_and_run;

const GADGET: &str = r#"class Gadget
  PARTS = %i[left right].freeze

  Pair = Struct.new(*PARTS) do
    attr_accessor :label

    def span
      right - left
    end
  end
end
"#;

const WIDGET: &str = r##"module Widget
  Settings = Struct.new(:size, :color, keyword_init: true) do
    def initialize(size: 1, color: "red")
      super
    end

    def describe
      "#{size} #{color}"
    end
  end

  Point = Struct.new(:x, :y) do
    def initialize(x, y = x * 2)
      super(x, y)
    end
  end
end
"##;

const SCRIPT: &str = r#"pair = Gadget::Pair.new(2, 7)
pair.label = "p"
given = Widget::Settings.new(color: "blue")
point = Widget::Point.new(3)
got = [pair.span, pair.label, Gadget::PARTS, given.describe, Widget::Settings.new.describe, point.x, point.y]
want = [5, "p", [:left, :right], "1 blue", "1 red", 3, 6]
raise got.inspect unless got == want
puts "struct block splat and initialize passed"
"#;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/gadget.rb", GADGET).write("app/models/widget.rb", WIDGET)
}

#[test]
fn a_struct_block_over_splatted_members_or_its_own_initialize_keeps_its_defs() {
    let errors = app().check_errors();
    assert!(errors.is_empty(), "{errors:#?}");
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("struct block splat and initialize passed"), "{}", run.stdout);
}

/// The class a struct block that is not read as one keeps: main's refusal,
/// not a class with other members or other storage than Ruby's.
fn refused(path: &str, source: &str) {
    let errors = emit_and_run::real_blog().write(path, source).check_errors();
    assert!(errors.iter().any(|e| e.contains("nested def")), "{source}\n{errors:#?}");
}

/// `Struct.new(*KEYS)` reads `KEYS` only as a frozen literal the body writes
/// once: written again (`KEYS += …`, Ruby's members are `[:left, :right]`)
/// or changed in place through another name (Ruby's are `[:right]`), the
/// literal is not what `Struct.new` reads.
#[test]
fn a_splat_of_a_constant_written_again_or_changed_through_another_name_is_refused() {
    refused(
        "app/models/gizmo.rb",
        "class Gizmo\n  KEYS = %i[left].freeze\n  KEYS += [:right]\n\n  Pair = Struct.new(*KEYS) do\n    def both = [left, right]\n  end\nend\n",
    );
    refused(
        "app/models/gizmo.rb",
        "class Gizmo\n  KEYS = [:left]\n  OTHER = KEYS\n  OTHER.replace([:right])\n\n  Pair = Struct.new(*KEYS) do\n    def both = members\n  end\nend\n",
    );
}

/// A Struct member is not an instance variable in Ruby: an `initialize` that
/// also writes `@a` leaves the member `a` as `super` set it. Here they would
/// share storage, so that block is refused.
#[test]
fn a_struct_block_whose_initialize_writes_a_member_s_ivar_is_refused() {
    refused(
        "app/models/gizmo.rb",
        "class Gizmo\n  Pair = Struct.new(:a) do\n    def initialize(a)\n      super(a)\n      @a = a + 1\n    end\n  end\nend\n",
    );
}

/// The base a struct with its own `initialize` gets is `PairStruct`: not
/// when the body already names a constant so.
#[test]
fn a_struct_block_s_base_does_not_take_a_sibling_constant_s_name() {
    refused(
        "app/models/gizmo.rb",
        "class Gizmo\n  PairStruct = Struct.new(:tag)\n\n  Pair = Struct.new(:value) do\n    def initialize(value)\n      super(value)\n    end\n  end\nend\n",
    );
}

/// The members' readers are the struct class's own in Ruby, ahead of a
/// module its block includes; only the generated `initialize` is below it.
#[test]
fn a_struct_block_s_member_reader_wins_over_an_included_module() {
    let app = || {
        emit_and_run::real_blog()
            .write("app/models/labeled.rb", "module Labeled\n  def a = \"module\"\nend\n")
            .write(
                "app/models/gizmo.rb",
                "class Gizmo\n  Pair = Struct.new(:a) do\n    include Labeled\n\n    def initialize(a)\n      super(a)\n    end\n  end\nend\n",
            )
    };
    let errors = app().check_errors();
    assert!(errors.is_empty(), "{errors:#?}");
    app().run_ruby("got = Gizmo::Pair.new(2).a\nraise got.inspect unless got == 2\n").assert_passes();
}

/// A splatted struct's block that reaches `@a` for a member `a`: in Ruby the
/// member is no instance variable, so `bump` leaves `a` at 2.
#[test]
fn a_splatted_struct_block_that_reaches_a_member_s_ivar_is_refused() {
    refused(
        "app/models/gizmo.rb",
        "class Gizmo\n  KEYS = %i[a].freeze\n\n  Pair = Struct.new(*KEYS) do\n    def bump\n      @a = 5\n    end\n  end\nend\n",
    );
}

/// Since Ruby 3.2 a struct without `keyword_init:` binds keywords by member
/// name, in `super` from its own `initialize` too (`[1, 2]` and `[1, 0]`
/// here): the base's positional constructor would take them as one Hash.
#[test]
fn a_struct_block_s_initialize_passing_keywords_to_super_is_refused() {
    refused(
        "app/models/gizmo.rb",
        "class Gizmo\n  Pair = Struct.new(:left, :right) do\n    def initialize(left, right)\n      super(right: right, left: left)\n    end\n  end\nend\n",
    );
    refused(
        "app/models/gizmo.rb",
        "class Gizmo\n  Pair = Struct.new(:left, :right) do\n    def initialize(left:, right: 0)\n      super\n    end\n  end\nend\n",
    );
}
