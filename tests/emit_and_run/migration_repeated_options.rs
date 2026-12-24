//! A migration option written twice takes its last value, as Ruby keeps the last of repeated keywords. The expected
//! columns and indexes are what ActiveRecord 8.1.4.1 makes of the same migration on SQLite.

use super::emit_and_run;

fn app(body: &str) -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/part.rb", "class Part < ApplicationRecord\nend\n")
        .write("db/migrate/20260101000000_create_parts.rb", &format!("class CreateParts < ActiveRecord::Migration[8.1]\n  def change\n{body}  end\nend\n"))
}

#[test]
fn a_repeated_option_takes_its_last_value() {
    let run = app("    create_table :parts, id: false, id: :integer do |t|\n      t.string :name, null: true, null: false\n      t.string :color, default: \"red\", default: \"blue\"\n    end\n    add_index :parts, :name, unique: false, unique: true\n")
        .run_ruby(
            r#"part = Part.create!(name: "a")
raise part.inspect unless part.id == 1 && Part.find(1).color == "blue"
nulls = begin
  Part.connection.execute("INSERT INTO parts (name) VALUES (NULL)")
  "taken"
rescue StandardError
  "refused"
end
raise "null name #{nulls}" unless nulls == "refused"
again = begin
  Part.connection.execute("INSERT INTO parts (name) VALUES ('a')")
  "taken"
rescue StandardError
  "refused"
end
raise "second name #{again}" unless again == "refused"
puts "repeated options passed"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("repeated options passed"), "{}", run.stdout);
}

#[test]
fn a_computed_option_key_is_refused() {
    for line in [
        "create_table(:parts) { |t| t.string :name, key => false }",
        "create_table(:parts, key => false) { |t| t.string :name }",
        "create_table(:parts) { |t| t.string :name, index: { key => true } }",
        "create_table(:parts) { |t| t.index :name, key => true }",
        "create_table(:parts) { |t| t.string :name }\n    add_index :parts, :name, key => true",
        "create_table(:parts) { |t| t.string :name }\n    add_column :parts, :size, :integer, key => false",
        "create_table(:parts) { |t| t.references :owner, polymorphic: true }\n    remove_reference :parts, :owner, key => true",
        "create_table(:parts) { |t| t.string :name }\n    drop_table :parts, key => :cascade",
    ] {
        let source = format!("class CreateParts < ActiveRecord::Migration[8.1]\n  def change\n    key = :null\n    {line}\n  end\nend\n");
        let mut schema = roundhouse::schema::Schema::default();
        let error = roundhouse::ingest::ingest_migration(source.as_bytes(), "db/migrate/20260101000000_create_parts.rb", &mut schema)
            .expect_err(line)
            .to_string();
        assert!(error.contains("computed key") || error.contains("must be literal"), "{line}: {error}");
    }
}
