//! Source forms whose emitted Ruby meant something else: a lambda passed as a block, a wrapped `initialize` in a
//! Struct's block, a belongs_to named beside its association's key, a public helper's params, and a gem's dependency among many gems.

use super::emit_and_run;

/// `&->(…)` keeps a yielded Array whole, where a literal block takes it apart (#2557). A Struct block's
/// `private def initialize` reaches the generated one by `super`, as a bare `def` does (#2561).
#[test]
fn a_lambda_block_and_a_wrapped_struct_initialize_run_as_written() {
    let run = emit_and_run::real_blog()
        .write(
            "app/models/rows.rb",
            r#"class Rows
  Pair = Struct.new(:a) do
    private def initialize(a)
      super(a * 10)
    end
  end

  def self.rows = [["a", "b"]]
  def self.stabby = rows.map(&->(row, unused = nil) { row })
  def self.kernel = rows.map(&lambda { |row, unused = nil| row })
  def self.grouped = rows.map(&(->(row, unused = nil) { row }))
  def self.literal = rows.map { |row, unused = nil| row }
  def self.summed = [1, 2].inject(0, &->(sum, n) { sum + n })
  def self.command
    [1, 2].inject 0, &->(sum, n) do sum + n end
  end
  def self.returning
    seen = rows.map(&->(row, unused = nil) { return row.size })
    seen + [:after]
  end
  def self.pair = Pair.new(2).a
end
"#,
        )
        .run_ruby(
            r##"got = [Rows.stabby, Rows.kernel, Rows.grouped, Rows.literal, Rows.summed, Rows.command, Rows.returning, Rows.pair]
want = [[["a", "b"]], [["a", "b"]], [["a", "b"]], ["a"], 3, 3, [2, :after], 20]
raise "got #{got.inspect}" unless got == want
puts "forms passed"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("forms passed"), "{}", run.stdout);
}

/// Rails sets the owner's key after the attributes a caller gives, whichever way they name the owner (#2706).
#[test]
fn a_belongs_to_named_in_a_create_does_not_replace_the_owner() {
    let run = emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "  validates :title, presence: true\n",
            r#"  validates :title, presence: true
  has_many :notes, class_name: "Comment", foreign_key: :article_id

  def self.looked_up = @looked_up || 0

  def self.look_up(article)
    @looked_up = looked_up + 1
    article
  end

  def add_note(other) = notes.create!(commenter: "x", body: "y", article: other)
  def build_note(other) = notes.build(commenter: "x", body: "y", article: other)
  def add_looked_up_note(other) = notes.create!(commenter: "x", body: "y", article: Article.look_up(other))
"#,
        )
        .run_ruby(
            r##"mine = Article.create!(title: "t", body: "A body long enough.")
other = Article.create!(title: "o", body: "A body long enough.")
got = [mine.add_note(other), mine.build_note(other), mine.add_looked_up_note(other)].map { |c| [c.article_id == mine.id, c.commenter] }
raise "got #{got.inspect}" unless got == [[true, "x"]] * 3
raise "looked up #{Article.looked_up} times" unless Article.looked_up == 1
puts "owner passed"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("owner passed"), "{}", run.stdout);
}

/// A public method no route reaches is a helper: its params answer `to_json` with the keys it permits (#2703).
#[test]
fn a_public_params_helper_answers_to_json() {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  post \"probes/encoded\", to: \"probes#encoded\"\n")
        .write(
            "app/controllers/probes_controller.rb",
            "class ProbesController < ApplicationController\n  skip_forgery_protection\n\n  def encoded\n    render plain: new_attrs.to_json\n  end\n\n  def new_attrs\n    params.require(:article).permit(:title, :body)\n  end\nend\n",
        )
        .write(
            "test/controllers/probes_controller_test.rb",
            "require \"test_helper\"\n\nclass ProbesControllerTest < ActionDispatch::IntegrationTest\n  test \"encoded\" do\n    post \"/probes/encoded\", params: { article: { title: \"b\", admin: \"1\" } }\n    assert_equal %({\"title\":\"b\"}), response.body\n  end\nend\n",
        )
        .run_test("test/controllers/probes_controller_test.rb")
        .assert_passes();
}

/// An app that names 33 gems, one of which requires a gem the app does not name.
fn many_gems_app() -> emit_and_run::Overlay {
    let gems = "vendor/bundle/ruby/3.4.0/gems";
    let mut app = emit_and_run::real_blog().write(".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n");
    let mut specs = String::from("  specs:\n    exclaim (0.1)\n    greetings (1.0)\n      exclaim\n");
    let mut direct = String::from("DEPENDENCIES\n  greetings\n");
    let mut sum = String::from("0");
    for i in 1..=32 {
        app = app.write(&format!("{gems}/filler{i:02}-1.0/lib/filler{i:02}.rb"), &format!("module Filler{i:02}\n  def self.n\n    1\n  end\nend\n"));
        specs.push_str(&format!("    filler{i:02} (1.0)\n"));
        direct.push_str(&format!("  filler{i:02}\n"));
        sum.push_str(&format!(" + Filler{i:02}.n"));
    }
    app.write(
        &format!("{gems}/greetings-1.0/lib/greetings.rb"),
        "require \"exclaim\"\n\nmodule Greetings\n  def self.shout(text)\n    Exclaim.mark(text.upcase)\n  end\nend\n",
    )
    .write(&format!("{gems}/exclaim-0.1/lib/exclaim.rb"), "module Exclaim\n  def self.mark(text)\n    text + \"!\"\n  end\nend\n")
    .edit("Gemfile.lock", "  specs:\n", &specs)
    .edit("Gemfile.lock", "DEPENDENCIES\n", &direct)
    .edit(
        "app/models/article.rb",
        "  validates :title, presence: true\n",
        &format!("  validates :title, presence: true\n\n  def self.shouted\n    [Greetings.shout(\"hi\"), {sum}]\n  end\n"),
    )
}

/// A gem brought in from source by an app that names 33 of them still brings the one it requires (#2085). Asked of
/// the Spinel tree: a Ruby one runs the installed gems.
#[test]
fn a_gem_s_dependency_is_compiled_however_many_gems_the_app_names() {
    fn defines(dir: &std::path::Path, text: &str) -> bool {
        std::fs::read_dir(dir).expect("emitted dir").any(|entry| {
            let path = entry.expect("entry").path();
            if path.is_dir() { defines(&path, text) } else { std::fs::read_to_string(&path).is_ok_and(|source| source.contains(text)) }
        })
    }
    let (emitted, errors) = many_gems_app().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(defines(&emitted, "module Greetings") && defines(&emitted, "module Exclaim"));
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_gem_s_dependency_runs_on_spinel_beside_32_others() {
    many_gems_app().run_spinel("raise Article.shouted.inspect unless Article.shouted == [\"HI!\", 32]\n").assert_passes();
}
