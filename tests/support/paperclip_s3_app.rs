//! The app and script `emit_and_run::paperclip_s3` and its Spinel lane share: attachments kept in a bucket, against a small
//! S3 in the same process. Every expected answer is kt-paperclip 8.0.0's, over the same server.

use super::emit_and_run;

const LOCK: &str = "GEM\n  remote: https://rubygems.org/\n  specs:\n    aws-sdk-s3 (1.250.0)\n    kt-paperclip (8.0.0)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  aws-sdk-s3\n  kt-paperclip\n";

pub(crate) fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("Gemfile.lock", LOCK)
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema.define do\n  create_table \"docs\", force: :cascade do |t|\n    t.string \"file_file_name\"\n    t.string \"file_content_type\"\n    t.integer \"file_file_size\"\n    t.datetime \"file_updated_at\"\n  end\nend\n",
        )
        .write(
            "config/application.rb",
            "require_relative \"boot\"\nrequire \"rails/all\"\nmodule Shop\n  class Application < Rails::Application\n    config.paperclip_defaults = { storage: :s3, bucket: \"b\", s3_region: \"ap-northeast-1\", s3_host_name: \"h.example.com\", s3_protocol: \"https\", s3_credentials: { access_key_id: \"AK\", secret_access_key: \"SK\" } }\n  end\nend\n",
        )
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write(
            "app/models/doc.rb",
            r#"class Doc < ApplicationRecord
  has_attached_file :file, path: "k/:id/:style/:filename", s3_permissions: :private, bucket: ->(kept) { kept.instance.file_content_type == "text/csv" ? "tables" : "b" }, s3_credentials: { credentials: Aws::Credentials.new("AK", "SK") }, s3_url_options: ->(doc) { { response_content_type: doc.file_content_type } }, s3_headers: { "Cache-Control" => "max-age=9", "Expires" => Time.at(1_800_000_000).utc.httpdate }, s3_options: { endpoint: ENV["S3_ENDPOINT"], force_path_style: true }
  do_not_validate_attachment_file_type :file

  def self.keep(name, text)
    create!(file: ActionDispatch::Http::UploadedFile.new(text, name, "text/plain"))
  end

  def swap(name, text)
    self.file = ActionDispatch::Http::UploadedFile.new(text, name, "text/plain")
    save!
  end

  def bytes
    Paperclip.io_adapters.for(file).read
  end

  def copied
    Doc.create!(file: file)
  end

  def link
    file.expiring_url(60)
  end

  def there?
    file.exists?
  end
end
"#,
        )
}

pub(crate) const SCRIPT: &str = r##"def check(what, got, want)
  raise "#{what}: #{got.inspect}, want #{want.inspect}" unless got == want
end
server = TCPServer.new("127.0.0.1", 0)
port = server.addr[1]
kept = {}
kinds = {}
sent = {}
Thread.new do
  while true
    client = server.accept
    verb, target, _ = client.gets.to_s.split(" ")
    headers = {}
    while (line = client.gets.to_s.chomp) != ""
      name, value = line.split(": ", 2)
      headers[name.to_s.downcase] = value.to_s
    end
    body = client.read(headers["content-length"].to_i).to_s
    path, query = target.to_s.split("?", 2)
    status = "200"
    answer = ""
    extra = ""
    if query.to_s.include?("list-type=2")
      listed = kept.keys.sort.select { |key| key.start_with?("/b/c/") }.map { |key| "<Contents><Key>#{key.delete_prefix("/b/")}</Key><Size>1</Size><LastModified>2026-01-02T03:04:05.000Z</LastModified></Contents>" }
      answer = "<ListBucketResult><IsTruncated>false</IsTruncated>#{listed.join}</ListBucketResult>"
    elsif verb == "PUT"
      from = headers["x-amz-copy-source"]
      kept[path.to_s] = from.nil? ? body : kept["/" + from].to_s
      kinds[path.to_s] = headers["content-type"].to_s
      sent[path.to_s] = [headers["x-amz-acl"].to_s, headers["cache-control"].to_s, headers["expires"].to_s]
      answer = "<CopyObjectResult><ETag>x</ETag></CopyObjectResult>" unless from.nil?
      status = "403" unless headers["authorization"].to_s.start_with?("AWS4-HMAC-SHA256 Credential=AK/")
    elsif verb == "DELETE"
      kept.delete(path.to_s)
      status = "204"
    elsif kept.key?(path.to_s)
      answer = kept[path.to_s].to_s
      extra = "content-type: #{kinds[path.to_s]}\r\nx-amz-meta-who: me\r\n"
    else
      status = "404"
      answer = "<Error><Code>NoSuchKey</Code><Message>gone</Message></Error>"
    end
    client.write("HTTP/1.1 #{status} X\r\n#{extra}content-length: #{answer.bytesize}\r\nconnection: close\r\n\r\n#{verb == "HEAD" ? "" : answer}")
    client.close
  end
end

ENV["S3_ENDPOINT"] = "http://127.0.0.1:#{port}"

doc = Doc.keep("a b.txt", "hello")
check "kept", kept, { "/b/k/1/original/a_b.txt" => "hello" }
check "as asked", [kinds["/b/k/1/original/a_b.txt"], sent["/b/k/1/original/a_b.txt"]], ["text/plain", ["private", "max-age=9", "Fri, 15 Jan 2027 08:00:00 GMT"]]
check "its URL", doc.file.url(:original, timestamp: false), "https://h.example.com/b/k/1/original/a_b.txt"
check "its bytes", Doc.find(doc.id).bytes, "hello"
check "there", doc.there?, true
check "a signed URL, with what the record asks for", doc.link.start_with?("http://127.0.0.1:#{port}/b/k/1/original/a_b.txt?response-content-type=text%2Fplain&X-Amz-Algorithm=AWS4-HMAC-SHA256"), true
table = Doc.keep("t.csv", "a,b")
check "another bucket for another record", kept["/tables/k/#{table.id}/original/t.csv"], "a,b"
table.destroy
other = doc.copied
check "a copy", kept["/b/k/3/original/a_b.txt"], "hello"
doc.swap("c.txt", "bye")
check "a replacement", [kept.keys.sort, doc.bytes], [["/b/k/1/original/c.txt", "/b/k/3/original/a_b.txt"], "bye"]
other.destroy
check "a destroy", kept.keys, ["/b/k/1/original/c.txt"]
doc.file = nil
doc.save!
check "nil", [kept.keys, doc.there?], [[], false]
"##;
