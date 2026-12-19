# frozen_string_literal: true

# Active Storage's per-load string work, on the CRuby/JRuby trees.
#
# `Blob.columns(alias)` built the same projection with a chain of String#+
# on every attachment load, and `BlobMetadata.int_field` walked a blob's
# metadata JSON one character at a time (a String per digit). Both run on
# every avatar and attachment the page touches. Shared runtime/ruby keeps
# the portable versions for the strict targets and Spinel.
module ActiveStorage
  class Blob
    COLUMNS_BY_ALIAS = {} # rubocop:disable Style/MutableConstant -- a memo, filled once per alias

    BLOB_COLUMNS = %w[id key filename content_type metadata service_name byte_size checksum created_at].freeze

    class << self
      alias_method :columns_uncached, :columns

      # The projection depends only on the alias (`"b"`, `"blob"`): built
      # once per alias, and frozen.
      def columns(alias_prefix)
        COLUMNS_BY_ALIAS[alias_prefix] ||= columns_uncached(alias_prefix).freeze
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

      # CRuby override of `Blob.from_io_hash` supporting `metadata:` and
      # `identify:` options in addition to `io:`, `filename:`, and `content_type:`.
      def from_io_hash(value)
        value.each_key do |key|
          name = key.to_s
          return nil unless name == "io" || name == "filename" || name == "content_type" || name == "metadata" || name == "identify"
        end
        io = value[:io]
        io = value["io"] if io.nil?
        raw_name = value[:filename]
        raw_name = value["filename"] if raw_name.nil?
        return nil if io.nil? || raw_name.nil?
        filename = raw_name.to_s
        raw_type = value[:content_type]
        raw_type = value["content_type"] if raw_type.nil?
        content_type = raw_type.nil? ? ActiveStorage.content_type_for_filename(filename) : raw_type.to_s
        data = io.is_a?(String) ? io : io.read.to_s
        blob = Blob.create_and_upload!(data, filename, content_type)
        raw_meta = value[:metadata]
        raw_meta = value["metadata"] if raw_meta.nil?
        if raw_meta.is_a?(Hash) && !raw_meta.empty?
          merged = blob.metadata.to_h
          raw_meta.each { |k, v| merged[k.to_s] = v }
          meta = BlobMetadata.from_hash(merged)
          ActiveRecord.adapter.update("active_storage_blobs", blob.id, { "metadata" => meta.to_json })
          blob.instance_variable_set(:@metadata, meta)
        end
        blob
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

    def self.from_hash(hash)
      h = {}
      (hash || {}).each { |k, v| h[k.to_s] = v }
      w = h["width"].to_i
      ht = h["height"].to_i
      meta = new(w, ht)
      meta.instance_variable_set(:@extra, h)
      meta
    end

    def self.parse(json)
      return new(0, 0) if json.nil? || json.empty?
      parsed = JSON.parse(json)
      return from_hash(parsed) if parsed.is_a?(Hash)
      new(int_field(json, "width"), int_field(json, "height"))
    rescue JSON::ParserError
      new(int_field(json, "width"), int_field(json, "height"))
    end

    alias_method :rh_shared_bracket, :[]
    alias_method :rh_shared_to_json, :to_json

    def [](key)
      k = key.to_s
      if defined?(@extra) && @extra
        return @extra[k]
      end
      return true if k == "analyzed" || k == "identified"
      rh_shared_bracket(key.to_sym)
    end

    def []=(key, value)
      @extra ||= to_h
      k = key.to_s
      @extra[k] = value
      @width = value.to_i if k == "width"
      @height = value.to_i if k == "height"
      value
    end

    def key?(key)
      to_h.key?(key.to_s)
    end

    def to_h
      if defined?(@extra) && @extra
        @extra.dup
      else
        h = { "identified" => true, "analyzed" => true }
        h["width"] = @width if @width && @width != 0
        h["height"] = @height if @height && @height != 0
        h
      end
    end

    def to_json(*args)
      if defined?(@extra) && @extra
        JSON.generate(@extra)
      else
        rh_shared_to_json
      end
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

module ActionText
  module Attachable
    LOCATOR_NAME = "attachable" unless const_defined?(:LOCATOR_NAME)
  end
end

# Rails' `SignedGlobalID.parse(sgid, for: ...)` and `#find` on CRuby.
class SignedGlobalID
  attr_reader :model_name, :model_id

  def initialize(model_name, model_id)
    @model_name = model_name
    @model_id = model_id
  end

  def self.parse(sgid, **opts)
    return nil if sgid.nil? || sgid.to_s.empty?
    purpose = opts[:for]
    if defined?(GlobalID::Locator) && GlobalID::Locator.respond_to?(:parts_from_signed)
      parts = GlobalID::Locator.parts_from_signed(sgid.to_s, purpose)
      return new(parts[1], GlobalID::Locator.cast_id(parts[2])) unless parts.nil?
    end
    if (purpose.nil? || purpose.to_s == ActionText::Attachable::LOCATOR_NAME) &&
        defined?(ActionText::SignedGlobalId)
      model_name = ActionText::SignedGlobalId.model_of(sgid.to_s)
      unless model_name.nil? || model_name.empty?
        id = ActionText::SignedGlobalId.id_of(sgid.to_s)
        return new(model_name, id) if id && id != 0
      end
    end
    nil
  end

  def find
    return ActiveStorage::Blob.find_by(id: @model_id) if @model_name == "ActiveStorage::Blob"
    if defined?(ActionText::Attachable) && ActionText::Attachable.respond_to?(:locate)
      located = ActionText::Attachable.locate(@model_name, @model_id)
      return located unless located.nil?
    end
    klass = Object.const_get(@model_name)
    klass.respond_to?(:find_by) ? klass.find_by(id: @model_id) : klass.find(@model_id)
  rescue NameError, ActiveRecord::RecordNotFound
    nil
  end
end
