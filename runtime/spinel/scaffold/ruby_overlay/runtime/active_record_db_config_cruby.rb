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
        effective_env = env_name.nil? && !name.nil? ? current_env : env_name
        list = @configurations
        unless effective_env.nil?
          target_env = effective_env.to_s
          list = list.select { |c| c.env_name == target_env }
        end
        unless include_hidden
          list = list.reject do |c|
            (c.respond_to?(:replica?) && c.replica?) ||
              (c.respond_to?(:database_tasks?) && !c.database_tasks?)
          end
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

      def current_env
        env = defined?(Rails) && Rails.respond_to?(:env) ? Rails.env.to_s : ""
        env = ENV["RAILS_ENV"].to_s if env.empty?
        env = ENV["RACK_ENV"].to_s if env.empty?
        env.empty? ? "development" : env
      end

      def build_configs(raw)
        return raw.configurations if raw.is_a?(ConfigCollection)
        raw_hash = raw.is_a?(Hash) ? raw : {}

        env_url = ENV["DATABASE_URL"]
        url_hash = nil
        if !env_url.nil? && !env_url.empty? && defined?(ActiveRecord::DatabaseConfigurations::ConnectionUrlResolver)
          url_hash = ActiveRecord::DatabaseConfigurations::ConnectionUrlResolver.new(env_url).to_hash
        end
        active_env = current_env

        out = []
        raw_hash.each do |env, bucket|
          env_str = env.to_s
          env_override = env_str == active_env ? url_hash : nil
          if bucket.is_a?(String)
            # Explicit URL string takes precedence over ENV["DATABASE_URL"].
            out << HashConfig.new(env_str, "primary", resolve_url_string(bucket))
          elsif bucket.is_a?(Hash)
            if two_tier_bucket?(bucket)
              bucket.each do |db_name, sub|
                name_str = db_name.to_s
                cfg = if sub.is_a?(String)
                  resolve_url_string(sub)
                elsif sub.is_a?(Hash)
                  apply_env_url(sub, name_str == "primary" ? env_override : nil)
                else
                  next
                end
                out << HashConfig.new(env_str, name_str, cfg)
              end
            else
              out << HashConfig.new(env_str, "primary", apply_env_url(bucket, env_override))
            end
          end
        end

        if url_hash.is_a?(Hash) && !url_hash.empty? && out.none? { |c| c.env_name == active_env }
          out << HashConfig.new(active_env, "primary", url_hash.dup)
        end
        out
      end

      def url_string?(val)
        val.is_a?(String) && (val.include?("://") || /\Asqlite3?:/i.match?(val))
      end

      def two_tier_bucket?(bucket)
        !bucket.empty? && bucket.values.all? { |v| v.is_a?(Hash) || url_string?(v) } &&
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
          merged.merge(resolved)
        elsif url_hash.is_a?(Hash)
          merged.merge(url_hash)
        else
          merged
        end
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
