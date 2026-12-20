# frozen_string_literal: true
# CRuby-only ActiveRecord::Relation extensions: enumerable terminals,
# record-valued IN lists, and `order_values` as the Arel orderings that
# live beside them on this overlay (`arel_predicates.rb`).
#
# Lives on the CRuby overlay, not shared runtime/ruby/active_record/
# relation.rb: the IN-list coercion dispatches on
# is_a?(ActiveRecord::Base) — exactly the shape the typed shared
# runtime refuses (see the monomorphic-API rule). When lobsters comes
# up on another target, that target grows its own variant.
# (`Relation#+` lived here too until it moved to the shared runtime.)
module ActiveRecord
  class Relation
    # Enumerable terminal Rails relations answer via to_a delegation;
    # lobsters' Comment.arrange_for_user groups its ordered relation by
    # parent id.
    def group_by(&block)
      to_a.group_by(&block)
    end

    # query_methods.rb `order_values`: each `order` argument as Rails'
    # `preprocess_order_args` keeps it. A Symbol or a Hash key is the
    # Ascending/Descending of the column's attribute, a node is the node,
    # a String the String as written. The relation keeps rendered SQL
    # (`@orders`), so the terms an `order` call rendered remember what it
    # was given, keyed by the very String it pushed: a term rebuilt from
    # SQL (`reverse_order`'s) answers its SQL.
    def order_values
      known = @order_nodes || {}
      @orders.flat_map { |term| known[term] || [term] }
    end

    alias_method :order_term_sql, :order_term

    # The ordering's SQL, as before, and what Rails holds for it. A fresh
    # Hash each time: a spawned relation shares the receiver's ivars.
    def order_term(part)
      sql = order_term_sql(part)
      known = {}.compare_by_identity
      known.update(@order_nodes) unless @order_nodes.nil?
      known[sql] = order_nodes(part)
      @order_nodes = known
      sql
    end

    alias_method :order_parts_sql!, :order_parts!

    # Rails flattens `order` / `reorder` arguments, so a list read back
    # from `order_values` orders a relation again.
    def order_parts!(parts)
      order_parts_sql!(parts.flatten)
    end

    alias_method :copy_query_state_sql_to, :copy_query_state_to

    # A relation built from a scope (`Model.all` under `scoping`) is
    # Rails' clone of it, orderings included: the nodes go with the SQL
    # terms they describe. Shared, as `order_term` replaces the Hash
    # rather than writing into it.
    def copy_query_state_to(target)
      copy_query_state_sql_to(target)
      target.take_order_nodes(@order_nodes)
    end

    def take_order_nodes(nodes)
      @order_nodes = nodes
      self
    end

    private

    def order_nodes(part)
      if part.is_a?(Symbol)
        [order_attribute(part).asc]
      elsif part.is_a?(Hash)
        part.flat_map do |column, direction|
          if direction.is_a?(Hash)
            direction.map { |field, dir| order_node(Arel::Table.new(column.to_s).attribute(field.to_s), dir) }
          else
            [order_node(order_attribute(column), direction)]
          end
        end
      else
        [part]
      end
    end

    # `order_column`: the model's column, or a named table's
    # (`order("stories.id": :desc)`).
    def order_attribute(column)
      table, _, name = column.to_s.rpartition(".")
      table.empty? ? @model.arel_table.attribute(name) : Arel::Table.new(table).attribute(name)
    end

    def order_node(attribute, direction)
      direction.to_s.downcase == "desc" ? attribute.desc : attribute.asc
    end

    # Rails casts an ActiveRecord object used as a condition value to its
    # id (`where(story_id: [<Story rows>, 7])` → `IN (3, 5, 7)`). The
    # shared escape_list feeds values straight to the adapter, which only
    # knows scalars — so the record→id cast happens here, on the overlay.
    def escape_list(vals, separator = ", ")
      out = []
      vals.each do |v|
        v = v._primary_key_value if v.is_a?(ActiveRecord::Base)
        out << ActiveRecord.adapter.escape_value(v)
      end
      out.join(separator)
    end

    # Public, as the shared method it replaces is.
    public

    # Rails' HomogeneousIn of plain Integers. When every value is an Integer
    # inside the column's limit (4 bytes, or 8 for any other limit), the
    # shared walk keeps each as given: the list is written from them
    # directly, without an IntegerKeyCast and two Arrays per call. A preload
    # writes one such list per association (40 ids on a Campfire page).
    # Anything else (nil, a Range, a String, a Float, a value out of range,
    # an empty list) takes the shared walk.
    alias_method :rh_shared_integer_list_predicate, :integer_list_predicate

    def integer_list_predicate(qcol, vals, limit)
      unless vals.empty?
        max = limit == 4 ? 2147483647 : 9223372036854775807
        min = -max - 1
        return "#{qcol} IN (#{escape_list(vals)})" if vals.all? { |x| x.instance_of?(Integer) && x >= min && x <= max }
      end
      rh_shared_integer_list_predicate(qcol, vals, limit)
    end

    # Rails' `QueryMethods#select`: with a block and no column specs, delegates
    # to `Enumerable#select` over the loaded records (`rel.select { |r| ... }`);
    # otherwise delegates to the SQL projection in the shared Relation.
    alias_method :rh_shared_select, :select

    def select(*specs, &block)
      return to_a.select(&block) if block && specs.empty?
      rh_shared_select(*specs)
    end

    # Rails' `Calculations#pluck`: decode table-qualified column specs such as
    # `"columns.work"` or `"\"columns\".\"work\""` through the owning table's
    # model (`Column.decode_plucked(:work, raw)`) so SQLite boolean/temporal/JSON
    # columns from joined tables return typed Ruby values (`true`/`false`, etc.)
    # rather than raw `1`/`0` integers.
    QUALIFIED_COLUMN_RE = /\A[a-zA-Z_][a-zA-Z0-9_]*\.[a-zA-Z_][a-zA-Z0-9_]*\z/.freeze

    alias_method :rh_shared_pluck, :pluck

    def pluck(*cols)
      return [] if @null
      return pluck_sql(cols) if cols.any? { |col| col.is_a?(Arel::Nodes::SqlLiteral) }
      columns = cols.length == 0 ? @model.schema_columns : cols
      projections = []
      columns.each_with_index do |col, index|
        projections << "#{pluck_column_sql(col)} AS v#{index}"
      end
      prior = @select_sql
      begin
        @select_sql = projections.join(", ")
        rows = ActiveRecord.adapter.select_rows(bound_sql)
      ensure
        @select_sql = prior
      end
      decoders = columns.map { |col| _cruby_pluck_decoder(col) }
      if columns.length == 1
        target_model, target_col = decoders[0]
        return rows.map { |row| _cruby_decode_plucked_value(target_model, target_col, row["v0"]) }
      end
      rows.map do |row|
        values = Array.new(columns.length)
        i = 0
        while i < columns.length
          target_model, target_col = decoders[i]
          values[i] = _cruby_decode_plucked_value(target_model, target_col, row["v#{i}"])
          i += 1
        end
        values
      end
    end

    # Emit `instantiation.active_record` for explicit-`select` relations too
    # (the default `@select_sql.nil?` path fires via `_hydrate_all`).
    alias_method :rh_shared_load_records, :load_records

    def load_records
      records = rh_shared_load_records
      if !@select_sql.nil? && records.is_a?(Array) && !records.empty? &&
         defined?(ActiveSupport::Notifications) &&
         ActiveSupport::Notifications.respond_to?(:listening?) &&
         ActiveSupport::Notifications.listening?("instantiation.active_record")
        ActiveSupport::Notifications.instrument(
          "instantiation.active_record",
          record_count: records.length,
          class_name: @model.name
        )
      end
      records
    end

    private

    def _cruby_pluck_decoder(col)
      if col.is_a?(String) && col.include?(".")
        cleaned = col.delete('"').delete("`").strip
        if QUALIFIED_COLUMN_RE.match?(cleaned)
          table, attr = cleaned.split(".", 2)
          attr_sym = attr.to_sym
          if table == @model.table_name.to_s
            return [@model, attr_sym]
          elsif ActiveRecord::Base.respond_to?(:_cruby_models_for_table)
            candidates = ActiveRecord::Base._cruby_models_for_table(table)
            target = candidates.find { |m| m.respond_to?(:schema_columns) && m.schema_columns.include?(attr_sym) } || candidates.first
            return [target, attr_sym] if target
          end
        end
      end
      [@model, col.respond_to?(:to_sym) ? col.to_sym : col]
    end

    def _cruby_column_type(target_model, table_name, attr_sym)
      if target_model.respond_to?(:schema_boolean_columns)
        return :boolean if target_model.schema_boolean_columns.include?(attr_sym)
        return :datetime if target_model.respond_to?(:schema_time_columns) && target_model.schema_time_columns.include?(attr_sym)
        return :date if target_model.respond_to?(:schema_date_columns) && target_model.schema_date_columns.include?(attr_sym)
        return :decimal if target_model.respond_to?(:schema_decimal_columns) && target_model.schema_decimal_columns.include?(attr_sym)
        return nil
      end
      return nil unless defined?(ActiveRecord::Connection) && ActiveRecord::Connection.respond_to?(:shared)
      t = table_name.to_s
      return nil if t.empty?
      cache = (Thread.current[:__rh_pluck_schema_types] ||= {})
      cols = cache[t]
      if cols.nil?
        prev_suppressed = Thread.current[:active_support_publishing_sql]
        Thread.current[:active_support_publishing_sql] = true
        begin
          raw_cols = ActiveRecord::Connection.shared.schema_cache.columns_hash(t)
          cols = {}
          raw_cols.each { |name, col_obj| cols[name.to_sym] = col_obj.type }
          cache[t] = cols unless cols.empty?
        rescue StandardError
          cols = {}
        ensure
          Thread.current[:active_support_publishing_sql] = prev_suppressed
        end
      end
      cols[attr_sym]
    end

    def _cruby_decode_plucked_value(target_model, attr_sym, raw)
      val = target_model.decode_plucked(attr_sym, raw)
      return nil if val.nil?
      return val unless attr_sym.is_a?(Symbol)
      table_name = target_model.respond_to?(:table_name) ? target_model.table_name : nil
      col_type = _cruby_column_type(target_model, table_name, attr_sym)
      case col_type
      when :boolean
        return val if val == true || val == false
        return val != 0 if val.is_a?(Integer)
        s = val.to_s.downcase
        return false if s == "0" || s == "f" || s == "false" || s.empty?
        true
      when :datetime
        val.is_a?(String) ? ActiveSupport.present_db(ActiveSupport.parse_db_time(val)) : val
      when :date
        if val.is_a?(String) && defined?(Date)
          begin
            Date.iso8601(val[0, 10])
          rescue ArgumentError
            val
          end
        else
          val
        end
      when :decimal
        defined?(BigDecimal) && !val.is_a?(BigDecimal) ? BigDecimal(val.to_s) : val
      else
        val
      end
    end
  end
end
