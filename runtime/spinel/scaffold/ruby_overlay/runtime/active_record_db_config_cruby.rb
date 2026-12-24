# frozen_string_literal: true
# CRuby/JRuby extension of `ActiveRecord::DatabaseConfigurations::HashConfig`
# so `configuration_hash` exposes Symbol keys, primary `timeout:` (defaulting
# to 5000 for SQLite), and typed YAML `pragmas:` from `config/database.yml`.
#
# Lives in `ruby_overlay` rather than the shared Spinel `active_record_db_config.rb`
# because `pragmas:` nests a Hash inside `configuration_hash`, which widens
# Spinel's AOT Hash slot to a polymorphic Hash.
module ActiveRecord
  module DatabaseConfigurations
    # Per-environment primary database options (`timeout:`, `pragmas:`) read
    # from `config/database.yml` (`project::apply_database_config_options`).
    def self.default_options_for(env_name, adapter)
      opts = {}
      env = env_name.to_s
      # >>> generated: database-config-options
      # <<< generated: database-config-options
      if !opts.key?(:timeout) && adapter.to_s.include?("sqlite")
        opts[:timeout] = 5000
      end
      opts
    end

    class HashConfig
      def configuration_hash
        unless @configuration.nil?
          out = {}
          @configuration.each { |k, v| out[k.is_a?(String) ? k.to_sym : k] = v }
          return out
        end
        opts = ActiveRecord::DatabaseConfigurations.default_options_for(@env_name, @adapter)
        { adapter: @adapter, database: @database }.merge(opts)
      end
    end
  end
end
