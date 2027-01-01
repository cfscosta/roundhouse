//! End-to-end tests for modeled `rubyzip` (`Zip::File`, `Zip::Entry`,
//! `Zip::OutputStream`, `Zip::Error`) on Spinel and the Ruby family.
#[path = "support/scratch.rs"]
mod scratch;

use std::path::PathBuf;
use std::process::Command;

struct App(PathBuf);

impl App {
    fn new() -> Self {
        let app = Self(scratch::dir("roundhouse-rubyzip"));
        app.write(
            "db/schema.rb",
            "ActiveRecord::Schema[8.1].define do\nend\n",
        );
        app.write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/bundle\", to: \"bundles#show\"\nend\n");
        app.write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        );
        app.write(
            "app/controllers/bundles_controller.rb",
            r#"class BundlesController < ApplicationController
  def show
    ZipBundle.pack("/tmp/rh_zip_dummy.zip", [["a.txt", "ok"]])
    render plain: ZipBundle.unpack("/tmp/rh_zip_dummy.zip")["a.txt"].to_s
  end
end
"#,
        );
        app.write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        );
        app.write(
            "app/services/zip_bundle.rb",
            r#"class ZipBundle
  def self.pack(path, items)
    Zip::OutputStream.open(path) do |zip|
      items.each do |name, body|
        zip.put_next_entry(name)
        zip.write(body)
      end
    end
  end

  def self.unpack(path)
    out = {}
    Zip::File.open(path) do |zip|
      zip.each do |entry|
        next if entry.directory?
        raise "not a file: #{entry.name}" unless entry.ftype == :file
        chunks = []
        entry.get_input_stream do |io|
          while (chunk = io.read(16))
            chunks << chunk
          end
        end
        out[entry.name] = chunks.join
      end
    end
    out
  rescue Zip::Error => e
    { "_error" => e.message }
  end

  def self.roundtrip_buffer(name, body)
    buffer = Zip::OutputStream.write_buffer do |zip|
      zip.put_next_entry(name)
      zip.write(body)
    end
    stream = Zip::InputStream.new(buffer)
    entry = stream.get_next_entry
    out = [entry.name, stream.read, stream.get_next_entry]
    stream.close
    out
  end

  def self.copy(src, dst)
    Zip::File.open(src) do |zip|
      Zip::OutputStream.open(dst) do |out|
        zip.each do |entry|
          out.put_next_entry(entry)
          entry.get_input_stream { |io| out.write(io.read) }
        end
      end
    end
  end

  def self.reuse_buffer
    buffer = Zip::OutputStream.write_buffer do |zip|
      zip.put_next_entry("a")
    end
    Zip::OutputStream.write_buffer(buffer) do |zip|
      zip.put_next_entry("b")
    end
    stream = Zip::InputStream.new(buffer)
    names = []
    while (entry = stream.get_next_entry)
      names << entry.name
    end
    names
  end

  def self.stream_names(path)
    names = []
    Zip::InputStream.open(path) do |io|
      while (entry = io.get_next_entry)
        names << [entry.name, io.read]
      end
    end
    names
  end
end
"#,
        );
        // As mastodon writes a backup and discourse a folder, and as both read one.
        app.write(
            "app/services/zip_writer.rb",
            r#"class ZipWriter
  NOTE = "note.json"

  def self.backup(path, disk)
    Zip::File.open(path, create: true) do |zip|
      dump!(zip)
      zip.add("disk/a.txt", disk)
      zip.mkdir("made")
      zip.comment = "backup"
    end
  end

  def self.dump!(zipfile)
    zipfile.get_output_stream(NOTE) do |io|
      io.write("{")
      io.puts("}")
      io << "end"
    end
  end

  def self.change(path)
    Zip::File.open(path) do |zip|
      zip.rename(NOTE, "renamed.json")
      zip.remove("made")
    end
  end

  def self.listing(path)
    Zip::File.open(path) do |zip|
      names = zip.map { |entry| entry.name }
      kept = zip.select { |entry| entry.file? }.sort_by { |entry| entry.name }
      [names, kept.map { |entry| entry.size }, zip.comment, zip.glob("**/*.txt").map(&:name), zip.size]
    end
  end

  def self.take(path, name, folder)
    Zip::File.open(path) { |zip| zip.extract(name, name, destination_directory: folder) }
  rescue Zip::DestinationExistsError
    "there already"
  end

  def self.first_line(path, name)
    zip = Zip::File.open(path)
    entry = zip.find_entry(name)
    return nil if entry.nil?
    line = entry.get_input_stream { |io| io.gets }
    zip.close
    line
  end

  def self.refused(path)
    Zip::File.open(path) { |zip| zip.get_entry("nope").name }
  rescue Errno::ENOENT => e
    e.message
  end
end
"#,
        );
        app
    }

    fn write(&self, path: &str, source: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }

    fn emit(&self, target: &str) -> (bool, String, PathBuf) {
        let out = self.0.join("out").join(target);
        let _ = std::fs::remove_dir_all(&out);
        let output = Command::new(env!("CARGO_BIN_EXE_roundhouse"))
            .args(["--target", target])
            .arg(&self.0)
            .arg("-o")
            .arg(&out)
            .output()
            .expect("run roundhouse");
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
            out,
        )
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn rubyzip_emits_port_on_spinel_swaps_gem_on_ruby_and_refuses_non_ruby() {
    let app = App::new();

    // 1. Spinel emits the pure-Ruby port and requires it from ZipBundle.
    let (ok_spinel, err_spinel, out_spinel) = app.emit("spinel");
    assert!(ok_spinel, "spinel emit failed:\n{err_spinel}");
    let spinel_port = std::fs::read_to_string(out_spinel.join("runtime/rubyzip.rb")).unwrap();
    assert!(spinel_port.contains("class OutputStream"), "{spinel_port}");
    let svc = std::fs::read_to_string(out_spinel.join("app/models/zip_bundle.rb")).unwrap();
    assert!(svc.contains("require_relative \"../../runtime/rubyzip\""), "{svc}");

    // 2. Ruby family swaps `runtime/rubyzip.rb` to `require "zip"` and declares `rubyzip` in Gemfile.
    let (ok_ruby, err_ruby, out_ruby) = app.emit("ruby");
    assert!(ok_ruby, "ruby emit failed:\n{err_ruby}");
    let ruby_shim = std::fs::read_to_string(out_ruby.join("runtime/rubyzip.rb")).unwrap();
    assert!(ruby_shim.contains("require \"zip\""), "{ruby_shim}");
    let gemfile = std::fs::read_to_string(out_ruby.join("Gemfile")).unwrap();
    assert!(gemfile.contains("gem \"rubyzip\""), "{gemfile}");

    // 3. Non-Ruby targets refuse `Zip::*`.
    let (ok_rust, err_rust, _) = app.emit("rust");
    assert!(!ok_rust, "rust target should refuse Zip:\n{err_rust}");

    // 4. Execute the emitted pure-Ruby Spinel port end-to-end under Ruby (round-trip + symlink + corrupt zip).
    let probe = r#"
require_relative "runtime/rubyzip"
require_relative "app/models/zip_bundle"

zip_path = File.join(__dir__, "bundle.zip")
ZipBundle.pack(zip_path, [
  ["index.html", "<h1>Hello Roundhouse!</h1>"],
  ["nested/long.txt", "Roundhouse+Spinel " * 200],
  ["empty.txt", ""]
])

unpacked = ZipBundle.unpack(zip_path)
raise "index mismatch" unless unpacked["index.html"] == "<h1>Hello Roundhouse!</h1>"
raise "long mismatch" unless unpacked["nested/long.txt"] == ("Roundhouse+Spinel " * 200)
raise "empty mismatch" unless unpacked["empty.txt"] == ""

# Corrupt zip raises Zip::Error caught by ZipBundle.unpack
bad_path = File.join(__dir__, "bad.zip")
File.write(bad_path, "not a zip")
bad = ZipBundle.unpack(bad_path)
raise "expected error hash, got #{bad.inspect}" unless bad.key?("_error")

# Zip::OutputStream.write_buffer + Zip::InputStream.new / .open / .open_buffer
buf_res = ZipBundle.roundtrip_buffer("nested/synthetic.txt", "ZIP payload\n")
raise "roundtrip_buffer mismatch: #{buf_res.inspect}" unless buf_res == ["nested/synthetic.txt", "ZIP payload\n", nil]

copy_path = File.join(__dir__, "copy.zip")
ZipBundle.copy(zip_path, copy_path)
copied = ZipBundle.unpack(copy_path)
raise "copy mismatch: #{copied.keys.inspect}" unless copied.keys == ["index.html", "nested/long.txt", "empty.txt"] && copied["index.html"] == "<h1>Hello Roundhouse!</h1>"

reused = ZipBundle.reuse_buffer
raise "reuse_buffer mismatch: #{reused.inspect}" unless reused == ["b"]

streamed = ZipBundle.stream_names(zip_path)
raise "stream_names mismatch: #{streamed.inspect}" unless streamed == [
  ["index.html", "<h1>Hello Roundhouse!</h1>"],
  ["nested/long.txt", "Roundhouse+Spinel " * 200],
  ["empty.txt", ""]
]

# Reject 65,535th entry before EOCD 16-bit sentinel / wrap while allowing 65,534 entries
limit_path = File.join(__dir__, "limit.zip")
os = Zip::OutputStream.new(limit_path)
begin
  os.instance_variable_set(:@records, Array.new(65534))
  raised = false
  begin
    os.put_next_entry("overflow.txt")
  rescue Zip::Error => e
    raised = e.message.include?("65535")
  end
  raise "expected Zip::Error on 65535th entry" unless raised
ensure
  os.instance_variable_set(:@records, [])
  os.close
end

require_relative "app/models/zip_writer"
disk = File.join(__dir__, "disk.txt")
File.write(disk, "on disk")
backup = File.join(__dir__, "backup.zip")
ZipWriter.backup(backup, disk)
listed = ZipWriter.listing(backup)
raise "listing: #{listed.inspect}" unless listed == [["note.json", "disk/a.txt", "made/"], [7, 6], "backup", ["disk/a.txt"], 3]
raise "line" unless ZipWriter.first_line(backup, "note.json") == "{}\n" && ZipWriter.first_line(backup, "no").nil?
ZipWriter.change(backup)
raise "changed: #{ZipWriter.listing(backup).inspect}" unless ZipWriter.listing(backup)[0] == ["disk/a.txt", "renamed.json"]
raise "refused" unless ZipWriter.refused(backup) == "No such file or directory - nope"
ZipWriter.take(backup, "renamed.json", __dir__)
raise "taken" unless File.read(File.join(__dir__, "renamed.json")) == "{}\nend"
raise "twice" unless ZipWriter.take(backup, "renamed.json", __dir__) == "there already"

puts "RUBYZIP_COMPAT_OK"
"#;
    std::fs::write(out_spinel.join("_probe.rb"), probe).unwrap();
    let run = Command::new("ruby")
        .arg(out_spinel.join("_probe.rb"))
        .current_dir(&out_spinel)
        .output()
        .expect("run ruby probe");
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success() && stdout.contains("RUBYZIP_COMPAT_OK"),
        "ruby probe failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}

#[test]
fn the_port_answers_what_the_gem_does() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dir = scratch::dir("roundhouse-rubyzip-forms");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(root.join("runtime/spinel/rubyzip.rb"), dir.join("rubyzip.rb")).unwrap();
    std::fs::copy(root.join("tests/rubyzip_forms.rb"), dir.join("forms.rb")).unwrap();
    let run = Command::new("ruby").args(["forms.rb", "made"]).current_dir(&dir).output().expect("run ruby");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), include_str!("rubyzip_forms.expected"));
}

#[test]
fn a_locked_2_x_extracts_to_the_path_it_is_given() {
    let app = App::new();
    app.write("Gemfile", "source \"https://rubygems.org\"\ngem \"rails\"\ngem \"rubyzip\"\n");
    app.write("Gemfile.lock", "GEM\n  remote: https://rubygems.org/\n  specs:\n    rubyzip (2.4.1)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  rubyzip\n");
    let (ok, err, out) = app.emit("spinel");
    assert!(ok, "{err}");
    let probe = r#"
require_relative "runtime/rubyzip"
Dir.mkdir(File.join(__dir__, "taken"))
path = File.join(__dir__, "old.zip")
File.write(File.join(__dir__, "a.txt"), "a")
File.chmod(0o600, File.join(__dir__, "a.txt"))
Zip::File.open(path, true) { |zip| zip.add("a.txt", File.join(__dir__, "a.txt")) }
given = File.join(__dir__, "taken", "b.txt")
Zip::File.open(path) { |zip| zip.extract("a.txt", given) }
raise "not where it was told" unless File.read(given) == "a"
raise "restored a mode" if (File.stat(given).mode & 0o777) == 0o600
puts "done"
"#;
    std::fs::write(out.join("_probe.rb"), probe).unwrap();
    let run = Command::new("ruby").arg("_probe.rb").current_dir(&out).output().expect("run ruby");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
}
