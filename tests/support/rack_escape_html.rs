//! Run the same caller against the Rack gem on Ruby and the shared port on Spinel.
use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write(
        "app/models/escaper.rb",
        "class Escaper\n  def self.call(text)\n    Rack::Utils.escape_html(text)\n  end\nend\n",
    )
}

pub const ASSERTIONS: &str = r#"raise "entities" unless Escaper.call(%q{<&>"' café}) == "&lt;&amp;&gt;&quot;&#39; café"
raise "already escaped" unless Escaper.call("&amp;") == "&amp;amp;"
raise "nil" unless Escaper.call(nil) == ""
raise "integer" unless Escaper.call(42) == "42"
"#;
