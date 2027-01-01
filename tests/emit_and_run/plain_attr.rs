//! `plain_attr_app` on CRuby.

use super::plain_attr_app::app;

#[test]
fn a_plain_attr_reads_what_attr_reader_does() {
    app().run_test("test/models/loan_book_test.rb").assert_passes();
}
