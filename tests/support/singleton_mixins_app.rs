//! `singleton_class.include M` and `singleton_class.prepend M` in a class body: the answers are CRuby 4.0.9's.

use super::emit_and_run;

const GREETS: &str = r#"module Greets
  def hello
    "hi"
  end
end
"#;

const SHOUTS: &str = r#"module Shouts
  def hello
    "HI>" + super
  end
end
"#;

const INCLUDED: &[(&str, &str, &str)] = &[
    ("Bare", "class Bare\n  singleton_class.include Greets\nend\n", "hi"),
    ("OnSelf", "class OnSelf\n  self.singleton_class.include(Greets)\nend\n", "hi"),
    ("Sent", "class Sent\n  singleton_class.send(:include, Greets)\nend\n", "hi"),
    ("Opened", "class Opened\n  class << self\n    include Greets\n  end\nend\n", "hi"),
    ("OwnFirst", "class OwnFirst\n  singleton_class.include Greets\n\n  def self.hello\n    \"own\"\n  end\nend\n", "own"),
    ("LastFirst", "class LastFirst\n  extend Greets\n  singleton_class.include Shouts\nend\n", "HI>hi"),
    ("Several", "class Several\n  singleton_class.include Shouts, Greets\nend\n", "HI>hi"),
    ("InModule", "module InModule\n  singleton_class.include Greets\nend\n", "hi"),
    ("BelowBase", "class BelowBase < OwnFirst\n  singleton_class.include Shouts\nend\n", "HI>own"),
];

fn with(app: emit_and_run::Overlay, classes: &[(&str, &str, &str)]) -> emit_and_run::Overlay {
    classes.iter().fold(app, |app, (name, source, _)| app.write(&format!("app/models/{}.rb", roundhouse::naming::snake_case(name)), source))
}

fn asserting(classes: &[(&str, &str, &str)]) -> String {
    let asserts: String =
        classes.iter().map(|(name, _, answer)| format!("raise \"{name}: #{{{name}.hello}}\" unless {name}.hello == {answer:?}\n")).collect();
    format!("{asserts}puts \"singleton mixins passed\"\n")
}

pub fn app() -> emit_and_run::Overlay {
    with(emit_and_run::real_blog().write("app/models/greets.rb", GREETS).write("app/models/shouts.rb", SHOUTS), INCLUDED)
}

pub fn assertions() -> String {
    asserting(INCLUDED)
}

#[allow(dead_code)]
pub mod prepended {
    use super::*;

    const PREPENDED: &[(&str, &str, &str)] = &[
        ("Ahead", "class Ahead\n  singleton_class.prepend Greets\n\n  def self.hello\n    \"own\"\n  end\n\n  def self.run\n    hello\n  end\nend\n", "hi"),
        ("AheadSent", "class AheadSent\n  self.singleton_class.send(:prepend, Greets)\n\n  def self.hello\n    \"own\"\n  end\nend\n", "hi"),
        ("AheadOpened", "class AheadOpened\n  class << self\n    prepend Greets\n\n    def hello\n      \"own\"\n    end\n  end\nend\n", "hi"),
        ("AheadModule", "module AheadModule\n  singleton_class.prepend Greets\n\n  def self.hello\n    \"own\"\n  end\nend\n", "hi"),
        ("Wrapped", "class Wrapped\n  singleton_class.prepend Shouts\n\n  def self.hello\n    \"own\"\n  end\nend\n", "HI>own"),
        ("SubFirst", "class SubFirst < Ahead\n  def self.hello\n    \"sub>\" + super\n  end\nend\n", "sub>hi"),
        ("Alone", "class Alone\n  singleton_class.prepend Greets\nend\n", "hi"),
        (
            "Midway",
            "class Midway\n  def self.hello\n    \"own\"\n  end\n  BEFORE = hello\n  singleton_class.prepend Greets\n  AFTER = hello\nend\n",
            "hi",
        ),
    ];

    pub fn app() -> emit_and_run::Overlay {
        with(super::app(), PREPENDED)
    }

    pub fn assertions() -> String {
        format!("raise Midway::BEFORE + Midway::AFTER unless Midway::BEFORE == \"own\" && Midway::AFTER == \"hi\"\nraise unless Ahead.run == \"hi\"\n{}", asserting(PREPENDED))
    }
}
