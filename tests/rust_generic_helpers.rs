use roundhouse::{emit::rust, runtime_src::parse_library_with_rbs};
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

#[test]
fn class_helpers_do_not_require_an_instance_type_at_the_call_site() {
    let source = br#"
class Parcel
  def initialize(item)
    @item = item
  end
  def self.twice(value)
    value * 2
  end
  def scale(value)
    Parcel.twice(value)
  end
  def item
    @item
  end
end
class Client
  def self.issue
    Parcel.twice(21)
  end
end
"#;
    let rbs = r#"
class Parcel[T]
  @item: T
  def initialize: (T item) -> void
  def self.twice: (Integer value) -> Integer
  def scale: (Integer value) -> Integer
  def item: () -> T
end
class Client
  def self.issue: () -> Integer
end
"#;
    let classes = parse_library_with_rbs(source, rbs, "parcel.rb").unwrap();
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(
        r#"
fn main() {
    assert_eq!(Client::issue(), 42);
    assert_eq!(Parcel::twice(9), 18);
    let text = Parcel::new(String::from("a"));
    assert_eq!(text.scale(7), 14);
    assert_eq!(text.item(), "a");
    let number = Parcel::new(1_i64);
    assert_eq!(number.scale(2), 4);
    assert_eq!(number.item(), 1);
}
"#,
    );
    let dir = scratch::dir("rust-generic-helpers");
    std::fs::write(dir.join("main.rs"), &rs).unwrap();
    let output = Command::new("rustc")
        .current_dir(&dir)
        .args(["--edition=2024", "main.rs", "-o", "probe"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{rs}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(Command::new(dir.join("probe")).status().unwrap().success());
}
