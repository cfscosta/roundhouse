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
