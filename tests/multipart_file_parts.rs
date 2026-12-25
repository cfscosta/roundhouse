#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

const CONTRACT: &str = r##"require_relative "runtime/multipart"
require_relative "runtime/cgi_io"
boundary = "parts-test"
body = "--parts-test\r\nContent-Disposition: form-data; name=\"prompt[attachments][]\"; filename=\"first.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n\xFF\x00first\r\n--parts-test\r\nContent-Disposition: form-data; name=\"prompt[attachments][]\"; filename=\"second.jpg\"\r\nContent-Type: image/jpeg\r\n\r\nsecond\r\n--parts-test--\r\n".b
form = ActionDispatch::Http::Multipart.parse(body, "multipart/form-data; boundary=#{boundary}")
raise "parts" unless form.file_parts.length == 2
raise "first" unless form.file_parts[0].file.original_filename == "first.jpg"
raise "bytes" unless form.file_parts[0].file.read == "\xFF\x00first".b
raise "last" unless form.files["prompt[attachments][]"].original_filename == "second.jpg"
params = {}
form.file_parts.each { |part| CgiIo.assign_form_pair(params, part.name, part.file) }
files = params["prompt"]["attachments"]
raise "array" unless files.is_a?(Array) && files.length == 2
raise "order" unless files.map(&:original_filename) == ["first.jpg", "second.jpg"]
file = form.file_parts[0].file.tempfile
path = file.path
raise "position" unless file.pos == 0
raise "read" unless file.read(2).to_s.bytesize == 2 && file.pos == 2
file.rewind
raise "rewind" unless file.pos == 0
file.close!
raise "cleanup" unless file.closed? && !File.exist?(path)
File.binwrite(path, "replacement")
file.close!
raise "closed twice" unless File.exist?(path) && File.binread(path) == "replacement"
File.delete(path)
second = form.file_parts[1].file.tempfile
other_path = second.path
second.unlink
raise "unlink" if File.exist?(other_path)
File.binwrite(other_path, "replacement")
second.close!
raise "unlink then close" unless second.closed? && File.exist?(other_path)
File.delete(other_path)
missing = ActionDispatch::Http::UploadedTempfile.new("body", "missing.txt")
missing_path = missing.path
File.delete(missing_path)
missing.close!
File.binwrite(missing_path, "replacement")
missing.unlink
raise "missing then replaced" unless File.exist?(missing_path)
File.delete(missing_path)
puts "PASS"
"##;

// Rack 3.2.9 answers UTF-8 for the same body (`tag_multipart_encoding`).
const TEXT_PART_CONTRACT: &str = r##"require_relative "runtime/multipart"
body = "--parts-test\r\nContent-Disposition: form-data; name=\"note[title]\"\r\n\r\nA\xC3\xA7\xC3\xA3o\r\n--parts-test--\r\n".b
form = ActionDispatch::Http::Multipart.parse(body, "multipart/form-data; boundary=parts-test")
title = form.fields["note[title]"]
raise "encoding #{title.encoding}" unless title.encoding == Encoding::UTF_8
raise "normalize" unless title.unicode_normalize(:nfd).length == 6
raise "join" unless "T\u00edtulo: " + title == "T\u00edtulo: A\u00e7\u00e3o"
puts "PASS"
"##;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table :widgets do |t|\n    t.string :name\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n")
        .write("app/models/widget.rb", "class Widget < ApplicationRecord\nend\n")
}

#[test]
fn repeated_multipart_files_keep_order_and_binary_bytes() {
    app().run_ruby(CONTRACT).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn repeated_file_parts_run_with_emitted_rbs() {
    app().run_spinel_with_rbs(CONTRACT).assert_passes();
}

#[test]
fn failed_tempfile_removal_is_visible_and_retryable() {
    app().run_ruby(r##"require_relative "runtime/multipart"
require "tmpdir"
Dir.mktmpdir do |dir|
  # A non-directory component makes exist? answer false even as root.
  uploads = File.join(dir, "uploads")
  saved = File.join(dir, "saved")
  Dir.mkdir(uploads)
  ENV["TMPDIR"] = uploads
  file = ActionDispatch::Http::UploadedTempfile.new("body", "file.txt")
  File.rename(uploads, saved)
  File.write(uploads, "blocked")
  begin
    file.close!
    raise "close! hid a failed removal"
  rescue Errno::ENOTDIR
    raise "stream still open" unless file.closed?
  end
  File.delete(uploads)
  File.rename(saved, uploads)
  raise "missing original" unless File.binread(file.path) == "body"
  file.close!
  raise "cleanup did not retry" if File.exist?(file.path)
end
"##).assert_passes();
}

#[test]
fn a_text_part_is_utf8_as_rack_tags_it() {
    app().run_ruby(TEXT_PART_CONTRACT).assert_passes();
}

#[test]
fn emitted_ruby_multipart_upload_exposes_a_rewound_tempfile() {
    app()
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  post '/upload', to: 'uploads#create'\nend\n",
        )
        .write("app/controllers/uploads_controller.rb", r#"class UploadsController < ActionController::API
  def create
    upload = params[:file]
    file = upload.tempfile
    render json: {
      name: upload.original_filename,
      type: upload.content_type,
      position: file.pos,
      suffix: File.extname(file.path),
      bytes: file.read.bytes,
      memoized: upload.tempfile.equal?(file)
    }
  ensure
    file.close! if file
  end
end
"#)
        .run_ruby(r##"require "rack"
body = "--tempfile-test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"package.tar.gz\"\r\nContent-Type: application/octet-stream\r\n\r\n\xFF\x00A\r\nB\r\n--tempfile-test--\r\n".b
app, = Rack::Builder.parse_file("config.ru")
response = Rack::MockRequest.new(app).post("http://localhost/upload",
  "CONTENT_TYPE" => "multipart/form-data; boundary=tempfile-test", input: body)
raise "upload status #{response.status}: #{response.body}" unless response.status == 200
expected = {"name" => "package.tar.gz", "type" => "application/octet-stream", "position" => 0, "suffix" => ".gz", "bytes" => [255, 0, 65, 13, 10, 66], "memoized" => true}
raise "upload changed: #{response.body}" unless JSON.parse(response.body) == expected
"##)
        .assert_passes();
}
