//! `extend self` closing a module body (auto_html's `TagHelper`) makes the defs above it singleton methods as well:
//! Ruby looks a singleton method up when it is called, so where the line stands does not matter. Only the defs
//! below it took the class-method form, and `Helper.shout` was a NoMethodError.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

#[test]
fn a_def_above_a_closing_extend_self_is_called_on_the_module() {
    emit_and_run::real_blog()
        .write(
            "app/models/shouter.rb",
            "module Shouter\n  def shout(text)\n    loud(text) + \"!\"\n  end\n\n  def loud(text)\n    text.upcase\n  end\n  private :loud\n\n  extend self\nend\n",
        )
        .write(
            "test/models/shouter_test.rb",
            r##"require "test_helper"

class ShouterTest < ActiveSupport::TestCase
  test "the module answers its own defs" do
    assert_equal "HI!", Shouter.shout("hi")
  end
end
"##,
        )
        .run_test("test/models/shouter_test.rb")
        .assert_passes();
}

/// `extend self` adds singleton access; it does not take the instance methods away. A class that includes the module
/// still answers the def above the line (and an `alias_method` of it) as an instance method.
#[test]
fn a_def_above_a_closing_extend_self_stays_an_instance_method_of_an_includer() {
    emit_and_run::real_blog()
        .write(
            "app/models/greeter.rb",
            "module Greeter\n  def hello\n    \"hello\"\n  end\n  alias_method :hi, :hello\n\n  extend self\nend\n",
        )
        .write("app/models/polite.rb", "class Polite\n  include Greeter\nend\n")
        .write(
            "test/models/greeter_test.rb",
            r##"require "test_helper"

class GreeterTest < ActiveSupport::TestCase
  test "the module and an includer both answer the def above extend self" do
    assert_equal "hello", Greeter.hello
    assert_equal "hello", Polite.new.hello
    assert_equal "hello", Polite.new.hi
  end
end
"##,
        )
        .run_test("test/models/greeter_test.rb")
        .assert_passes();
}

