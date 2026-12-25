//! `add_reference` with a foreign key and a default rebuilds the SQLite
//! table. Rails 8.1.4.1 runs it over a row that already points nowhere, in a
//! transaction and out of one, and enforces foreign keys again after it.

use super::emit_and_run;

#[test]
fn a_table_whose_rows_already_point_nowhere_is_rebuilt() {
    emit_and_run::real_blog()
        .write(
            "test/models/old_violation_test.rb",
            r#"require "test_helper"

class OldViolationTest < ActiveSupport::TestCase
  self.use_transactional_tests = false

  test "add_reference over a row that points nowhere" do
    conn = ActiveRecord::Base.connection
    article = Article.create!(title: "Here", body: "A body that is long enough")
    [ true, false ].each do |in_transaction|
      [ article.id, 999_999 ].each do |default|
        conn.execute("DROP TABLE IF EXISTS old_notes")
        conn.execute("DROP TABLE IF EXISTS old_refs")
        conn.execute("CREATE TABLE old_refs (id INTEGER PRIMARY KEY, first_id INTEGER REFERENCES articles(id))")
        conn.execute("PRAGMA foreign_keys = OFF")
        conn.execute("INSERT INTO old_refs (id, first_id) VALUES (1, 404404)")
        conn.execute("PRAGMA foreign_keys = ON")
        if in_transaction
          ActiveRecord::Base.transaction { conn.add_reference(:old_refs, :article, foreign_key: true, default: default) }
        else
          conn.execute("CREATE TABLE old_notes (id INTEGER PRIMARY KEY, ref_id INTEGER REFERENCES old_refs(id) ON DELETE CASCADE)")
          conn.execute("INSERT INTO old_notes (ref_id) VALUES (1)")
          conn.add_reference(:old_refs, :article, foreign_key: true, default: default)
          assert_equal [ [ 1, 1 ] ], conn.select_rows("SELECT id, ref_id FROM old_notes")
        end
        assert_equal [ [ 1, 404404, default ] ], conn.select_rows("SELECT id, first_id, article_id FROM old_refs")
        assert_equal 1, conn.select_value("PRAGMA foreign_keys")
        assert_equal 0, conn.select_value("PRAGMA defer_foreign_keys")
        assert_raises(ActiveRecord::InvalidForeignKey) { conn.execute("INSERT INTO old_refs (id, article_id) VALUES (2, 12345)") }
      end
    end
  ensure
    conn.execute("DROP TABLE IF EXISTS old_notes")
    conn.execute("DROP TABLE IF EXISTS old_refs")
  end
end
"#,
        )
        .run_test("test/models/old_violation_test.rb")
        .assert_passes();
}
