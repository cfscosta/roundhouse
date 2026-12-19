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

    class << self
      alias_method :columns_uncached, :columns

      # The projection depends only on the alias (`"b"`, `"blob"`): built
      # once per alias, and frozen.
      def columns(alias_prefix)
        COLUMNS_BY_ALIAS[alias_prefix] ||= columns_uncached(alias_prefix).freeze
      end
    end

    # Rails' `has_many :attachments` on `ActiveStorage::Blob`: returns a
    # queryable collection over `active_storage_attachments WHERE blob_id = id`
    # so cleanup helpers (`blob.attachments.exists?`, `.count`, `.to_a`) work.
    def attachments
      BlobAttachmentsRelation.new(self)
    end
  end

  class BlobAttachmentsRelation
    include Enumerable

    def initialize(blob)
      @blob = blob
    end

    def exists?
      return false if @blob.id.nil? || @blob.id == 0
      rows = ActiveRecord.adapter.select_rows(
        "SELECT 1 AS one FROM active_storage_attachments WHERE blob_id = " +
        ActiveRecord.adapter.escape_value(@blob.id) + " LIMIT 1"
      )
      !rows.empty?
    end

    def count(*args, &block)
      return to_a.count(*args, &block) if block_given? || !args.empty?
      return 0 if @blob.id.nil? || @blob.id == 0
      rows = ActiveRecord.adapter.select_rows(
        "SELECT COUNT(*) AS c FROM active_storage_attachments WHERE blob_id = " +
        ActiveRecord.adapter.escape_value(@blob.id)
      )
      rows.empty? ? 0 : rows[0]["c"].to_i
    end
    alias size count
    alias length count

    def any?(*args, &block)
      return to_a.any?(*args, &block) if block_given? || !args.empty?
      exists?
    end

    def empty?
      !exists?
    end

    def none?(*args, &block)
      return to_a.none?(*args, &block) if block_given? || !args.empty?
      !exists?
    end

    def to_a
      return [] if @blob.id.nil? || @blob.id == 0
      rows = ActiveRecord.adapter.select_rows(
        "SELECT id FROM active_storage_attachments WHERE blob_id = " +
        ActiveRecord.adapter.escape_value(@blob.id) + " ORDER BY id"
      )
      rows.map { |row| ManyAttachment.new(row["id"].to_i, @blob) }
    end

    def each(&block)
      return to_a.each unless block_given?
      to_a.each(&block)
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
