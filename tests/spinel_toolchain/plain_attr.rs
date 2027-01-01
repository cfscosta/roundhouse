//! `plain_attr_app` on Spinel.

use super::plain_attr_app::app;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_plain_attr_reads_what_attr_reader_does_on_spinel() {
    app()
        .run_spinel("book = LoanBook.open([\"Emma\"])\nbook.desk = \"front\"\ngot = [book.titles.first, book.all_titles.first, book.names.first, book.room.to_s, book.shelf, book.desk, LoanBook.opened.to_s, book.sealed?.to_s]\nraise got.inspect unless got == [\"Emma\", \"Emma\", \"Ann\", \"3\", \"B2\", \"front\", \"1\", \"false\"]\n")
        .assert_passes();
}
