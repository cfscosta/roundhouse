#[path = "support/emit_and_run.rs"]
mod emit_and_run;

#[test]
fn rails_root_join_require_ingests_in_app_script_and_transitive_require_relative() {
    let run = emit_and_run::real_blog()
        .write(
            "tools/shared/constants.rb",
            r#"module SharedCli
  MAX_ITEMS = 500
end
"#,
        )
        .write(
            "tools/shared/reader.rb",
            r##"require_relative "constants"

module SharedCli
  class Error < StandardError; end

  class Client
    def initialize(limit)
      @limit = limit
    end

    def summary
      "limit=#{@limit}/#{MAX_ITEMS}"
    end
  end

  def self.run_cli
    raise "CLI must not execute during boot"
  end
end

SharedCli.run_cli if $PROGRAM_NAME == __FILE__ || $PROGRAM_NAME == "-"
"##,
        )
        .write(
            "app/services/remote_reader.rb",
            r##"require Rails.root.join("tools/shared/reader.rb").to_s

class RemoteReader
  PAGE_SIZE = SharedCli::MAX_ITEMS

  class CustomClient < SharedCli::Client
    def describe
      "custom:#{summary}"
    end
  end

  def self.check
    CustomClient.new(PAGE_SIZE).describe
  end
end
"##,
        )
        .run_ruby(
            r##"
raise "bad=#{RemoteReader.check.inspect}" unless RemoteReader.check == "custom:limit=500/500"
raise "err" unless SharedCli::Error < StandardError
"##,
        );
    run.assert_passes();
}

#[test]
fn rails_root_join_multi_segment_require_reaches_ignored_lib_file() {
    let run = emit_and_run::real_blog()
        .write(
            "config/application.rb",
            r#"module Blog
  class Application < Rails::Application
    config.autoload_lib(ignore: %w[assets tasks extra_ignored])
  end
end
"#,
        )
        .write(
            "lib/extra_ignored/token_format.rb",
            r##"module TokenFormat
  PREFIX = "tok_"

  def self.wrap(value)
    "#{PREFIX}#{value}"
  end
end
"##,
        )
        .write(
            "app/services/token_issuer.rb",
            r#"require ::Rails.root.join("lib", "extra_ignored", "token_format")

class TokenIssuer
  def self.issue(raw)
    TokenFormat.wrap(raw)
  end
end
"#,
        )
        .run_ruby(
            r##"
raise "tok=#{TokenIssuer.issue("abc").inspect}" unless TokenIssuer.issue("abc") == "tok_abc"
"##,
        );
    run.assert_passes();
}

#[test]
fn rails_root_join_allows_empty_segments_constant_only_targets_and_boot_sources() {
    let run = emit_and_run::real_blog()
        .write(
            "config/application.rb",
            r#"require Rails.root.join("tools", "", "boot_constants.rb").to_s

module Blog
  class Application < Rails::Application
  end
end
"#,
        )
        .write(
            "config/initializers/extra_tools.rb",
            r#"require Rails.root.join("tools", "init_helper.rb").to_s
"#,
        )
        .write("tools/boot_constants.rb", "CLI_LIMIT = 42\n")
        .write(
            "tools/init_helper.rb",
            r#"module InitHelper
  def self.value
    CLI_LIMIT + 1
  end
end
"#,
        )
        .write(
            "app/services/boot_probe.rb",
            r#"class BootProbe
  def self.answer
    InitHelper.value
  end
end
"#,
        )
        .run_ruby(
            r##"
raise "ans=#{BootProbe.answer.inspect}" unless BootProbe.answer == 43
"##,
        );
    run.assert_passes();
}
