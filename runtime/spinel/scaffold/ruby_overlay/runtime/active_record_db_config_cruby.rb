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

    # Rails' `ActiveRecord::DatabaseConfigurations.new(configurations)`:
    # builds a queryable collection of `HashConfig` entries from a parsed
    # `config/database.yml` Hash (supporting both 1-level `{ env => config }`
    # and 2-level `{ env => { name => config } }` shapes) and applies
    # `ENV["DATABASE_URL"]` to the primary config via `ConnectionUrlResolver`.
    class ConfigCollection
      attr_reader :configurations

      def initialize(raw)
        @configurations = build_configs(raw)
      end

      def configs_for(env_name: nil, name: nil, include_hidden: false)
        list = @configurations
        unless env_name.nil?
          target_env = env_name.to_s
          list = list.select { |c| c.env_name == target_env }
        end
        unless include_hidden
          list = list.reject { |c| c.respond_to?(:replica?) && c.replica? }
        end
        unless name.nil?
          target_name = name.to_s
          return list.find { |c| c.name == target_name }
        end
        list
      end

      def default_hash(env = Rails.env)
        cfg = configs_for(env_name: env.to_s, name: "primary")
        cfg ? cfg.configuration_hash : nil
      end

      def empty?
        @configurations.empty?
      end

      private

      def build_configs(raw)
        return [] if raw.nil?
        return raw.configurations if raw.is_a?(ConfigCollection)
        return [] unless raw.is_a?(Hash)

        env_url = ENV["DATABASE_URL"]
        url_hash = nil
        if !env_url.nil? && !env_url.empty? && defined?(ActiveRecord::DatabaseConfigurations::ConnectionUrlResolver)
          url_hash = ActiveRecord::DatabaseConfigurations::ConnectionUrlResolver.new(env_url).to_hash
        end

        out = []
        raw.each do |env, bucket|
          env_str = env.to_s
          if bucket.is_a?(String)
            cfg = resolve_url_string(bucket)
            out << HashConfig.new(env_str, "primary", apply_env_url(cfg, url_hash))
          elsif bucket.is_a?(Hash)
            if two_tier_bucket?(bucket)
              bucket.each do |db_name, sub|
                name_str = db_name.to_s
                cfg = if sub.is_a?(String)
                  resolve_url_string(sub)
                elsif sub.is_a?(Hash)
                  sub.dup
                else
                  next
                end
                cfg = apply_env_url(cfg, url_hash) if name_str == "primary"
                out << HashConfig.new(env_str, name_str, cfg)
              end
            else
              out << HashConfig.new(env_str, "primary", apply_env_url(bucket.dup, url_hash))
            end
          end
        end
        out
      end

      def two_tier_bucket?(bucket)
        !bucket.empty? && bucket.values.all? { |v| v.is_a?(Hash) || (v.is_a?(String) && v.include?("://")) } &&
          !bucket.key?("adapter") && !bucket.key?(:adapter) && !bucket.key?("database") && !bucket.key?(:database) &&
          !bucket.key?("url") && !bucket.key?(:url)
      end

      def resolve_url_string(url)
        if defined?(ActiveRecord::DatabaseConfigurations::ConnectionUrlResolver)
          ActiveRecord::DatabaseConfigurations::ConnectionUrlResolver.new(url).to_hash
        else
          { url: url }
        end
      end

      def apply_env_url(cfg, url_hash)
        merged = {}
        cfg.each { |k, v| merged[k.is_a?(String) ? k.to_sym : k] = v }
        if merged[:url].is_a?(String) && !merged[:url].empty?
          resolved = resolve_url_string(merged.delete(:url))
          merged = merged.merge(resolved)
        end
        merged = merged.merge(url_hash) if url_hash.is_a?(Hash)
        merged
      end
    end

    def self.new(configurations = {})
      ConfigCollection.new(configurations)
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

      def replica?
        return false if @configuration.nil?
        lookup(@configuration, "replica") == true
      end
    end
  end
end
