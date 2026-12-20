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

    # Rails' `unscope(*args)`: accepts positional part symbols (`:order`,
    # `:where`, `:limit`, `:offset`, `:group`, `:having`, `:select`, `:distinct`,
    # `:joins`, `:includes`, `:preload`, `:eager_load`, `:from`, `:lock`, `:readonly`)
    # and/or `where: :col` / `where: [:a, :b]` hash forms.
    alias_method :rh_shared_unscope, :unscope

    def unscope(*parts, **kwargs)
      rel = unloaded_spawn
      parts.each do |part|
        if part.is_a?(Hash)
          part.each do |k, v|
            if k.to_sym == :where
              rel = rel.unscope!(where: v)
            else
              rel.send(:unscope_cruby_part!, k.to_sym)
            end
          end
        else
          rel.send(:unscope_cruby_part!, part.to_sym)
        end
      end
      kwargs.each do |k, v|
        if k.to_sym == :where
          rel = rel.unscope!(where: v)
        else
          rel.send(:unscope_cruby_part!, k.to_sym)
        end
      end
      rel
    end

    def unscope_cruby_part!(part)
      case part
      when :where, :order, :limit, :offset
        unscope_part!(part)
      when :group
        own_lists
        @groups = []
      when :having
        own_lists
        @havings = []
      when :select
        @select_sql = nil
      when :distinct
        @distinct = false
      when :joins
        own_lists
        @joins = []
      when :includes, :preload, :eager_load
        own_lists
        @includes = []
      when :from
        @from = nil
      when :lock, :readonly
        nil
      else
        raise ArgumentError, "Called unscope() with invalid unscoping argument ':#{part}'"
      end
      self
    end
    private :unscope_cruby_part!

    # Rails' grouped `sum` / `sum_integer`: when `group(...)` is present,
    # return `{ group_key => sum }` (or `{}` on `none`), matching `grouped_extreme`.
    alias_method :rh_shared_sum, :sum
    alias_method :rh_shared_sum_integer, :sum_integer

    def sum(*args, &block)
      return to_a.sum(*args, &block) if block
      return to_a.sum if args.empty?
      expr = args[0]
      if @groups.length > 0
        return {} if @null
        return grouped_sum(expr, false)
      end
      rh_shared_sum(expr)
    end

    def sum_integer(expr)
      if @groups.length > 0
        return {} if @null
        return grouped_sum(expr, true)
      end
      rh_shared_sum_integer(expr)
    end

    def grouped_sum(expr, integer_only)
      names = []
      selects = []
      @groups.each_with_index do |group, index|
        name = "__rh_group_#{index}"
        names << name
        selects << "#{group} AS #{name}"
      end
      expr_name = expr.to_s
      term = expr.is_a?(Symbol) ? aggregate_column(expr_name) : expr_name
      dist = @distinct && !(expr.is_a?(String) && expr_name.match?(/\bdistinct[\s(]/i)) ? "DISTINCT " : ""
      selects << "SUM(#{dist}#{term}) AS value"
      selects.unshift(@select_sql) if @havings.length > 0 && !@select_sql.nil?
      scoped = select(selects.join(", "))
      scoped.clear_ordering
      rows = ActiveRecord.adapter.select_rows(scoped.bound_sql)
      grouped = {}
      rows.each do |row|
        key_values = []
        names.each_with_index do |name, index|
          value = row[name]
          group = @groups[index]
          group_column = schema_group_column(group)
          key_values << (group_column.nil? ? value : cast_schema_value(value, group_column))
        end
        key = names.length == 1 ? key_values[0] : key_values
        raw_val = row["value"]
        grouped[key] = if integer_only
          raw_val.nil? ? 0 : raw_val.to_i
        elsif raw_val.nil?
          0
        elsif raw_val.is_a?(Integer)
          raw_val
        else
          raw_val.to_f
        end
      end
      grouped
    end
    private :grouped_sum

    # Rails' `ActiveRecord::Relation#first_or_create!(attributes = nil, &block)`.
    def first_or_create!(attributes = nil, &block)
      record = first
      return record unless record.nil?
      created = @model.new(scope_attributes.merge(attributes || {}))
      yield created if block_given?
      created.save!
      created
    end

    # Accept Rails' `batch_size:`, `start:`, `finish:`, `error_on_ignore:` keywords
    # alongside `order:` on CRuby, and return an Enumerator when no block is given.
    alias_method :rh_shared_find_each, :find_each

    def find_each(start: nil, finish: nil, batch_size: 1000, error_on_ignore: nil, order: :asc, &block)
      return enum_for(:find_each, start: start, finish: finish, batch_size: batch_size, error_on_ignore: error_on_ignore, order: order) unless block_given?
      rel = self
      pk = "#{@table}.#{@model.primary_key}"
      rel = rel.where("#{pk} >= ?", start) unless start.nil?
      rel = rel.where("#{pk} <= ?", finish) unless finish.nil?
      rel.send(:rh_shared_find_each, order: order, &block)
    end
  end

  class Base
    def self.find_each(start: nil, finish: nil, batch_size: 1000, error_on_ignore: nil, order: :asc, &block)
      all.find_each(start: start, finish: finish, batch_size: batch_size, error_on_ignore: error_on_ignore, order: order, &block)
    end
  end

  class Transaction
    # Rails 7.2's `current_transaction.joinable?`.
    def joinable?
      depth = Db._txn_depth
      depth > 0 && ActiveRecord::Base._txn_parent_joinable?(depth)
    end
  end

  class Connection
    ForeignKeyDefinition = Struct.new(:from_table, :to_table, :column, :primary_key, :on_delete, :on_update) unless const_defined?(:ForeignKeyDefinition)

    def tables
      select_rows("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name").map { |row| row[0].to_s }
    end

    def open_transactions
      Db._txn_depth
    end

    def current_transaction
      ActiveRecord::Base.current_transaction
    end

    def query_value(sql)
      select_value(sql)
    end

    def quote_table_name(name)
      "\"#{name.to_s.gsub('"', '""')}\""
    end

    def quote_column_name(name)
      "\"#{name.to_s.gsub('"', '""')}\""
    end

    def update(sql, name = nil, binds = [])
      exec_update(sql, name, binds)
    end

    def insert(sql, name = nil, _pk = nil, id_value = nil, _sequence_name = nil, binds = [])
      exec_update(sql, name, binds)
      id_value || select_value("SELECT last_insert_rowid()")
    end

    def foreign_keys(table)
      rows = select_rows("PRAGMA foreign_key_list(#{quote(table.to_s)})")
      rows.map do |row|
        on_del = normalize_fk_action(row[6])
        on_upd = normalize_fk_action(row[5])
        ForeignKeyDefinition.new(table.to_s, row[2].to_s, row[3].to_s, row[4].to_s, on_del, on_upd)
      end
    end

    def alter_table(_table_name, *_args, **_options)
      yield if block_given?
      nil
    end

    def add_reference(table, ref_name, type: :integer, foreign_key: false, index: true, null: true, polymorphic: false, **_options)
      if foreign_key && polymorphic
        raise ArgumentError, "Cannot add a foreign key on a polymorphic reference"
      end
      col_name = "#{ref_name}_id"
      sql_type = case type.to_sym
      when :string then "varchar"
      when :integer, :bigint then "integer"
      else type.to_s
      end
      sql = +"ALTER TABLE #{quote_table_name(table)} ADD COLUMN #{quote_column_name(col_name)} #{sql_type}"
      sql << " NOT NULL" if null == false
      if foreign_key
        fk_opts = foreign_key.is_a?(Hash) ? foreign_key : {}
        to_table = fk_opts[:to_table] || fk_opts["to_table"] || ActiveSupport::Inflector.pluralize(ref_name.to_s)
        pk = fk_opts[:primary_key] || fk_opts["primary_key"] || "id"
        on_delete = fk_action_sql(fk_opts[:on_delete] || fk_opts["on_delete"])
        on_update = fk_action_sql(fk_opts[:on_update] || fk_opts["on_update"])
        sql << " REFERENCES #{quote_table_name(to_table)} (#{quote_column_name(pk)})"
        sql << " ON DELETE #{on_delete}" if on_delete
        sql << " ON UPDATE #{on_update}" if on_update
        alter_table(table) {}
      end
      execute(sql)
      if polymorphic
        poly_sql = +"ALTER TABLE #{quote_table_name(table)} ADD COLUMN #{quote_column_name("#{ref_name}_type")} varchar"
        poly_sql << " NOT NULL" if null == false
        execute(poly_sql)
      end
      if index
        idx_cols = polymorphic ? ["#{ref_name}_type", col_name] : [col_name]
        idx_name = "index_#{table}_on_#{ref_name}"
        execute("CREATE INDEX IF NOT EXISTS #{quote_table_name(idx_name)} ON #{quote_table_name(table)} (#{idx_cols.map { |c| quote_column_name(c) }.join(", ")})")
      end
      nil
    end

    private

    def fk_action_sql(action)
      return nil if action.nil?
      case action.to_sym
      when :cascade then "CASCADE"
      when :nullify then "SET NULL"
      when :restrict then "RESTRICT"
      else raise ArgumentError, "Unsupported foreign key action: #{action.inspect}"
      end
    end

    def normalize_fk_action(action)
      case action.to_s.upcase
      when "CASCADE" then :cascade
      when "SET NULL" then :nullify
      when "RESTRICT" then :restrict
      else nil
      end
    end
  end

  # Rails' `ActiveRecord::Migration.suppress_messages` / `#suppress_messages`
  # (used by migration tests to silence DDL log output).
  class Migration
    def self.suppress_messages
      yield
    end

    def suppress_messages
      yield
    end
  end
end
