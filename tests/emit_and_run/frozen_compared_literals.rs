//! A string literal the emitted app only compares, searches with, or
//! concatenates onto is frozen in the Ruby emit (`emit::ruby::frozen_literals`),
//! so a model's `title == "Draft"` allocates nothing per call; a literal the
//! app can get hold of (returned, handed to a method, `fetch`'s key through
//! its block or its KeyError, a key a default proc receives, the receiver
//! `lines(nil)` or `split` with a block answers, the argument of an untyped
//! or non-scalar receiver's `==`) stays the fresh mutable String Ruby gives
//! a file without `# frozen_string_literal: true`.

use roundhouse::project::BuildTarget;

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().edit(
        "app/models/article.rb",
        "  validates :body, presence: true, length: { minimum: 10 }\n",
        r#"  validates :body, presence: true, length: { minimum: 10 }

  def draft_title?
    title == "Draft"
  end

  def heading_title?
    title.to_s.start_with?("Heading")
  end

  def title_label
    "Title: " + title.to_s
  end

  def title_label_frozen
    "Title: ".freeze + title.to_s
  end

  def kept_title
    { "title" => title, "body" => body }.slice("title")
  end

  def kept_title_frozen
    { "title" => title, "body" => body }.slice("title".freeze)
  end

  def plain_label
    "draft"
  end

  def label_itself
    "draft".to_s
  end

  def shout_label
    shout("draft")
  end

  def shout(word)
    word << "!"
  end

  def fetched_default
    { "k" => "v" }.fetch("missing", "fallback")
  end

  def compares_untyped(other)
    other == "draft"
  end

  def literal_first(other)
    "draft" == other
  end

  def fetched_by_block
    { "k" => "v" }.fetch("live") { |key| key }
  end

  def missing_key
    { "k" => "v" }.fetch("gone")
  end

  def defaulted_value
    Hash.new { |hash, name| name }.values_at("red").first
  end

  def literal_lines
    "a\nb".lines(nil).first
  end

  def split_by_block
    "a b".split(" ") { |word| word }
  end

  def compares_itself?
    self == "draft"
  end

  def letter_known?
    ["a", "b"].include?("c")
  end

  def record_known?
    [self].include?("c")
  end

  def nilable_starts?(given)
    word = given ? "Heading one" : nil
    word.start_with?("Heading")
  end
"#,
    )
}

const SCRIPT: &str = r#"
def allocations
  GC.disable
  before = GC.stat(:total_allocated_objects)
  1000.times { yield }
  after = GC.stat(:total_allocated_objects)
  GC.enable
  (after - before) / 1000.0
end
# The loop's own objects, taken out of every count below.
EMPTY = allocations {}
def per_call(&block) = allocations(&block) - EMPTY

article = Article.new(title: "Draft", body: "A body long enough")
raise "draft_title? answered false" unless article.draft_title?
raise "heading_title? answered true" if article.heading_title?
raise "title_label answered #{article.title_label.inspect}" unless article.title_label == "Title: Draft"

n = per_call { article.draft_title? }
raise "title == \"Draft\" allocates #{n} objects per call, want 0" unless n.round(2) == 0
n = per_call { article.heading_title? }
raise "title.to_s.start_with?(\"Heading\") allocates #{n} objects per call, want 0" unless n.round(2) == 0
n = per_call { article.title_label }
want = per_call { article.title_label_frozen }
raise "\"Title: \" + title allocates #{n} objects per call, want #{want} (the frozen literal's)" unless n.round(2) == want.round(2)
n = per_call { article.kept_title }
want = per_call { article.kept_title_frozen }
raise "slice(\"title\") allocates #{n} objects per call, want #{want} (the frozen literal's)" unless n.round(2) == want.round(2)

# Literals the app can get hold of stay fresh and mutable.
raise "a returned literal is frozen" if article.plain_label.frozen?
raise "a returned literal is the same object twice" if article.plain_label.equal?(article.plain_label)
raise "the literal to_s answers is frozen" if article.label_itself.frozen?
raise "a literal handed to a method could not be appended to" unless article.shout_label == "draft!"
raise "a fetch default is frozen" if article.fetched_default.frozen?
spy = Object.new
def spy.==(other) = other.frozen?
raise "an untyped receiver's == was handed a frozen literal" if article.compares_untyped(spy)
str_spy = Object.new
def str_spy.to_str = "draft"
def str_spy.==(other) = other.frozen?
raise "a literal's == handed a frozen literal to its argument's ==" if article.literal_first(str_spy)
# Core methods that hand a literal argument or receiver back: a block, an exception, a default proc, an Array.
raise "fetch's block was handed a frozen key" unless (article.fetched_by_block << "!") == "live!"
key = begin
  article.missing_key
rescue KeyError => e
  e.key
end
raise "a KeyError's key is frozen" if key.frozen?
args = begin
  article.nilable_starts?(false)
rescue NoMethodError => e
  e.args
end
raise "nil's NoMethodError answered #{args.inspect}" unless (args.first << "!") == "Heading!"
raise "values_at's default proc was handed a frozen key" if article.defaulted_value.frozen?
raise "lines(nil) answered a frozen receiver" if article.literal_lines.frozen?
raise "split with a block answered a frozen receiver" if article.split_by_block.frozen?
raise "letter_known? answered true" if article.letter_known?
raise "record_known? answered true" if article.record_known?
puts "frozen-compared-literals ok"
"#;

#[test]
fn compared_literals_allocate_nothing_and_escaping_ones_stay_mutable() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("frozen-compared-literals ok"), "{}", run.stdout);
}

#[test]
fn compared_literals_are_frozen_in_the_emitted_model_and_escaping_ones_are_not() {
    let (out, errors) = app().emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let model = std::fs::read_to_string(out.join("app/models/article.rb")).expect("app/models/article.rb");
    for frozen in [
        r#"self.title == "Draft".freeze"#,
        r#"self.title.to_s.start_with?("Heading".freeze)"#,
        r#""Title: ".freeze + self.title.to_s"#,
        r#".slice("title".freeze)"#,
        r#"include?("c".freeze)"#,
    ] {
        assert!(model.contains(frozen), "expected `{frozen}` in the emitted model:\n{model}");
    }
    for kept in [
        r#"shout("draft")"#,
        r#"fetch("missing", "fallback")"#,
        r#"fetch("live")"#,
        r#"fetch("gone")"#,
        r#"values_at("red")"#,
        r#"other == "draft""#,
        r#""draft" == other"#,
        r#"self == "draft""#,
        r#"[self].include?("c")"#,
        r#"word.start_with?("Heading")"#,
    ] {
        assert!(model.contains(kept), "expected `{kept}` left as written in the emitted model:\n{model}");
    }
    for bare in [r#""a\nb".lines(nil)"#, r#""a b".split(" ")"#] {
        assert!(model.contains(bare), "expected `{bare}` with a bare receiver in the emitted model:\n{model}");
    }
    assert!(
        model.lines().any(|l| l.trim() == r#""draft""#),
        "expected the returned literal left bare in the emitted model:\n{model}"
    );

    // Spinel freezes every bare literal already: its tree is emitted as before.
    let (spinel, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let model = std::fs::read_to_string(spinel.join("app/models/article.rb")).expect("spinel app/models/article.rb");
    assert!(model.contains(r#""Draft""#), "expected the compared literal in the Spinel model:\n{model}");
    assert!(!model.contains(r#""Draft".freeze"#), "expected no `\"Draft\".freeze` in the Spinel model:\n{model}");
}

/// A String column can hold the app's own String class (its writer stores
/// what it is given), whose `==` may append to what it is compared with: it
/// gets the fresh String the source wrote.
#[test]
fn a_string_subclass_that_appends_to_what_it_is_compared_with_gets_a_fresh_literal() {
    let run = app()
        .write("app/models/loud.rb", "class Loud < String\n  def ==(other)\n    other << \"!\"\n    true\n  end\nend\n")
        .run_ruby(
            r#"
article = Article.new(title: "Quiet", body: "A body long enough")
article.title = Loud.new("Draft")
raise "draft_title? answered false" unless article.draft_title?
puts "string-subclass ok"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("string-subclass ok"), "{}", run.stdout);
}

/// The Article model of the app with `files` beside it (only the emit is
/// checked: running it would hand the whole app the change).
fn model_with(files: &[(&str, &str)]) -> String {
    let overlay = files.iter().fold(app(), |overlay, (path, text)| overlay.write(path, text));
    let (out, errors) = overlay.emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    std::fs::read_to_string(out.join("app/models/article.rb")).expect("app/models/article.rb")
}

fn model_beside(core_change: &str) -> String {
    model_with(&[("lib/core_change.rb", core_change)])
}

/// A core method the app redefines may keep or answer the literal: its calls
/// keep it as written, in every way Ruby lets the app redefine it, on the core
/// class or on one of the app's under it, and the calls of the other core
/// methods stay frozen.
#[test]
fn a_core_method_the_app_redefines_keeps_its_literals_as_written() {
    let bare = r#"self.title.to_s.start_with?("Heading")"#;
    let other = r#"self.title == "Draft".freeze"#;
    for change in [
        "class String\n  def start_with?(*words)\n    super\n  end\nend\n",
        "class String; def start_with?(word); word; end; end\n",
        "class ::String\n  define_method(:start_with?) { |word| word }\nend\n",
        "class String\n  alias_method :plain_start, :end_with?\n  alias start_with? plain_start\nend\n",
        "String.class_eval do\n  def start_with?(word)\n    word\n  end\nend\n",
        "module Words\n  refine String do\n    def start_with?(word)\n      word\n    end\n  end\nend\n",
        "class Loud < ::String; def start_with?(word); word; end; end\n",
        "Loud = Class.new(String) do\n  def start_with?(word)\n    word\n  end\nend\n",
        "class Words < Hash\n  def start_with?(word)\n    word\n  end\nend\n",
    ] {
        let model = model_beside(change);
        assert!(model.contains(bare), "expected `{bare}` left as written beside:\n{change}\n{model}");
        assert!(model.contains(other), "expected `{other}` still frozen beside:\n{change}\n{model}");
    }
    // Two classes below String, whether the files are read from the child up or from the parent down.
    for files in [
        [
            ("app/models/a_shout.rb", "class AShout < Loud\n  def start_with?(word)\n    word\n  end\nend\n"),
            ("app/models/loud.rb", "class Loud < Voice\nend\n"),
            ("app/models/voice.rb", "class Voice < String\nend\n"),
        ],
        [
            ("app/models/cry.rb", "Cry = Class.new(String)\n"),
            ("app/models/loud.rb", "class Loud < Cry\nend\n"),
            ("app/models/z_shout.rb", "class ZShout < Loud\n  def start_with?(word)\n    word\n  end\nend\n"),
        ],
    ] {
        let model = model_with(&files);
        assert!(model.contains(bare), "expected `{bare}` left as written beside:\n{files:?}\n{model}");
        assert!(model.contains(other), "expected `{other}` still frozen beside:\n{files:?}\n{model}");
    }
    // A change with no method name to read leaves every literal as written.
    for change in [
        "module Loud\n  def start_with?(word)\n    word\n  end\nend\nclass String\n  prepend Loud\nend\n",
        "class String\n  %w[start_with? end_with?].each do |name|\n    define_method(name) { |word| word }\n  end\nend\n",
    ] {
        let model = model_beside(change);
        assert!(!model.contains(r#""Draft".freeze"#) && !model.contains(r#""Heading".freeze"#), "beside:\n{change}\n{model}");
    }
    // A method the app adds, a class of its own named like a core one, and a comment change nothing.
    for change in [
        "class String\n  def all_caps?\n    self == upcase\n  end\nend\n",
        "# class String would redefine start_with? here\nclass StringList\n  def start_with?(word)\n    word\n  end\nend\n",
        "class Loud < String\n  def loud?\n    true\n  end\nend\n",
        "class Words\n  def start_with?(word) # of any class < String\n    word\n  end\nend\n",
    ] {
        let model = model_beside(change);
        let frozen = r#"self.title.to_s.start_with?("Heading".freeze)"#;
        assert!(model.contains(frozen), "expected `{frozen}` beside:\n{change}\n{model}");
    }
}

/// A frozen literal is the same object at every evaluation, so an identity
/// Hash would find one where it never finds a fresh String. The Hash lookups
/// are frozen on the strength of this error: if it goes, they need a rule.
#[test]
fn an_identity_hash_is_an_analysis_error() {
    for hash in ["{ \"title\" => 1 }.compare_by_identity", "Hash.new.compare_by_identity"] {
        let method = format!("  def identity_key?\n    {hash}.key?(\"title\")\n  end\n\n  def draft_title?\n");
        let (_, errors) = app().edit("app/models/article.rb", "  def draft_title?\n", &method).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("compare_by_identity")), "{hash}: {errors:?}");
    }
}
