pub const SOURCE: &str = r#"class StringRemoveProbe
  GRAPHICS = /[\u{1F300}-\u{1FAFF}]|!+/

  def self.results
    text = "hello world 🎉!!"
    [text.remove(GRAPHICS), text.remove(/o+/), text.remove("lo"), text.to_s.remove(GRAPHICS)]
  end
end
"#;

pub const ASSERTIONS: &str = r#"expected = ["hello world ", "hell wrld 🎉!!", "hel world 🎉!!", "hello world "]
got = StringRemoveProbe.results
raise "String#remove parity: #{got.inspect}" unless got == expected
puts "String remove emitted contract passed"
"#;
