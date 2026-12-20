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

    # Rails' `Calculations#pluck` with arbitrary `Arel::Nodes::Node` expressions
    # (e.g. `Arel::Nodes::NamedFunction.new("LOWER", [...])`, `Arel::Attribute`).
    # Convert non-`SqlLiteral` nodes to `SqlLiteral` so shared `pluck_sql` can
    # project them without rejecting `NamedFunction` in `sql_ident`.
    alias_method :rh_shared_pluck, :pluck

    def pluck(*cols)
      if cols.any? { |c| c.is_a?(Arel::Nodes::Node) && !c.is_a?(Arel::Nodes::SqlLiteral) }
        mapped = cols.map do |c|
          if c.is_a?(Arel::Nodes::Node) && !c.is_a?(Arel::Nodes::SqlLiteral)
            Arel::Nodes::SqlLiteral.new(c.respond_to?(:to_sql) ? c.to_sql : c.to_s)
          else
            c
          end
        end
        return pluck_sql(mapped)
      end
      rh_shared_pluck(*cols)
    end

    # Expand polymorphic (`where(item: record)`) and belongs_to association
    # (`where(board: @board)`) Hash conditions in both `where_args!` (so
    # `merge_seedable_scope` seeds the expanded FK columns) and `add_condition`
    # (so `where.not(item: record)` expands too).
    alias_method :rh_shared_where_args!, :where_args!
    alias_method :rh_shared_add_condition, :add_condition

    def where_args!(condition, args)
      if condition.is_a?(Hash) && !condition.empty?
        return rh_shared_where_args!(_expand_association_conditions(condition), args)
      end
      rh_shared_where_args!(condition, args)
    end

    def add_condition(condition, args, negated)
      if condition.is_a?(Hash) && !condition.empty?
        return rh_shared_add_condition(_expand_association_conditions(condition), args, negated)
      end
      rh_shared_add_condition(condition, args, negated)
    end

    # Quote-aware named-bind substitution for both Symbol and String keys,
    # skipping single- and double-quoted SQL literals (with doubled-quote
    # escapes) and `::` casts so `:name` inside SQL strings is never rewritten.
    def substitute_named_binds(sql, binds)
      out = +""
      i = 0
      n = sql.length
      while i < n
        ch = sql[i]
        if ch == "'" || ch == "\""
          quote = ch
          out << ch
          i += 1
          while i < n
            c = sql[i]
            out << c
            i += 1
            if c == quote
              if i < n && sql[i] == quote
                out << sql[i]
                i += 1
              else
                break
              end
            end
          end
        elsif ch == ":"
          if i + 1 < n && sql[i + 1] == ":"
            out << "::"
            i += 2
          elsif (i == 0 || sql[i - 1] != ":") && i + 1 < n && named_bind_start?(sql[i + 1])
            j = i + 1
            j += 1 while j < n && named_bind_char?(sql[j])
            name = sql[i + 1, j - i - 1]
            key_sym = name.to_sym
            if binds.key?(key_sym)
              out << ActiveRecord::Base._escape_sql_bind(binds[key_sym])
              i = j
            elsif binds.key?(name)
              out << ActiveRecord::Base._escape_sql_bind(binds[name])
              i = j
            else
              out << ch
              i += 1
            end
          else
            out << ch
            i += 1
          end
        else
          out << ch
          i += 1
        end
      end
      out
    end

    alias_method :rh_shared_find_by, :find_by

    def find_by(conditions = nil, *args, **kwargs)
      if conditions.is_a?(String) || conditions.is_a?(Array)
        return where(conditions, *args).limit(1).first
      end
      if conditions.nil? && !kwargs.empty?
        return where(kwargs).limit(1).first
      end
      if conditions.is_a?(Hash)
        conds = kwargs.empty? ? conditions : conditions.merge(kwargs)
        return where(conds).limit(1).first
      end
      rh_shared_find_by(conditions)
    end

    def find_by!(conditions = nil, *args, **kwargs)
      result = find_by(conditions, *args, **kwargs)
      raise RecordNotFound.new("Couldn't find #{@model.name}", @model.name, @model.primary_key) if result.nil?
      result
    end

    def first_or_initialize(attrs = nil, &block)
      found = first
      return found unless found.nil?
      merged = scope_attributes
      merged = merged.merge(attrs) if attrs.is_a?(Hash)
      rec = @model.new(merged)
      yield(rec) if block_given?
      rec
    end

    def extending(*modules, &block)
      rel = spawn
      modules.flatten.each { |m| rel.extend(m) }
      rel.extend(Module.new(&block)) if block_given?
      rel
    end

    private

    def _expand_association_conditions(hash)
      cols = @model.schema_columns
      changed = false
      out = {}
      hash.each do |k, v|
        ksym = k.to_sym
        if !cols.include?(ksym) && !v.is_a?(Hash)
          type_col = :"#{ksym}_type"
          id_col = :"#{ksym}_id"
          if cols.include?(type_col) && cols.include?(id_col)
            changed = true
            if v.is_a?(ActiveRecord::Base)
              out[type_col] = v.class.name
              out[id_col] = v._primary_key_value
            elsif v.nil?
              out[type_col] = nil
              out[id_col] = nil
            elsif v.is_a?(Array) && !v.empty? && v.all? { |item| item.is_a?(ActiveRecord::Base) }
              types = v.map { |item| item.class.name }.uniq
              if types.length == 1
                out[type_col] = types[0]
                out[id_col] = v.map(&:_primary_key_value)
              else
                out[k] = v
                changed = false
              end
            else
              out[k] = v
            end
          elsif cols.include?(id_col)
            changed = true
            if v.is_a?(ActiveRecord::Base)
              out[id_col] = v._primary_key_value
            elsif v.is_a?(Array)
              out[id_col] = v.map { |item| item.is_a?(ActiveRecord::Base) ? item._primary_key_value : item }
            else
              out[id_col] = v
            end
          else
            out[k] = v
          end
        else
          out[k] = v
        end
      end
      changed ? out : hash
    end
  end
end
