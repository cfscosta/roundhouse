//! #2457: whether a file's String literals are frozen was decided by
//! searching its comments for the directive's text, so prose quoting it froze
//! the file and a byte-order mark hid it. Prism, which parses the directive
//! as Ruby does, answers now.

use roundhouse::build_target::BuildTarget;

use super::emit_and_run;
use super::frozen_directive_app::{note, script, HEADERS};

/// The Spinel tree's model files, under a CRuby that freezes bare literals as
/// Spinel does.
#[test]
fn a_file_s_literals_are_frozen_as_ruby_freezes_them() {
    let mut app = emit_and_run::real_blog();
    for (n, (header, _)) in HEADERS.iter().enumerate() {
        let (path, text) = note(n, header);
        app = app.write(&path, &text);
    }
    let (tree, errors) = app.emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
    let requires: String = (0..HEADERS.len()).map(|n| format!("require \"./app/models/note{n}\"\n")).collect();
    let out = emit_and_run::ruby()
        .args(["--enable-frozen-string-literal", "-e", &format!("{requires}{}", script())])
        .current_dir(&*tree)
        .output()
        .expect("spawn ruby");
    assert!(String::from_utf8_lossy(&out.stdout).contains("frozen directives passed"), "{}", String::from_utf8_lossy(&out.stderr));
}

/// The expected column, from Ruby itself.
#[test]
fn ruby_answers_the_headers_so() {
    let dir = super::scratch::dir("frozen-directive");
    for (n, (header, frozen)) in HEADERS.iter().enumerate() {
        let (path, text) = note(n, header);
        let file = dir.join(path.replace('/', "_"));
        std::fs::write(&file, text).unwrap();
        let out = emit_and_run::ruby()
            .args(["-W0", "-e", &format!("load ARGV[0]; print Note{n}.buffer.frozen?")])
            .arg(&file)
            .output()
            .expect("spawn ruby");
        assert_eq!(String::from_utf8_lossy(&out.stdout), frozen.to_string(), "{header:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
}

/// Rust has no frozen String: a local is read where a `String` is due with
/// the directive or without it.
#[test]
fn a_frozen_file_s_rust_is_the_unfrozen_file_s() {
    let body = "class Label\n  def self.value\n    text = \"paid\"\n    [text]\n  end\n\n  def self.by_key\n    text = \"paid\"\n    { \"a\" => text }\n  end\nend\n";
    let model = |header: &str| {
        let text = format!("{header}{}", body.replace("class Label\n", "class Label < ApplicationRecord\n"));
        let (tree, errors) = emit_and_run::real_blog()
            .edit("db/schema.rb", "  add_foreign_key", "  create_table \"labels\" do |t|\n    t.string \"title\"\n  end\n\n  add_foreign_key")
            .write("app/models/label.rb", &text)
            .emit(BuildTarget::Rust);
        assert!(errors.is_empty(), "{errors:?}");
        std::fs::read_to_string(tree.join("src/models/label.rs")).unwrap()
    };
    let unfrozen = model("");
    assert!(unfrozen.contains("let text = String::from(\"paid\");\n        vec![text]"), "{unfrozen}");
    assert_eq!(model("# frozen_string_literal: true\n"), unfrozen);
    assert_eq!(model("\u{feff}# frozen_string_literal: true\n"), unfrozen);
}
