//! rails_pulse remote-mode package on the Spinel tree
//! (`runtime/gems/rails_pulse/`, registered by `src/gems/rails_pulse.rs`).

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

const LOCK: &str = "\
GIT
  remote: https://github.com/virtual360-io/rails_pulse.git
  revision: 34355db0101dc1c94c82b09219d376e759dcfeb6
  branch: remote-mode
  specs:
    rails_pulse (0.5.1.pre.3)
      rails (>= 7.2.0, < 9.0.0)

PLATFORMS
  ruby

DEPENDENCIES
  rails_pulse!

BUNDLED WITH
   2.5.0
";

fn app(with_gem: bool) -> emit_and_run::Overlay {
    let overlay = emit_and_run::empty_app()
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n");
    if with_gem { overlay.write("Gemfile.lock", LOCK) } else { overlay }
}

#[test]
fn the_package_ships_when_the_lock_pins_rails_pulse() {
    let (emitted, errors) = app(true).emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let boot = std::fs::read_to_string(emitted.join("boot.rb")).unwrap();
    let hooks = boot.find("require_relative \"runtime/request_hooks\"\n").expect("the hooks load");
    let package = boot
        .find("require_relative \"runtime/gems/rails_pulse/rails_pulse\"\n")
        .expect("the package loads");
    assert!(hooks < package, "{boot}");
    assert!(emitted.join("runtime/gems/rails_pulse/rails_pulse.rb").is_file());
}

#[test]
fn without_rails_pulse_nothing_of_it_ships() {
    let (emitted, _) = app(false).emit(BuildTarget::Spinel);
    let boot = std::fs::read_to_string(emitted.join("boot.rb")).unwrap();
    assert!(!boot.contains("require_relative \"runtime/gems/rails_pulse"), "{boot}");
    assert!(!emitted.join("runtime/gems/rails_pulse").exists());
}

#[test]
fn a_gemfile_require_false_keeps_the_package_out() {
    let (emitted, _) = app(true)
        .write("Gemfile", "gem \"rails_pulse\", require: false\n")
        .emit(BuildTarget::Spinel);
    let boot = std::fs::read_to_string(emitted.join("boot.rb")).unwrap();
    assert!(!boot.contains("require_relative \"runtime/gems/rails_pulse"), "{boot}");
}

#[test]
fn rails_pulse_configure_block_is_carried_into_boot_initializers() {
    let (emitted, errors) = app(true)
        .write(
            "config/initializers/rails_pulse.rb",
            "RailsPulse.configure do |config|\n  config.enabled = false\n  config.ignored_routes = [\"/up\"]\nend\n",
        )
        .emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let initializers = std::fs::read_to_string(emitted.join("config/initializers.rb"))
        .expect("config/initializers.rb should exist");
    assert!(
        initializers.contains("RailsPulse.configure") && initializers.contains("config.enabled = false"),
        "expected RailsPulse.configure block in config/initializers.rb:\n{initializers}"
    );
    assert!(
        initializers.contains("config.ignored_routes"),
        "expected ignored_routes setting in config/initializers.rb:\n{initializers}"
    );
    let boot = std::fs::read_to_string(emitted.join("boot.rb")).unwrap();
    let pkg = boot.find("require_relative \"runtime/gems/rails_pulse/rails_pulse\"").expect("package load");
    let init = boot.find("config/initializers").expect("initializers load");
    assert!(pkg < init, "rails_pulse package must load before config/initializers.rb:\n{boot}");
}

#[test]
fn ruby_target_loads_rails_pulse_when_referenced_and_skips_it_otherwise() {
    let (with_ref, errors) = app(true)
        .write(
            "app/controllers/health_controller.rb",
            "class HealthController < ApplicationController\n  def show\n    render plain: RailsPulse.enabled?.to_s\n  end\nend\n",
        )
        .write("config/routes.rb", "Rails.application.routes.draw { get '/health', to: 'health#show' }\n")
        .emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let facades = std::fs::read_to_string(with_ref.join("runtime/gem_facades.rb")).unwrap();
    let gemfile = std::fs::read_to_string(with_ref.join("Gemfile")).unwrap();
    assert!(facades.contains("\"rails_pulse\""), "expected ruby gem_facades.rb to require rails_pulse:\n{facades}");
    assert!(gemfile.contains("rails_pulse"), "expected ruby Gemfile to declare rails_pulse:\n{gemfile}");

    let (without_ref, errors) = app(false).emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let facades_unused = std::fs::read_to_string(without_ref.join("runtime/gem_facades.rb")).unwrap();
    assert!(
        !facades_unused.contains("\"rails_pulse\""),
        "expected unused app not to require rails_pulse:\n{facades_unused}"
    );
}

#[test]
fn sql_redactor_redacts_double_quoted_values_and_sender_splits_oversized_batches() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = r##"
module Rails
  def self.env
    "test"
  end
end
module RequestHooks
  class Hook; end
  def self.register(*); end
end
require_relative "runtime/gems/rails_pulse/rails_pulse"

# 1. ActiveRecord double-quoted identifiers stay preserved; SQLite DQS values are redacted.
cases = [
  [
    'SELECT "users".* FROM "users" WHERE "users"."email" = \'alice@example.com\' LIMIT 1',
    'SELECT "users".* FROM "users" WHERE "users"."email" = ? LIMIT ?',
  ],
  [
    'SELECT * FROM users WHERE email = "secret"',
    'SELECT * FROM users WHERE email = ?',
  ],
  [
    'SELECT * FROM "users" WHERE "users"."email" = "alice@example.com"',
    'SELECT * FROM "users" WHERE "users"."email" = ?',
  ],
  [
    'SELECT * FROM "users" WHERE "email" = "secret" AND "age" > 18',
    'SELECT * FROM "users" WHERE "email" = ? AND "age" > ?',
  ],
  [
    'INSERT INTO "users" ("email", "name") VALUES ("alice", "bob")',
    'INSERT INTO "users" ("email", "name") VALUES (?, ?)',
  ],
  [
    'INSERT INTO "main"."users" ("email") VALUES ("alice")',
    'INSERT INTO "main"."users" ("email") VALUES (?)',
  ],
  [
    'UPDATE "users" SET "email" = "alice@example.com", "name" = "Alice" WHERE "id" = 1',
    'UPDATE "users" SET "email" = ?, "name" = ? WHERE "id" = ?',
  ],
  [
    'SELECT * FROM "users" WHERE "role" IN ("admin", "staff")',
    'SELECT * FROM "users" WHERE "role" IN (?, ?)',
  ],
  [
    'SELECT "secret_val" FROM "users"',
    'SELECT ? FROM "users"',
  ],
  [
    'SELECT * FROM "posts" INNER JOIN "users" ON "users"."id" = "posts"."user_id" ORDER BY "posts"."created_at" DESC',
    'SELECT * FROM "posts" INNER JOIN "users" ON "users"."id" = "posts"."user_id" ORDER BY "posts"."created_at" DESC',
  ],
]
cases.each do |input, expected|
  got = RailsPulse::SqlRedactor.redact(input)
  raise "redact mismatch for #{input.inspect}:\n  got:      #{got.inspect}\n  expected: #{expected.inspect}" unless got == expected
end

# 2. Collector body limit constant and Sender batch splitting + single-item oversize isolation.
raise "expected 8 MiB limit" unless RailsPulse::Remote::MAX_INFLATED_BATCH_BYTES == 8 * 1024 * 1024

require "json"
sent_envelopes = []
fake_client = Object.new
fake_client.define_singleton_method(:post) do |gz_body|
  inflated = Zlib.gunzip(gz_body)
  sent_envelopes << inflated
  RailsPulse::Remote::PostResult.new(202, "", 0.0, "")
end

limit = 700
sender = RailsPulse::Remote::Sender.new(limit)
sender.instance_variable_set(:@client, fake_client)

small1 = "{\"type\":\"request\",\"id\":1,\"pad\":\"#{"a" * 180}\"}"
small2 = "{\"type\":\"request\",\"id\":2,\"pad\":\"#{"b" * 180}\"}"
small3 = "{\"type\":\"request\",\"id\":3,\"pad\":\"#{"c" * 180}\"}"
huge   = "{\"type\":\"request\",\"id\":99,\"pad\":\"#{"x" * 700}\"}"

accepted = sender.deliver([small1, huge, small2, small3])
raise "expected 2 split batches accepted, got #{accepted} (#{sent_envelopes.length} sent)" unless accepted == 2 && sent_envelopes.length == 2
sent_envelopes.each_with_index do |raw, idx|
  raise "batch #{idx} exceeded limit: #{raw.bytesize} > #{limit}" if raw.bytesize > limit
end
parsed_ids = sent_envelopes.flat_map { |raw| JSON.parse(raw)["items"].map { |it| it["id"] } }
raise "expected neighboring items [1, 2, 3] delivered intact, got #{parsed_ids.inspect}" unless parsed_ids == [1, 2, 3]
since, total = sender.take_dropped_sample
raise "expected exactly 1 dropped oversized item, got since=#{since} total=#{total}" unless since == 1 && total == 1

puts "ALL OK"
"##;
    let out = std::process::Command::new("ruby")
        .arg("-e")
        .arg(script)
        .current_dir(root)
        .output()
        .expect("ruby is on PATH");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stdout.contains("ALL OK"),
        "rails_pulse redactor/batch test failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
