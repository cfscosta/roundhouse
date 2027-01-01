# frozen_string_literal: true

module Kaminari
  # Not countless.rb's alias: the overlay prepends a `load_records`, which an alias would name, and call itself through.
  module CountlessRows
    def load_records
      size = @limit
      return super if size.nil? || !@page_countless
      @limit = size + 1
      begin
        rows = super
      ensure
        @limit = size
      end
      page_rows(rows, size)
    end
  end
end
ActiveRecord::Relation.prepend(Kaminari::CountlessRows)
