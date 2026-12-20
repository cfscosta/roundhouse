# frozen_string_literal: true
require "digest"
require "securerandom"

# Active Storage's per-load string work, on the CRuby/JRuby trees.
#
# `Blob.columns(alias)` built the same projection with a chain of String#+
# on every attachment load, and `BlobMetadata.int_field` walked a blob's
# metadata JSON one character at a time (a String per digit). Both run on
# every avatar and attachment the page touches. Shared runtime/ruby keeps
# the portable versions for the strict targets and Spinel.
module ActiveStorage
  class Service
    # Accept either an IO (matching Rails' `service.upload(key, io, checksum:)`)
    # or a raw String, and instrument `service_upload.active_storage` so tests
    # subscribing to ActiveStorage upload notifications see each stored key.
    def upload(key, io, checksum: nil, **_options)
      payload = { key: key, checksum: checksum, service: "Disk" }
      write_bytes = lambda do
        bytes = io.respond_to?(:read) ? io.read : io.to_s
        ensure_dir(root + "/" + key[0, 2].to_s + "/" + key[2, 2].to_s)
        File.binwrite(path_for(key), bytes)
      end
      if defined?(ActiveSupport::Notifications)
        ActiveSupport::Notifications.instrument("service_upload.active_storage", payload) { write_bytes.call }
      else
        write_bytes.call
      end
      nil
    end
  end

  class Blob
    COLUMNS_BY_ALIAS = {} # rubocop:disable Style/MutableConstant -- a memo, filled once per alias

    BLOB_COLUMNS = %w[id key filename content_type metadata service_name byte_size checksum created_at].freeze

    class << self
      alias_method :columns_uncached, :columns

      # Memoize the disk service instance on CRuby so `ActiveStorage::Blob.service.stub(...)`
      # intercepts uploads through the same object returned to callers.
      def service
        @service ||= Service.new
      end

      # The projection depends only on the alias (`"b"`, `"blob"`): built
      # once per alias, and frozen.
      def columns(alias_prefix)
        COLUMNS_BY_ALIAS[alias_prefix] ||= columns_uncached(alias_prefix).freeze
      end

      # Pass a StringIO and `checksum:` to `service.upload` on CRuby so Rails
      # service stubs (`service.stub(:upload, ->(key, io, **) { io.read })`)
      # and `service_upload.active_storage` subscribers match Rails.
      def create_and_upload!(data = nil, filename = nil, content_type = nil, io: nil, **kwargs)
        source = io.nil? ? data : io
        fname = (kwargs[:filename] || filename).to_s
        ctype = kwargs[:content_type] || content_type
        ctype = ActiveStorage.content_type_for_filename(fname) if ctype.nil?
        bytes = source.respond_to?(:read) ? source.read : source.to_s
        key = generate_key(fname, bytes.bytesize)
        key = SecureRandom.base36(28) if service.exist?(key)
        dims = ImageAnalyzer.dimensions(bytes, ctype.to_s)
        metadata = BlobMetadata.new(dims[0], dims[1])
        checksum = Digest::MD5.base64digest(bytes)
        existed_before = service.exist?(key)
        service.upload(key, StringIO.new(bytes), checksum: checksum)
        begin
          id = ActiveRecord.adapter.insert("active_storage_blobs", {
            "key" => key,
            "filename" => fname,
            "content_type" => ctype.to_s,
            "metadata" => metadata.to_json,
            "service_name" => "local",
            "byte_size" => bytes.bytesize,
            "checksum" => checksum,
            "created_at" => ActiveSupport.db_now,
          })
        rescue StandardError
          unless existed_before
            begin
              service.delete(key)
            rescue StandardError
              nil
            end
          end
          raise
        end
        Blob.new(id, key, fname, ctype.to_s, bytes.bytesize, metadata, checksum)
      end

      # ActiveRecord-compatible `Blob.find_by(id: ...)` / `find_by(key: ...)`
      # used by `belongs_to :blob, class_name: "ActiveStorage::Blob"` and
      # direct lookups on CRuby.
      def find_by(conditions = nil, *args, **kwargs)
        adapter = ActiveRecord.adapter
        sql = +"SELECT #{columns("b")} FROM active_storage_blobs b"
        if conditions.is_a?(String)
          idx = 0
          clause = conditions.gsub("?") do
            val = args[idx]
            idx += 1
            adapter.escape_value(val)
          end
          sql << " WHERE #{clause}" unless clause.empty?
        else
          conds = conditions.is_a?(Hash) ? conditions.merge(kwargs) : kwargs
          unless conds.empty?
            clauses = []
            conds.each do |k, v|
              col = k.to_s
              raise ArgumentError, "Unknown ActiveStorage::Blob column: #{col}" unless BLOB_COLUMNS.include?(col)
              if v.nil?
                clauses << "b.#{col} IS NULL"
              elsif v.is_a?(Array)
                return nil if v.empty?
                escaped = v.map { |item| adapter.escape_value(item) }.join(", ")
                clauses << "b.#{col} IN (#{escaped})"
              else
                clauses << "b.#{col} = #{adapter.escape_value(v)}"
              end
            end
            sql << " WHERE " << clauses.join(" AND ")
          end
        end
        sql << " LIMIT 1"
        rows = adapter.select_rows(sql)
        rows.empty? ? nil : from_row(rows[0])
      end
    end
  end

  class BlobMetadata
    INT_FIELD_PATTERNS = {} # rubocop:disable Style/MutableConstant -- a memo, filled once per name

    # The digits right after `"name":`, as the shared walker reads them
    # (0 when the field is absent or not a number).
    def self.int_field(json, name)
      pattern = (INT_FIELD_PATTERNS[name] ||= /"#{Regexp.escape(name)}":(\d+)/)
      m = pattern.match(json)
      m.nil? ? 0 : m[1].to_i
    end
  end

  # Full Enumerable & block/enumerator parity on CRuby for `has_many_attached`
  # and `<attr>_attachments` proxies (e.g. `ActionText::RichText#embeds_attachments`).
  class AttachedMany
    include Enumerable
    # Not the shared runtime's loops on CRuby: Enumerable's keep the blockless Enumerator and `find`'s fallback.
    remove_method :select, :reject, :find, :filter_map

    def each(&block)
      return attachments.each unless block_given?
      attachments.each(&block)
    end

    def map(&block)
      return attachments.map unless block_given?
      attachments.map(&block)
    end

    def any?(*args, &block)
      attachments.any?(*args, &block)
    end

    def count(*args, &block)
      attachments.count(*args, &block)
    end
  end
end
