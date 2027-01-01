# frozen_string_literal: true

# Not in the shared relation: only an app that sets kaminari's limits or calls one of these pays for reading them.
module ActiveRecord
  class Base
    def self.default_per_page
      Rails.application.default_per_page
    end

    def self.max_per_page
      nil
    end

    def self.max_pages
      nil
    end
  end

  class Relation
    alias_method :total_count_without_kaminari, :total_count

    def page(num = nil)
      size = @model.default_per_page
      most = @model.max_per_page
      size = most if !most.nil? && size > most
      n = num.to_s.to_i
      n = 1 if n < 1
      limit(size).offset!((n - 1) * size)
    end

    def per(num, max_per_page: nil)
      text = num.to_s
      most = max_per_page
      most = @page_max if most.nil?
      most = @model.max_per_page if most.nil?
      unless text.match?(/\A\d/)
        return unloaded_spawn.asked_per!(num.nil? ? @model.default_per_page : text.to_i)
      end
      n = text.to_i
      return limit(0).asked_per!(0) if n == 0
      size = n
      size = most if !most.nil? && n > most
      limit(size).offset!(pages_before * size).asked_per!(n)
    end

    def asked_per!(num)
      @page_per = num
      self
    end

    # Not `current_page - 1`: kaminari 1.2.2 counts a padding among the rows before the page here.
    def pages_before
      size = @limit
      return 0 if size.nil?
      raise ZeroDivisionError, "divided by 0" if size == 0
      skipped = @offset
      skipped.nil? ? 0 : skipped / size
    end

    def max_paginates_per(most)
      asked = @page_per
      asked = @model.default_per_page if asked.nil?
      unloaded_spawn.page_max!(most).per(asked)
    end

    def page_max!(most)
      @page_max = most
      self
    end

    def padding(num)
      skip = num.to_s.to_i
      raise ArgumentError, "padding must not be negative" if skip < 0
      before = @offset
      before = 0 if before.nil?
      offset(before + skip).page_padding!(skip)
    end

    def page_padding!(skip)
      @page_padding = skip
      self
    end

    def without_count
      unloaded_spawn.without_count!
    end

    def without_count!
      @page_countless = true
      self
    end

    def page_rows(rows, size)
      @page_has_next = rows.length > size
      rows.first(size)
    end

    def current_per_page
      @limit
    end

    def current_page
      size = @limit
      return 1 if size.nil?
      raise Kaminari::ZeroPerPageOperation, "Current page was incalculable. Perhaps you called .per(0)?" if size == 0
      skipped = @offset
      skipped = 0 if skipped.nil?
      padded = @page_padding
      skipped -= padded unless padded.nil?
      skipped = 0 if skipped < 0
      skipped / size + 1
    end

    def total_count
      if @page_countless
        raise "This scope is marked as a non-count paginable scope and can't be used in combination with `#paginate' or `#page_entries_info'. Use #link_to_next_page or #link_to_previous_page instead."
      end
      most = @model.max_pages
      size = @limit
      return total_count_without_kaminari if most.nil? || size.nil?
      cap = most * size
      # Not a LIMIT on a grouped count: an alias its HAVING names would be left out of the subquery.
      return [total_count_without_kaminari, cap].min unless @groups.empty?
      unscope_parts([:order, :offset]).limit(cap).count
    end

    def total_pages
      size = @limit
      return 1 if size.nil?
      raise Kaminari::ZeroPerPageOperation, "The number of total pages was incalculable. Perhaps you called .per(0)?" if size == 0
      counted = total_count
      padded = @page_padding
      counted -= padded unless padded.nil?
      counted = 0 if counted < 0
      pages = (counted + size - 1) / size
      most = @model.max_pages
      !most.nil? && most < pages ? most : pages
    end

    def last_page?
      if @page_countless
        loaded = loaded_records
        return !loaded.empty? && !@page_has_next
      end
      current_page == total_pages
    end

    def out_of_range?
      return loaded_records.empty? if @page_countless
      current_page > total_pages
    end
  end
end
