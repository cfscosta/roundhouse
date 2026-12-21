//! A class's own `presence(str)` helper is the method that answers a bare
//! `presence(path)` call, not ActiveSupport's `Object#presence` on `self`.
//! Read as ActiveSupport's, the value typed as the class (or nil), and a
//! String method on it (`p && p.include?("://")`) was refused as Module's
//! `include?`. A Ruby gem's form handlers did this six times.

use super::emit_and_run;

const LINKS: &str = r#"class Links
  def safe_back(path)
    p = presence(path)
    return "/" unless p && p.start_with?("/")
    return "/" if p.include?("://") || p.start_with?("//")

    p
  end

  private

  def presence(str)
    s = str.to_s.strip
    s.empty? ? nil : s
  end
end
"#;

#[test]
fn a_class_s_own_presence_answers_its_bare_call() {
    emit_and_run::real_blog()
        .write("app/models/links.rb", LINKS)
        .run_ruby(
            "l = Links.new\ngot = [l.safe_back(\" /a \"), l.safe_back(\"http://x\"), l.safe_back(\"/b://c\"), l.safe_back(\"\"), l.safe_back(nil)]\nraise got.inspect unless got == [\"/a\", \"/\", \"/\", \"/\", \"/\"]\nputs \"own presence passed\"\n",
        )
        .assert_passes();
}
