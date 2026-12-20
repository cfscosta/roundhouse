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
    end
    def update(attrs)
      return true unless attrs.is_a?(Hash) && !attrs.empty?
      adapter = ActiveRecord.adapter
      assignments = []
      attrs.each do |k, v|
        col = k.to_s
        raise ArgumentError, "Unknown ActiveStorage::Blob column: #{col}" unless BLOB_COLUMNS.include?(col) && col != "id"
        db_val = if col == "metadata" && !v.is_a?(String)
          v.nil? ? "{}" : JSON.generate(v)
        else
          v
        end
        assignments << "#{adapter.quote_column_name(col)} = #{adapter.escape_value(db_val)}"
        case col
        when "key" then @key = db_val.to_s
        when "filename" then @filename = db_val.to_s
        when "content_type" then @content_type = db_val&.to_s
        when "byte_size" then @byte_size = db_val.to_i
        when "metadata" then @metadata = db_val.to_s
        when "checksum" then @checksum = db_val&.to_s
        end
      end
      return true if assignments.empty?
      sql = "UPDATE active_storage_blobs SET #{assignments.join(", ")} WHERE id = #{adapter.escape_value(@id)}"
      ActiveRecord::Base.connection.execute(sql)
      true
    end
    alias_method :update!, :update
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

module ActionText
  module Attachable
    # Rails' `ActionText::Attachable.from_attachable_sgid(sgid, options = {})`:
    # resolves a signed attachable SGID to its record (including
    # `ActiveStorage::Blob` and app models via `Attachable.locate`).
    def self.from_attachable_sgid(sgid, options = {})
      token = sgid.to_s
      return nil if token.empty?
      model_name = ActionText::SignedGlobalId.model_of(token)
      id = ActionText::SignedGlobalId.id_of(token)
      return nil if model_name.empty? || id == 0
      return ActiveStorage::Blob.find_by(id: id) if model_name == "ActiveStorage::Blob"
      located = ActionText::Attachable.locate(model_name, id)
      return located unless located.nil?
      klass = begin
        Object.const_get(model_name)
      rescue NameError
        nil
      end
      klass && klass.respond_to?(:find_by) ? klass.find_by(id: id) : nil
    end

    # Rails' `ActionText::Attachable.from_node(node)`: resolves an
    # `<action-text-attachment>` DOM node (Nokogiri or `ActionText::Node`) to
    # its attachable record, falling back to `Attachment#attachable`.
    def self.from_node(node)
      sgid = if node.respond_to?(:[])
        node["sgid"]
      elsif node.respond_to?(:attributes)
        attr = node.attributes["sgid"]
        attr.respond_to?(:value) ? attr.value : attr
      end
      if sgid && !sgid.to_s.empty?
        found = from_attachable_sgid(sgid.to_s)
        return found unless found.nil?
      end
      attrs = if node.respond_to?(:attributes) && node.attributes.is_a?(Hash)
        node.attributes.transform_values { |v| v.respond_to?(:value) ? v.value : v.to_s }
      else
        { "sgid" => sgid.to_s }
      end
      ActionText::Attachment.new(attrs).attachable
    end
  end
end
