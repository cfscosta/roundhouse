//! A class nested in one emitted file is written after the superclass it
//! names, when that superclass is a sibling nested class.
//!
//! A gem (or app) namespace whose classes live one per file
//! (`widget/oauth/alpha_verifier.rb`, `widget/oauth/zeta_base.rb`) is
//! emitted as ONE file, its owner's, with each nested class spliced in.
//! Ruby defines them in the order its requires load the files:
//! `alpha_verifier.rb` requires `zeta_base.rb` before its
//! `class AlphaVerifier < ZetaBase` runs. The splice put them in name
//! order instead, so the emitted file raised `uninitialized constant
//! Widget::OAuth::ZetaBase` as it loaded: the subclass's dependency on
//! `Widget::OAuth::ZetaBase` was resolved to `Widget::OAuth`, the
//! namespace both share, and the base was never written ahead of it.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::emit::ruby;
use roundhouse::ingest::ingest_app_from_tree;

const WIDGET: &str = "require \"widget/oauth\"\n\nclass Widget\n  def self.ping = 1\nend\n";
const OAUTH: &str = "class Widget\n  module OAuth\n    autoload :AlphaVerifier, \"widget/oauth/alpha_verifier\"\n    autoload :ZetaBase, \"widget/oauth/zeta_base\"\n  end\nend\n";
/// Sorts before its superclass's file, and holds a nested class of its
/// own, which is spliced as a reopen of `AlphaVerifier`.
const ALPHA: &str = "require_relative \"zeta_base\"\n\nclass Widget\n  module OAuth\n    class AlphaVerifier < ZetaBase\n      class FetchError < StandardError; end\n\n      def verify(token)\n        token.to_s\n      end\n    end\n  end\nend\n";
const ZETA: &str = "class Widget\n  module OAuth\n    class ZetaBase\n      def verify(token)\n        nil\n      end\n\n      def kind = :zeta\n    end\n  end\nend\n";
const LOCK: &str = "PATH\n  remote: vendor/gems/widget-1.0.0\n  specs:\n    widget (1.0.0)\n\nGEM\n  remote: https://rubygems.org/\n  specs:\n\nDEPENDENCIES\n  widget!\n";

fn gem_app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("roundhouse.yml", "")
        .write("Gemfile.lock", LOCK)
        .write("Gemfile", "source \"https://rubygems.org\"\n\ngem \"widget\"\n")
        .write("config/application.rb", "Bundler.require(*Rails.groups)\n")
        .write("vendor/gems/widget-1.0.0/lib/widget.rb", WIDGET)
        .write("vendor/gems/widget-1.0.0/lib/widget/oauth.rb", OAUTH)
        .write("vendor/gems/widget-1.0.0/lib/widget/oauth/alpha_verifier.rb", ALPHA)
        .write("vendor/gems/widget-1.0.0/lib/widget/oauth/zeta_base.rb", ZETA)
}

/// Ruby 4.0.7 on the gem as written prints `Widget::OAuth::ZetaBase`,
/// `:zeta` and `StandardError`.
#[test]
fn a_source_gem_subclass_loads_after_its_superclass_file() {
    let run = gem_app().run_ruby(
        "p Widget::OAuth::AlphaVerifier.superclass\np Widget::OAuth::AlphaVerifier.new.kind\np Widget::OAuth::AlphaVerifier::FetchError.superclass\n",
    );
    run.assert_passes();
    assert_eq!(
        run.stdout.lines().rev().take(3).collect::<Vec<_>>(),
        ["StandardError", ":zeta", "Widget::OAuth::ZetaBase"],
        "{}",
        run.stderr
    );
}

fn emitted_app_file(files: &[(&str, &str)], stem: &str) -> String {
    let mut tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    tree.insert(PathBuf::from("db/schema.rb"), b"ActiveRecord::Schema.define do\nend\n".to_vec());
    for (path, src) in files {
        tree.insert(PathBuf::from(path), src.as_bytes().to_vec());
    }
    let mut app = ingest_app_from_tree(tree).expect("ingest");
    roundhouse::session::analyze_and_lower(&mut app);
    ruby::emit_library(&app)
        .into_iter()
        .find(|f| f.path.display().to_string().ends_with(stem))
        .map(|f| f.content)
        .unwrap_or_else(|| panic!("no {stem} emitted"))
}

/// The base comes before every block that names it: the subclass's own,
/// and the reopen of the subclass that holds its nested class.
fn assert_base_first(widget: &str) {
    let base = widget.find("class ZetaBase").expect("the base is emitted");
    let sub = widget.find("class AlphaVerifier <").expect("the subclass is emitted");
    assert!(widget.contains("class FetchError"), "the inner class is emitted:\n{widget}");
    assert!(base < sub, "the superclass must come first:\n{widget}");
}

/// The same layout as the app's own autoloaded classes: the splice is the
/// same, and so was the order. The shared namespace has a file with a
/// body of its own, so it is one of the spliced classes too; that is the
/// name the subclass's dependency resolved to.
#[test]
fn an_app_subclass_is_written_after_its_superclass() {
    let widget = emitted_app_file(
        &[
            ("app/models/widget.rb", "class Widget\n  def self.ping = 1\nend\n"),
            ("app/models/widget/oauth.rb", OAUTH),
            ("app/models/widget/oauth/alpha_verifier.rb", ALPHA),
            ("app/models/widget/oauth/zeta_base.rb", ZETA),
        ],
        "app/models/widget.rb",
    );
    assert_base_first(&widget);
}

/// A superclass spelled from the shared namespace (`< OAuth::ZetaBase`)
/// is the same constant, and waits the same way.
#[test]
fn a_qualified_sibling_superclass_is_written_first() {
    let alpha = ALPHA.replace("< ZetaBase", "< OAuth::ZetaBase");
    let widget = emitted_app_file(
        &[
            ("app/models/widget.rb", "class Widget\n  def self.ping = 1\nend\n"),
            ("app/models/widget/oauth.rb", OAUTH),
            ("app/models/widget/oauth/alpha_verifier.rb", &alpha),
            ("app/models/widget/oauth/zeta_base.rb", ZETA),
        ],
        "app/models/widget.rb",
    );
    assert_base_first(&widget);
}

/// `lib/` under `config.autoload_lib` is spliced the same way.
#[test]
fn an_autoloaded_lib_subclass_is_written_after_its_superclass() {
    let widget = emitted_app_file(
        &[
            ("lib/widget.rb", WIDGET),
            ("lib/widget/oauth.rb", OAUTH),
            ("lib/widget/oauth/alpha_verifier.rb", ALPHA),
            ("lib/widget/oauth/zeta_base.rb", ZETA),
            (
                "config/application.rb",
                "module Shop\n  class Application < Rails::Application\n    config.autoload_lib(ignore: %w[assets tasks])\n  end\nend\n",
            ),
        ],
        "app/models/widget.rb",
    );
    assert_base_first(&widget);
}

const NS_WIDGET: &str = "require \"widget/oauth\"\n\nclass Widget\n  ROOT = OAuth::Provider.value\nend\n";
const NS_OAUTH: &str = "require \"widget/oauth/provider\"\n\nclass Widget\n  module OAuth\n    VALUE = Provider.value + 1\n  end\nend\n";
const NS_PROVIDER: &str = "class Widget\n  module OAuth\n    module Provider\n      def self.value = 1\n    end\n  end\nend\n";

/// A spliced namespace whose constant reads a module nested in it: Ruby
/// defines the nested module first (`oauth.rb` requires its file), and
/// the nested module's block reopens the namespace, so it needs nothing
/// written ahead. Waiting for the enclosing namespace made the two wait
/// on each other and wrote `VALUE` first. Ruby 4.0.7 on the gem as
/// written prints `1` and `2`.
#[test]
fn a_namespace_constant_reading_its_nested_module_loads_after_it() {
    let run = emit_and_run::empty_app()
        .write("roundhouse.yml", "")
        .write("Gemfile.lock", LOCK)
        .write("Gemfile", "source \"https://rubygems.org\"\n\ngem \"widget\"\n")
        .write("config/application.rb", "Bundler.require(*Rails.groups)\n")
        .write("vendor/gems/widget-1.0.0/lib/widget.rb", NS_WIDGET)
        .write("vendor/gems/widget-1.0.0/lib/widget/oauth.rb", NS_OAUTH)
        .write("vendor/gems/widget-1.0.0/lib/widget/oauth/provider.rb", NS_PROVIDER)
        .run_ruby("p Widget::ROOT\np Widget::OAuth::VALUE\n");
    run.assert_passes();
    assert_eq!(run.stdout.lines().rev().take(2).collect::<Vec<_>>(), ["2", "1"], "{}", run.stderr);
}

const TOKEN_WIDGET: &str = "require \"widget/oauth\"\n\nclass Widget\n  ROOT = OAuth::Provider::VALUE\nend\n";
const TOKEN_OAUTH: &str = "class Widget\n  module OAuth\n    TOKEN = 7\n  end\nend\n\nrequire \"widget/oauth/provider\"\n";
const TOKEN_PROVIDER: &str = "class Widget\n  module OAuth\n    module Provider\n      VALUE = TOKEN + 1\n    end\n  end\nend\n";

/// A nested module whose constant reads a constant of its enclosing
/// namespace (`TOKEN`, found in `Widget::OAuth`) waits for that
/// namespace's block, even when another constant asks for the nested
/// module first. Ruby 4.0.7 on the gem as written prints `8` and `8`.
#[test]
fn a_nested_constant_reading_its_namespace_constant_loads_after_it() {
    let run = emit_and_run::empty_app()
        .write("roundhouse.yml", "")
        .write("Gemfile.lock", LOCK)
        .write("Gemfile", "source \"https://rubygems.org\"\n\ngem \"widget\"\n")
        .write("config/application.rb", "Bundler.require(*Rails.groups)\n")
        .write("vendor/gems/widget-1.0.0/lib/widget.rb", TOKEN_WIDGET)
        .write("vendor/gems/widget-1.0.0/lib/widget/oauth.rb", TOKEN_OAUTH)
        .write("vendor/gems/widget-1.0.0/lib/widget/oauth/provider.rb", TOKEN_PROVIDER)
        .run_ruby("p Widget::ROOT\np Widget::OAuth::Provider::VALUE\n");
    run.assert_passes();
    assert_eq!(run.stdout.lines().rev().take(2).collect::<Vec<_>>(), ["8", "8"], "{}", run.stderr);
}
