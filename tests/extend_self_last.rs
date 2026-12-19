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

/// A def redefined above the line answers with its last definition on the module, as on an includer; an alias written
/// after the line answers on the module too.
#[test]
fn extend_self_answers_the_last_def_and_an_alias_written_after_the_line() {
    emit_and_run::real_blog()
        .write(
            "app/models/counter.rb",
            "module Counter\n  def value\n    1\n  end\n\n  def value\n    2\n  end\n\n  def hello\n    \"hello\"\n  end\n\n  extend self\n\n  alias hi hello\nend\n",
        )
        .write("app/models/tallier.rb", "class Tallier\n  include Counter\nend\n")
        .write(
            "test/models/counter_test.rb",
            r##"require "test_helper"

class CounterTest < ActiveSupport::TestCase
  test "the last def and the alias are answered on the module and by an includer" do
    assert_equal 2, Counter.value
    assert_equal 2, Tallier.new.value
    assert_equal "hello", Counter.hi
    assert_equal "hello", Tallier.new.hi
  end
end
"##,
        )
        .run_test("test/models/counter_test.rb")
        .assert_passes();
}

