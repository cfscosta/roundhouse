const SOURCE: &[u8] = br#"
class Box
  def initialize(item)
    @value = item
  end

  def self.number
    new(42)
  end

  def self.text
    self.new("ok")
  end

  def self.default_value
    new(42).value
  end

  def get_value
    @value
  end

  def read
    value
  end

  def value
    @value
  end
end

class Consumer
  def self.number
    Box.new(42).value
  end

  def self.mapping
    Box.new({"a" => "b"}).value
  end

  def self.labels
    Box.new(["left", "right"]).value
  end

  def self.optional_numbers
    Box.new([1, nil]).value
  end

  def self.text
    Box.new("hello").value
  end

  def self.nil_slot(pair); Box.new(pair[1]); end
  def self.past_end(pair); Box.new(pair[2]); end
  def self.optional_slot(pair); Box.new(pair[1]); end
  def self.optional_miss(pair); Box.new(pair[2]); end
  def self.saved_nil(pair); x = pair[2]; x.nil?; end
  def self.boxed_nil(pair); Box.new(pair[2]).value.nil?; end

  def self.article(article)
    Box.new(article).value
  end
end
"#;

const SIG: &str = r#"
class Box[T]
  @value: T
  def initialize: (T item) -> void
  def self.number: () -> Box[Integer]
  def self.text: () -> Box[String]
  def self.default_value: () -> Integer
  def get_value: () -> T
  def read: () -> T
  def value: () -> T
end

class Consumer
  def self.number: () -> Integer
  def self.mapping: () -> Hash[String, String]
  def self.labels: () -> Array[String]
  def self.optional_numbers: () -> Array[Integer?]
  def self.text: () -> String
  def self.nil_slot: ([Integer, nil] pair) -> Box[nil]
  def self.past_end: ([Integer, Integer] pair) -> Box[nil]
  def self.optional_slot: ([Integer, nil] pair) -> Box[Integer?]
  def self.optional_miss: ([Integer, Integer] pair) -> Box[Integer?]
  def self.saved_nil: ([Integer, Integer] pair) -> bool
  def self.boxed_nil: ([Integer, Integer] pair) -> bool
  def self.article: (Article article) -> Article
end
"#;

fn box_app(prefix: &str) -> std::path::PathBuf {
    let dir = scratch::dir(prefix);
    for (path, source) in [
        ("lib/box.rb", std::str::from_utf8(SOURCE).unwrap()),
        ("sig/box.rbs", SIG),
    ] {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, source.split_once("class Consumer").unwrap().0).unwrap();
    }
    dir
}
