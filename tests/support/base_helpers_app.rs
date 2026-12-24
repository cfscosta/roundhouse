//! The expected lines are Action View 8.1.4's own.

use super::emit_and_run;

const METHODS: &str = r##"  def self.fz_tag_span(a0)
    ActionController::Base.helpers.tag.span(a0, class: "c")
  end

  def self.fz_tag_attrs(a0)
    ActionController::Base.helpers.tag.span(a0, class: a0, data: { a_b: 1 }, hidden: true)
  end

  def self.fz_tag_void(a0)
    ActionController::Base.helpers.tag.br(class: "k")
  end

  def self.fz_tag_empty(a0)
    ActionController::Base.helpers.tag.span
  end

  def self.fz_tag_nested(a0)
    ActionController::Base.helpers.tag.div(ActionController::Base.helpers.tag.b(a0))
  end

  def self.fz_tag_block(a0)
    ActionController::Base.helpers.tag.div(class: "z") { ActionController::Base.helpers.tag.b(a0) }
  end

  def self.fz_tag_custom(a0)
    ActionController::Base.helpers.tag.my_el(a0)
  end

  def self.fz_format(a0)
    ActionController::Base.helpers.simple_format("a\n\n" + a0)
  end

  def self.fz_format_class(a0)
    ActionController::Base.helpers.simple_format(a0 + "\nq", class: "k")
  end

  def self.fz_format_wrapper(a0)
    ActionController::Base.helpers.simple_format(a0, {}, wrapper_tag: "div")
  end

  def self.fz_format_raw(a0)
    ActionController::Base.helpers.simple_format(a0, {}, sanitize: false)
  end

  def self.fz_format_nil(a0)
    ActionController::Base.helpers.simple_format(nil)
  end

  def self.fz_render(a0)
    ActionController::Base.helpers.render(html: a0)
  end

  def self.fz_render_safe(a0)
    ActionController::Base.helpers.render(html: ActionController::Base.helpers.tag.b(a0))
  end

  def self.fz_render_marked(a0)
    ActionController::Base.helpers.render(html: a0.html_safe)
  end

"##;

const SIG: &str = r##"class Article
  def self.fz_tag_span: (String a0) -> String
  def self.fz_tag_attrs: (String a0) -> String
  def self.fz_tag_void: (String a0) -> String
  def self.fz_tag_empty: (String a0) -> String
  def self.fz_tag_nested: (String a0) -> String
  def self.fz_tag_block: (String a0) -> String
  def self.fz_tag_custom: (String a0) -> String
  def self.fz_format: (String a0) -> String
  def self.fz_format_class: (String a0) -> String
  def self.fz_format_wrapper: (String a0) -> String
  def self.fz_format_raw: (String a0) -> String
  def self.fz_format_nil: (String a0) -> String
  def self.fz_render: (String a0) -> String
  def self.fz_render_safe: (String a0) -> String
  def self.fz_render_marked: (String a0) -> String
end
"##;

const CALLS: &str = r##"got << "fz_tag_span " + Article.fz_tag_span(text).inspect
got << "fz_tag_attrs " + Article.fz_tag_attrs(text).inspect
got << "fz_tag_void " + Article.fz_tag_void(text).inspect
got << "fz_tag_empty " + Article.fz_tag_empty(text).inspect
got << "fz_tag_nested " + Article.fz_tag_nested(text).inspect
got << "fz_tag_block " + Article.fz_tag_block(text).inspect
got << "fz_tag_custom " + Article.fz_tag_custom(text).inspect
got << "fz_format " + Article.fz_format(text).inspect
got << "fz_format_class " + Article.fz_format_class(text).inspect
got << "fz_format_wrapper " + Article.fz_format_wrapper(text).inspect
got << "fz_format_raw " + Article.fz_format_raw(text).inspect
got << "fz_format_nil " + Article.fz_format_nil(text).inspect
got << "fz_render " + Article.fz_render(text).inspect
got << "fz_render_safe " + Article.fz_render_safe(text).inspect
got << "fz_render_marked " + Article.fz_render_marked(text).inspect
"##;

const PLAIN: &str = r##"fz_tag_span "<span class=\"c\">a</span>"
fz_tag_attrs "<span class=\"a\" data-a-b=\"1\" hidden=\"hidden\">a</span>"
fz_tag_void "<br class=\"k\">"
fz_tag_empty "<span></span>"
fz_tag_nested "<div><b>a</b></div>"
fz_tag_block "<div class=\"z\"><b>a</b></div>"
fz_tag_custom "<my-el>a</my-el>"
fz_format "<p>a</p>\n\n<p>a</p>"
fz_format_class "<p class=\"k\">a\n<br />q</p>"
fz_format_wrapper "<div>a</div>"
fz_format_raw "<p>a</p>"
fz_format_nil "<p></p>"
fz_render "a"
fz_render_safe "<b>a</b>"
fz_render_marked "a"
"##;

const MARKUP: &str = r##"fz_tag_span "<span class=\"c\">&lt;b onclick=&quot;x&quot;&gt;&amp;&quot;x&quot;&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt;</span>"
fz_tag_attrs "<span class=\"&lt;b onclick=&quot;x&quot;&gt;&amp;&quot;x&quot;&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt;\" data-a-b=\"1\" hidden=\"hidden\">&lt;b onclick=&quot;x&quot;&gt;&amp;&quot;x&quot;&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt;</span>"
fz_tag_void "<br class=\"k\">"
fz_tag_empty "<span></span>"
fz_tag_nested "<div><b>&lt;b onclick=&quot;x&quot;&gt;&amp;&quot;x&quot;&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt;</b></div>"
fz_tag_block "<div class=\"z\"><b>&lt;b onclick=&quot;x&quot;&gt;&amp;&quot;x&quot;&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt;</b></div>"
fz_tag_custom "<my-el>&lt;b onclick=&quot;x&quot;&gt;&amp;&quot;x&quot;&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt;</my-el>"
fz_format "<p>a</p>\n\n<p><b>&amp;\"x\"</b>alert(1)</p>"
fz_format_class "<p class=\"k\"><b>&amp;\"x\"</b>alert(1)\n<br />q</p>"
fz_format_wrapper "<div><b>&amp;\"x\"</b>alert(1)</div>"
fz_format_raw "<p><b onclick=\"x\">&\"x\"</b><script>alert(1)</script></p>"
fz_format_nil "<p></p>"
fz_render "&lt;b onclick=&quot;x&quot;&gt;&amp;&quot;x&quot;&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt;"
fz_render_safe "<b>&lt;b onclick=&quot;x&quot;&gt;&amp;&quot;x&quot;&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt;</b>"
fz_render_marked "<b onclick=\"x\">&\"x\"</b><script>alert(1)</script>"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/models/article.rb", "  has_many :comments", &format!("{METHODS}  has_many :comments"))
        .write("sig/base_helpers.rbs", SIG)
}

pub fn script() -> String {
    let mut out = String::new();
    for (text, want) in [("a", PLAIN), ("<b onclick=\"x\">&\"x\"</b><script>alert(1)</script>", MARKUP)] {
        out.push_str(&format!(
            "text = {text:?}\ngot = []\n{CALLS}{want:?}.lines.each_with_index {{ |line, i| raise \"want #{{line}}got  #{{got[i]}}\" unless got[i] == line.chomp }}\n"
        ));
    }
    out
}
