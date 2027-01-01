# frozen_string_literal: true

module ActiveRecord
  class Relation
    alias_method :load_records_without_kaminari, :load_records

    def load_records
      size = @limit
      return load_records_without_kaminari if size.nil? || !@page_countless
      @limit = size + 1
      begin
        rows = load_records_without_kaminari
      ensure
        @limit = size
      end
      page_rows(rows, size)
    end
  end
end
