//! The app and script `emit_and_run::paperclip_store` and its Spinel lane share: files kept on this machine. Every
//! expected answer is kt-paperclip 8.0.0's, from the same steps. The styles need ImageMagick, so a script asks for none.

use super::emit_and_run;

const LOCK: &str = "GEM\n  remote: https://rubygems.org/\n  specs:\n    kt-paperclip (8.0.0)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  kt-paperclip\n";

pub(crate) fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("Gemfile.lock", LOCK)
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema.define do\n  create_table \"docs\", force: :cascade do |t|\n    t.string \"name\"\n    t.string \"file_file_name\"\n    t.string \"file_content_type\"\n    t.integer \"file_file_size\"\n    t.datetime \"file_updated_at\"\n  end\nend\n",
        )
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write(
            "app/models/doc.rb",
            r#"class Doc < ApplicationRecord
  has_attached_file :file, path: ":rails_root/tmp/store_probe/:id/:style/:filename"
  validates_attachment_content_type :file, content_type: ["text/plain", "image/png"]
  validates :name, length: { maximum: 3 }

  def self.keep(name, text)
    create!(file: upload(name, text))
  end

  def self.upload(name, text)
    ActionDispatch::Http::UploadedFile.new(text, name, "application/x-anything")
  end

  def swap(name, text)
    self.file = self.class.upload(name, text)
    save
  end

  def drop_file
    self.file = nil
    save!
  end
end
"#,
        )
}

pub(crate) const SCRIPT: &str = r##"def check(what, got, want)
  raise "#{what}: #{got.inspect}, want #{want.inspect}" unless got == want
end
root = Rails.root.to_s + "/tmp/store_probe"
tree = -> { Dir.glob(root + "/**/*").select { |f| File.file?(f) }.map { |f| f.sub(root, "") }.sort }

doc = Doc.new(file: Doc.upload("my notes?.txt", "hello"))
check "the columns at once", [doc.file_file_name, doc.file_content_type, doc.file_file_size, doc.file_updated_at.nil?], ["my_notes_.txt", "text/plain", 5, false]
check "the file not yet", [doc.file.dirty?, tree.call], [true, []]
doc.save!
check "with the save", [tree.call, File.binread(doc.file.path), doc.file.dirty?], [["/1/original/my_notes_.txt"], "hello", false]
check "a replacement", [doc.swap("b.txt", "bye"), tree.call, File.binread(doc.file.path)], [true, ["/1/original/b.txt"], "bye"]
check "a save that fails", [(doc.name = "toolong"; doc.swap("c.txt", "no")), tree.call], [false, ["/1/original/b.txt"]]

doc = Doc.find(doc.id)
check "a type that is refused", [doc.swap("x.pdf", "%PDF-1.4 x"), doc.errors.to_a, tree.call], [false, ["File content type is invalid", "File is invalid"], ["/1/original/b.txt"]]
doc = Doc.find(doc.id)
check "bytes that are not the name's", [doc.swap("x.txt", "\x89PNG\r\n\x1A\n0000"), doc.errors.to_a], [false, ["File has contents that are not what they are reported to be"]]
doc = Doc.find(doc.id)
doc.file = ""
check "an empty field", [doc.file?, doc.file.dirty?], [true, false]
copy = Doc.create!(file: doc.file)
check "another's file", [copy.file_file_name, File.binread(copy.file.path)], ["b.txt", "bye"]
doc.drop_file
check "nil", [doc.file?, tree.call], [false, ["/2/original/b.txt"]]
Doc.transaction do
  copy.destroy
  raise ActiveRecord::Rollback
end
check "a destroy rolled back", tree.call, ["/2/original/b.txt"]
Doc.find(copy.id).destroy
check "a destroy", [tree.call, Dir.exist?(root + "/2")], [[], false]
kept = Doc.keep("k.txt", "k")
check "through create!", File.binread(kept.file.path), "k"
Doc.find(kept.id).destroy
"##;
