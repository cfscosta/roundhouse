# frozen_string_literal: true
require "securerandom"
# CRuby-only runtime support for Rails migrations (`ActiveRecord::Migration[version]`),
# SQLite DDL helpers on `ActiveRecord::Connection`, `ActiveRecord::Base#values_at`,
# and ad-hoc migration model subclasses (`class MigrationX < ActiveRecord::Base;
# self.table_name = "xs"; end`) backed dynamically by `PRAGMA table_info`.
module ActiveRecord
  class IrreversibleMigration < StandardError; end unless const_defined?(:IrreversibleMigration)

  class Connection
    NO_DEFAULT = Object.new.freeze
    IndexDefinition = Struct.new(:table, :name, :unique, :columns, :where, :orders, :using) unless const_defined?(:IndexDefinition)
    CheckConstraintDefinition = Struct.new(:table_name, :expression, :options) do
      def name
        options && options[:name]
      end
    end unless const_defined?(:CheckConstraintDefinition)

    def self.quote_identifier(name)
      "\"#{name.to_s.gsub('"', '""')}\""
    end

    def self.sqlite_type_sql(type)
      case type.to_sym
      when :string then "varchar"
      when :text then "text"
      when :integer then "integer"
      when :bigint then "bigint"
      when :float then "float"
      when :decimal then "decimal"
      when :boolean then "boolean"
      when :datetime, :timestamp then "datetime"
      when :date then "date"
      when :time then "time"
      when :json, :jsonb then "json"
      when :binary then "blob"
      else type.to_s
      end
    end

    def table_exists?(name)
      data_source_exists?(name)
    end

    def column_names(table)
      select_rows("PRAGMA table_info(#{quote(table.to_s)})").map { |row| row[1].to_s }
    end

    def columns(table)
      table_str = table.to_s
      schema_types = schema_column_types_for_table(table_str)
      select_rows("PRAGMA table_info(#{quote(table_str)})").map do |row|
        col_name = row[1].to_s
        sql_type = row[2].to_s
        if sql_type.empty? || sql_type.casecmp?("TEXT")
          sym_type = schema_types[col_name.to_sym]
          sql_type = Connection.sqlite_type_sql(sym_type) if sym_type && sym_type != :text
        end
        ActiveRecord::Column.new(col_name, sql_type, row[3].to_i == 0)
      end
    end

    def indexes(table)
      table_str = table.to_s
      ddl_by_name = {}
      select_rows("SELECT name, sql FROM sqlite_master WHERE type = 'index' AND tbl_name = #{quote(table_str)} AND sql IS NOT NULL").each do |row|
        ddl_by_name[row[0].to_s] = row[1].to_s
      end
      select_rows("PRAGMA index_list(#{quote(table_str)})").filter_map do |row|
        idx_name = row[1].to_s
        next if idx_name.start_with?("sqlite_autoindex_")
        unique = row[2].to_i != 0
        cols = select_rows("PRAGMA index_info(#{quote(idx_name)})")
                 .sort_by { |info| info[0].to_i }
                 .filter_map { |info| info[2]&.to_s }
        ddl = ddl_by_name[idx_name].to_s
        where_clause = nil
        if (m = ddl.match(/\bWHERE\s+(.+)\z/im))
          where_clause = m[1].strip
        end
        IndexDefinition.new(table_str, idx_name, unique, cols, where_clause, {}, nil)
      end
    end

    def check_constraints(table)
      table_str = table.to_s
      ddl = select_value("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = #{quote(table_str)}").to_s
      return [] if ddl.empty?
      extract_check_constraints_from_ddl(table_str, ddl)
    end

    def add_check_constraint(table, expression, name: nil, **_options)
      table_str = table.to_s
      clause = name ? "CONSTRAINT #{Connection.quote_identifier(name)} CHECK (#{expression})" : "CHECK (#{expression})"
      rebuild_sqlite_table_for_constraint(table_str) do |ddl|
        close_idx = ddl.rindex(")")
        raise ArgumentError, "Cannot parse CREATE TABLE SQL for #{table_str}" if close_idx.nil?
        "#{ddl[0...close_idx]}, #{clause}#{ddl[close_idx..]}"
      end
    end

    def remove_check_constraint(table, expression = nil, name: nil, **_options)
      table_str = table.to_s
      rebuild_sqlite_table_for_constraint(table_str) do |ddl|
        remove_check_constraint_from_ddl(ddl, expression: expression, name: name)
      end
    end

    def add_column(table, column, type, default: NO_DEFAULT, null: true, limit: nil, precision: nil, scale: nil, **_options)
      sql = +"ALTER TABLE #{Connection.quote_identifier(table)} ADD COLUMN #{Connection.quote_identifier(column)} #{Connection.sqlite_type_sql(type)}"
      unless default.equal?(NO_DEFAULT)
        sql << " DEFAULT " << quote_default_for_ddl(default, type)
      end
      sql << " NOT NULL" if null == false
      execute_ddl_in_slot(sql)
    end

    def remove_column(table, column, _type = nil, **_options)
      col_name = column.to_s
      select_rows("PRAGMA index_list(#{quote(table.to_s)})").each do |idx|
        idx_name = idx[1].to_s
        origin = idx[3].to_s
        next if origin == "pk" || origin == "u"
        cols = select_rows("PRAGMA index_info(#{quote(idx_name)})").map { |info| info[2].to_s }
        if cols.include?(col_name)
          execute_ddl_in_slot("DROP INDEX IF EXISTS #{Connection.quote_identifier(idx_name)}")
        end
      end
      execute_ddl_in_slot("ALTER TABLE #{Connection.quote_identifier(table)} DROP COLUMN #{Connection.quote_identifier(column)}")
    end

    def rename_column(table, old_name, new_name)
      execute_ddl_in_slot("ALTER TABLE #{Connection.quote_identifier(table)} RENAME COLUMN #{Connection.quote_identifier(old_name)} TO #{Connection.quote_identifier(new_name)}")
    end

    def add_index(table, columns, name: nil, unique: false, where: nil, if_not_exists: false, **_options)
      cols = Array(columns).map(&:to_s)
      idx_name = (name || "index_#{table}_on_#{cols.join("_and_")}").to_s
      sql = +"CREATE "
      sql << "UNIQUE " if unique
      sql << "INDEX "
      sql << "IF NOT EXISTS " if if_not_exists
      sql << "#{Connection.quote_identifier(idx_name)} ON #{Connection.quote_identifier(table)} ("
      sql << cols.map { |c| Connection.quote_identifier(c) }.join(", ")
      sql << ")"
      sql << " WHERE #{where}" if where
      execute_ddl_in_slot(sql)
    end

    def remove_index(table, column = nil, name: nil, if_exists: false, **_options)
      idx_name = if name
        name.to_s
      elsif column
        cols = Array(column).map(&:to_s)
        "index_#{table}_on_#{cols.join("_and_")}"
      else
        raise ArgumentError, "remove_index requires column or name"
      end
      sql = +"DROP INDEX "
      sql << "IF EXISTS " if if_exists
      sql << Connection.quote_identifier(idx_name)
      execute_ddl_in_slot(sql)
    end

    def create_table(table, id: true, force: false, if_not_exists: false, **_options)
      drop_table(table, if_exists: true) if force
      t = TableDefinition.new(self, table.to_s, id: id)
      yield t if block_given?
      sql = +"CREATE TABLE "
      sql << "IF NOT EXISTS " if if_not_exists
      sql << "#{Connection.quote_identifier(table)} (#{t.column_sqls.join(", ")})"
      execute_ddl_in_slot(sql)
      t.indexes.each { |cols, opts| add_index(table, cols, **opts) }
      nil
    end

    def drop_table(table, if_exists: false, **_options)
      sql = +"DROP TABLE "
      sql << "IF EXISTS " if if_exists
      sql << Connection.quote_identifier(table)
      execute_ddl_in_slot(sql)
    end

    private

    def schema_column_types_for_table(table_str)
      if defined?(ActiveRecord::Base) && ActiveRecord::Base.respond_to?(:descendants)
        ActiveRecord::Base.descendants.each do |klass|
          next if klass.respond_to?(:abstract_class?) && klass.abstract_class?
          next unless klass.respond_to?(:table_name) && klass.respond_to?(:schema_column_types)
          tname = begin
            klass.table_name.to_s
          rescue NotImplementedError
            next
          end
          next unless tname == table_str
          types = klass.schema_column_types
          return types if types.is_a?(Hash) && !types.empty?
        end
      end
      {}
    end

    def extract_check_constraints_from_ddl(table_str, ddl)
      out = []
      pos = 0
      while pos < ddl.length
        m = ddl.match(/(?:CONSTRAINT\s+(?:"((?:[^"]|"")+)"|`((?:[^`]|``)+)`|\[([^\]]+)\]|(\w+))\s+)?CHECK\s*\(/i, pos)
        break unless m
        cname = unescape_ddl_identifier(m[1], m[2], m[3], m[4])
        open_paren = m.end(0) - 1
        close_paren = matching_paren_index(ddl, open_paren)
        break if close_paren.nil?
        expr = ddl[(open_paren + 1)...close_paren].strip
        out << CheckConstraintDefinition.new(table_str, expr, cname ? { name: cname } : {})
        pos = close_paren + 1
      end
      out
    end

    def remove_check_constraint_from_ddl(ddl, expression: nil, name: nil)
      pos = 0
      while pos < ddl.length
        m = ddl.match(/(,\s*|\s+)(?:CONSTRAINT\s+(?:"((?:[^"]|"")+)"|`((?:[^`]|``)+)`|\[([^\]]+)\]|(\w+))\s+)?CHECK\s*\(/i, pos)
        break unless m
        cname = unescape_ddl_identifier(m[2], m[3], m[4], m[5])
        open_paren = m.end(0) - 1
        close_paren = matching_paren_index(ddl, open_paren)
        break if close_paren.nil?
        expr = ddl[(open_paren + 1)...close_paren].strip
        matched = if name
          cname.to_s == name.to_s
        elsif expression
          expr == expression.to_s.strip
        else
          false
        end
        if matched
          return "#{ddl[0...m.begin(0)]}#{ddl[(close_paren + 1)..]}"
        end
        pos = close_paren + 1
      end
      raise ArgumentError, "Table does not have a check constraint matching #{(name || expression).inspect}"
    end

    def unescape_ddl_identifier(dq, bt, br, bare)
      return dq.gsub('""', '"') if dq
      return bt.gsub("``", "`") if bt
      return br if br
      bare
    end

    def matching_paren_index(text, open_idx)
      depth = 0
      i = open_idx
      in_quote = nil
      while i < text.length
        ch = text[i]
        if in_quote
          if ch == in_quote
            if text[i + 1] == in_quote
              i += 1
            else
              in_quote = nil
            end
          end
        elsif ch == "'" || ch == '"'
          in_quote = ch
        elsif ch == "("
          depth += 1
        elsif ch == ")"
          depth -= 1
          return i if depth == 0
        end
        i += 1
      end
      nil
    end

    def tables_referencing_table(table_str)
      target = table_str.downcase(:ascii)
      refs = []
      select_rows("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'").each do |row|
        other = row[0].to_s
        fks = select_rows("PRAGMA foreign_key_list(#{quote(other)})")
        refs << other if fks.any? { |fk| fk[2].to_s.downcase(:ascii) == target }
      end
      refs
    end

    def with_ddl_slot
      Db.enter_slot(@slot, @base) if @slot != -1
      begin
        yield
      ensure
        Db.leave_slot if @slot != -1
      end
    end

    def run_atomic_ddl
      if Db.transaction_open?
        sp = "rh_ddl_#{SecureRandom.hex(4)}"
        ActiveRecord.adapter.execute_ddl("SAVEPOINT #{sp}")
        begin
          yield
          ActiveRecord.adapter.execute_ddl("RELEASE SAVEPOINT #{sp}")
        rescue Exception
          begin
            ActiveRecord.adapter.execute_ddl("ROLLBACK TO SAVEPOINT #{sp}")
            ActiveRecord.adapter.execute_ddl("RELEASE SAVEPOINT #{sp}")
          rescue Exception
            nil
          end
          raise
        end
      else
        ActiveRecord.adapter.execute_ddl("BEGIN IMMEDIATE")
        begin
          yield
          ActiveRecord.adapter.execute_ddl("COMMIT")
        rescue Exception
          begin
            ActiveRecord.adapter.execute_ddl("ROLLBACK")
          rescue Exception
            nil
          end
          raise
        end
      end
    end

    def rebuild_sqlite_table_for_constraint(table_str, preserve_views: false)
      with_ddl_slot do
        resolved = select_rows("SELECT name, sql FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
          .find { |r| r[0].to_s.downcase(:ascii) == table_str.to_s.downcase(:ascii) }
        raise ArgumentError, "Table #{table_str} does not exist" if resolved.nil? || resolved[1].to_s.empty?
        table_str = resolved[0].to_s
        ddl = resolved[1].to_s
        tmp_table = nil
        loop do
          candidate = "__rh_rebuild_#{table_str}_#{SecureRandom.hex(4)}"
          unless table_exists?(candidate)
            tmp_table = candidate
            break
          end
        end

        new_ddl = yield ddl, tmp_table, table_str
        index_sqls = select_rows("SELECT sql FROM sqlite_master WHERE type = 'index' AND tbl_name = #{quote(table_str)} AND sql IS NOT NULL").map { |r| r[0].to_s }
        trigger_sqls = select_rows("SELECT sql FROM sqlite_master WHERE type = 'trigger' AND tbl_name = #{quote(table_str)} AND sql IS NOT NULL").map { |r| r[0].to_s }
        view_defs = if preserve_views
          select_rows("SELECT name, sql FROM sqlite_master WHERE type = 'view' AND sql IS NOT NULL ORDER BY rowid").map { |r| [r[0].to_s, r[1].to_s] }
        else
          []
        end
        prev_seq = if table_exists?("sqlite_sequence")
          select_value("SELECT seq FROM sqlite_sequence WHERE name = #{quote(table_str)}")
        end
        cols = column_names(table_str)
        col_list = cols.map { |c| Connection.quote_identifier(c) }.join(", ")

        tmp_ddl = new_ddl.sub(
          /\ACREATE\s+(?:TEMP(?:ORARY)?\s+)?TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?(?:(?:"(?:[^"]|"")*"|`(?:[^`]|``)*`|\[[^\]]*\]|[^\s(.]+)\.)?(?:"(?:[^"]|"")*"|`(?:[^`]|``)*`|\[[^\]]*\]|[^\s(]+)/i,
          "CREATE TABLE #{Connection.quote_identifier(tmp_table)}"
        )
        raise ArgumentError, "Cannot rewrite CREATE TABLE SQL for #{table_str}" if tmp_ddl == new_ddl

        in_txn = Db.transaction_open?
        fk_was = select_value("PRAGMA foreign_keys").to_i
        disabled_fk = false
        if fk_was == 1 && !in_txn
          ActiveRecord.adapter.execute_ddl("PRAGMA foreign_keys = OFF")
          disabled_fk = (select_value("PRAGMA foreign_keys").to_i == 0)
        end

        if select_value("PRAGMA foreign_keys").to_i == 1
          referencing = tables_referencing_table(table_str)
          unless referencing.empty?
            raise ActiveRecord::StatementInvalid,
              "Cannot rebuild table #{table_str} while foreign_keys are enforced inside an active transaction " \
              "(referenced by: #{referencing.join(", ")}); use disable_ddl_transaction! or run outside a transaction"
          end
        end

        deferred_fk = in_txn && fk_was == 1 && select_value("PRAGMA defer_foreign_keys").to_i == 0
        begin
          # Not `foreign_keys = OFF`: SQLite ignores that inside a transaction.
          ActiveRecord.adapter.execute_ddl("PRAGMA defer_foreign_keys = ON") if deferred_fk
          # Not a `foreign_key_check` at the end: Rails runs none, and a row that points nowhere since long ago would stop every rebuild.
          run_atomic_ddl do
            ActiveRecord.adapter.execute_ddl(tmp_ddl)
            ActiveRecord.adapter.execute_ddl("INSERT INTO #{Connection.quote_identifier(tmp_table)} (#{col_list}) SELECT #{col_list} FROM #{Connection.quote_identifier(table_str)}") unless cols.empty?
            view_defs.reverse_each { |vname, _| ActiveRecord.adapter.execute_ddl("DROP VIEW IF EXISTS #{Connection.quote_identifier(vname)}") }
            ActiveRecord.adapter.execute_ddl("DROP TABLE #{Connection.quote_identifier(table_str)}")
            ActiveRecord.adapter.execute_ddl("ALTER TABLE #{Connection.quote_identifier(tmp_table)} RENAME TO #{Connection.quote_identifier(table_str)}")
            index_sqls.each { |idx_sql| ActiveRecord.adapter.execute_ddl(idx_sql) }
            trigger_sqls.each { |trig_sql| ActiveRecord.adapter.execute_ddl(trig_sql) }
            view_defs.each { |_, vsql| ActiveRecord.adapter.execute_ddl(vsql) }
            if !prev_seq.nil? && table_exists?("sqlite_sequence")
              cur_seq = select_value("SELECT seq FROM sqlite_sequence WHERE name = #{quote(table_str)}")
              if cur_seq.nil?
                ActiveRecord.adapter.execute_ddl("INSERT INTO sqlite_sequence (name, seq) VALUES (#{quote(table_str)}, #{prev_seq.to_i})")
              elsif cur_seq.to_i < prev_seq.to_i
                ActiveRecord.adapter.execute_ddl("UPDATE sqlite_sequence SET seq = #{prev_seq.to_i} WHERE name = #{quote(table_str)}")
              end
            end
          end
        ensure
          ActiveRecord.adapter.execute_ddl("PRAGMA foreign_keys = ON") if disabled_fk
          ActiveRecord.adapter.execute_ddl("PRAGMA defer_foreign_keys = OFF") if deferred_fk
        end
        nil
      end
    end

    def execute_ddl_in_slot(sql)
      Db.enter_slot(@slot, @base) if @slot != -1
      begin
        ActiveRecord.adapter.execute_ddl(sql)
        nil
      ensure
        Db.leave_slot if @slot != -1
      end
    end

    def quote_default_for_ddl(default, type)
      return "NULL" if default.nil?
      if type.to_sym == :boolean
        return default ? "1" : "0"
      end
      if (type.to_sym == :json || type.to_sym == :jsonb) && !default.is_a?(String)
        return quote(RoundhouseJsonColumn.dump(default))
      end
      quote(default)
    end

    class TableDefinition
      attr_reader :column_sqls, :indexes

      def initialize(connection, table_name, id: true)
        @connection = connection
        @table_name = table_name
        @column_sqls = []
        @indexes = []
        @column_sqls << "\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL" if id
      end

      %i[string text integer bigint float decimal boolean datetime timestamp date time json jsonb binary].each do |kind|
        define_method(kind) do |name, default: Connection::NO_DEFAULT, null: true, **_opts|
          col = +"#{Connection.quote_identifier(name)} #{Connection.sqlite_type_sql(kind)}"
          unless default.equal?(Connection::NO_DEFAULT)
            col << " DEFAULT " << @connection.send(:quote_default_for_ddl, default, kind)
          end
          col << " NOT NULL" if null == false
          @column_sqls << col
        end
      end

      def timestamps(null: false, **_opts)
        datetime(:created_at, null: null)
        datetime(:updated_at, null: null)
      end

      def references(name, null: true, index: true, polymorphic: false, **_opts)
        fk = :"#{name}_id"
        integer(fk, null: null)
        if polymorphic
          string(:"#{name}_type", null: null)
          @indexes << [[:"#{name}_type", fk], {}] if index
        elsif index
          @indexes << [[fk], index.is_a?(Hash) ? index : {}]
        end
      end
      alias_method :belongs_to, :references

      def index(columns, **opts)
        @indexes << [columns, opts]
      end
    end
  end

  class Migration
    class << self
      attr_accessor :verbose

      def [](_version)
        self
      end

      def suppress_messages
        save = verbose
        self.verbose = false
        yield
      ensure
        self.verbose = save
      end

      def disable_ddl_transaction!
        @disable_ddl_transaction = true
      end

      def disable_ddl_transaction
        !!@disable_ddl_transaction
      end
    end
    self.verbose = true

    attr_accessor :name, :version

    def initialize(name = self.class.name, version = nil)
      @name = name
      @version = version
      @reverting = false
    end

    def disable_ddl_transaction
      self.class.disable_ddl_transaction
    end

    def connection
      ActiveRecord::Base.connection
    end

    def reverting?
      !!@reverting
    end

    def reversible(&block)
      if @__command_recorder
        @__command_recorder.record(:reversible, [], {}, block)
        return nil
      end
      dir = ReversibleDirection.new(@reverting ? :down : :up)
      yield dir
    end

    class ReversibleDirection
      def initialize(direction)
        @direction = direction
      end

      def up
        yield if @direction == :up
      end

      def down
        yield if @direction == :down
      end
    end

    class CommandRecorder
      attr_reader :commands

      def initialize(migration)
        @migration = migration
        @commands = []
      end

      def record(method, args, kwargs, block)
        @commands << [method, args, kwargs, block]
      end

      def inverse_commands
        @commands.reverse.map do |method, args, kwargs, block|
          case method
          when :add_column
            [:remove_column, [args[0], args[1]], {}, nil]
          when :add_index
            opts = kwargs.key?(:name) ? { name: kwargs[:name] } : {}
            [:remove_index, [args[0], args[1]], opts, nil]
          when :create_table
            [:drop_table, [args[0]], {}, nil]
          when :rename_column
            [:rename_column, [args[0], args[2], args[1]], {}, nil]
          when :add_check_constraint
            opts = kwargs.key?(:name) ? { name: kwargs[:name] } : {}
            [:remove_check_constraint, [args[0], args[1]], opts, nil]
          when :reversible
            [:reversible, args, kwargs, block]
          else
            raise IrreversibleMigration, "Cannot reverse migration command: #{method}"
          end
        end
      end
    end

    def migrate(direction)
      dir = direction.to_sym
      case dir
      when :up
        @reverting = false
        respond_to?(:up) ? up : change
      when :down
        @reverting = true
        if respond_to?(:down)
          down
        elsif respond_to?(:change)
          recorder = CommandRecorder.new(self)
          prev = @__command_recorder
          @__command_recorder = recorder
          begin
            change
          ensure
            @__command_recorder = prev
          end
          recorder.inverse_commands.each do |cmd, args, kwargs, blk|
            if cmd == :reversible
              reversible(&blk)
            elsif kwargs.empty?
              connection.public_send(cmd, *args, &blk)
            else
              connection.public_send(cmd, *args, **kwargs, &blk)
            end
          end
        else
          raise IrreversibleMigration, "down is not defined for #{self.class}"
        end
      else
        raise ArgumentError, "Unknown migration direction: #{direction.inspect}"
      end
    ensure
      @reverting = false
    end

    def say(message, subitem = false)
      return unless ActiveRecord::Migration.verbose
      puts "#{subitem ? "   ->" : "--"} #{message}"
    end

    def say_with_time(message)
      say(message)
      started = Process.clock_gettime(Process::CLOCK_MONOTONIC)
      result = yield
      elapsed = Process.clock_gettime(Process::CLOCK_MONOTONIC) - started
      say(format("%.4fs", elapsed), true)
      say("#{result} rows", true) if result.is_a?(Integer)
      result
    end

    RECORDABLE_COMMANDS = %i[
      add_column remove_column rename_column change_column change_column_default change_column_null
      add_index remove_index rename_index
      create_table drop_table rename_table change_table create_join_table drop_join_table
      add_reference remove_reference add_belongs_to remove_belongs_to
      add_foreign_key remove_foreign_key
      add_check_constraint remove_check_constraint
      add_timestamps remove_timestamps
      enable_extension disable_extension
      execute exec_query update insert delete exec_update exec_delete exec_insert
    ].freeze

    def method_missing(name, *args, **kwargs, &block)
      if @__command_recorder && RECORDABLE_COMMANDS.include?(name.to_sym)
        @__command_recorder.record(name.to_sym, args, kwargs, block)
        return nil
      end
      if connection.respond_to?(name)
        connection.public_send(name, *args, **kwargs, &block)
      else
        super
      end
    end

    def respond_to_missing?(name, include_private = false)
      connection.respond_to?(name) || super
    end
  end

  module DynamicTableModel
    module ClassMethods
      def table_name
        @__dynamic_table_name
      end

      def _table_sql
        Connection.quote_identifier(table_name)
      end

      def reset_column_information
        @__rh_column_defaults = nil
        @__dyn_columns_meta = nil
        __dyn_columns_meta unless ActiveRecord.adapter.nil?
        nil
      end

      def __dyn_columns_meta
        return @__dyn_columns_meta if @__dyn_columns_meta
        conn = ActiveRecord::Base.connection
        rows = conn.select_rows("PRAGMA table_info(#{conn.quote(table_name)})")
        meta = rows.map do |row|
          col_name = row[1].to_s
          sql_type = row[2].to_s
          col_type = ActiveRecord::Column.new(col_name, sql_type, row[3].to_i == 0).type
          {
            name: col_name,
            sym: col_name.to_sym,
            sql_type: sql_type,
            type: col_type,
            default_raw: row[4],
            pk: row[5].to_i > 0,
          }
        end
        @__dyn_columns_meta = meta
        __install_dyn_column_accessors!(meta)
        meta
      end

      def __dyn_column_by_name(name)
        key = name.to_s
        __dyn_columns_meta.find { |c| c[:name] == key }
      end

      def __install_dyn_column_accessors!(meta)
        unless @__dyn_attr_module
          @__dyn_attr_module = Module.new
          include(@__dyn_attr_module)
        end
        mod = @__dyn_attr_module
        wanted = {}
        meta.each do |col|
          cname = col[:name]
          wanted[cname.to_sym] = true
          wanted[:"#{cname}="] = true
          wanted[:"#{cname}?"] = true
        end
        mod.instance_methods(false).each do |existing|
          mod.remove_method(existing) unless wanted[existing]
        end
        meta.each do |col|
          cname = col[:name]
          unless mod.method_defined?(cname.to_sym, false)
            mod.define_method(cname.to_sym) { @__dyn_attrs[cname] }
            mod.define_method(:"#{cname}=") { |v| @__dyn_attrs[cname] = v }
            mod.define_method(:"#{cname}?") { ActiveSupport.present?(@__dyn_attrs[cname]) }
          end
        end
      end

      def schema_columns
        __dyn_columns_meta.map { |c| c[:sym] }
      end

      def column_names
        __dyn_columns_meta.map { |c| c[:name] }
      end

      def columns
        __dyn_columns_meta.map { |c| ActiveRecord::Column.new(c[:name], c[:sql_type], true) }
      end

      def _columns_sql
        __dyn_columns_meta.map { |c| Connection.quote_identifier(c[:name]) }.join(", ")
      end

      def primary_key
        found = __dyn_columns_meta.find { |c| c[:pk] }
        found ? found[:name] : "id"
      end

      def schema_boolean_columns
        __dyn_columns_meta.select { |c| c[:type] == :boolean }.map { |c| c[:sym] }
      end

      def schema_time_columns
        __dyn_columns_meta.select { |c| c[:type] == :datetime || c[:type] == :time }.map { |c| c[:sym] }
      end

      def schema_date_columns
        __dyn_columns_meta.select { |c| c[:type] == :date }.map { |c| c[:sym] }
      end

      def decode_plucked(column, value)
        meta = __dyn_column_by_name(column)
        meta ? __decode_dyn_value(meta, value) : value
      end

      def encode_written(column, value)
        meta = __dyn_column_by_name(column)
        meta ? __encode_dyn_value(meta, value) : value
      end

      def __decode_dyn_value(meta, value)
        return nil if value.nil?
        case meta[:type]
        when :boolean
          return true if value == true || value == 1 || value == "1" || value == "t" || value == "true"
          return false if value == false || value == 0 || value == "0" || value == "f" || value == "false"
          !!value
        when :json, :jsonb
          value.is_a?(String) ? RoundhouseJsonColumn.load(value) : value
        else
          value
        end
      end

      def __encode_dyn_value(meta, value)
        return nil if value.nil?
        return RoundhouseJsonColumn.dump(value) if value.is_a?(Hash) || value.is_a?(Array)
        case meta[:type]
        when :boolean
          (value == false || value == 0 || value == "0" || value == "f" || value == "false") ? 0 : 1
        when :json, :jsonb
          value.is_a?(String) ? value : RoundhouseJsonColumn.dump(value)
        when :datetime, :time
          value.is_a?(Time) ? ActiveSupport.format_db_time(value) : value
        else
          value
        end
      end

      def __parse_sqlite_default(meta)
        raw = meta[:default_raw]
        return nil if raw.nil?
        text = raw.to_s
        return nil if text.casecmp("NULL") == 0
        if text.length >= 2 && text.start_with?("'") && text.end_with?("'")
          unquoted = text[1..-2].gsub("''", "'")
          return __decode_dyn_value(meta, unquoted)
        end
        case meta[:type]
        when :boolean
          __decode_dyn_value(meta, text)
        when :integer
          text.to_i
        when :float, :decimal
          text.to_f
        else
          __decode_dyn_value(meta, text)
        end
      end

      def _hydrate_all(sql)
        records = []
        ActiveRecord.adapter.each_row(sql) { |row| records << instantiate(row) }
        records
      end

      def instantiate(row)
        rec = allocate
        rec.__init_hydrated_dyn!
        meta_by_name = {}
        __dyn_columns_meta.each { |c| meta_by_name[c[:name]] = c }
        row.each do |k, v|
          key = k.to_s
          meta = meta_by_name[key]
          rec.__set_dyn_attr_raw(key, meta ? __decode_dyn_value(meta, v) : v)
        end
        rec.mark_persisted!
        rec._note_hydrated
        rec
      end
    end

    module InstanceMethods
      def initialize(attrs = {})
        super()
        @__dyn_attrs = {}
        self.class.__dyn_columns_meta.each do |meta|
          @__dyn_attrs[meta[:name]] = self.class.__parse_sqlite_default(meta)
        end
        if attrs.is_a?(Hash)
          attrs.each { |k, v| @__dyn_attrs[k.to_s] = v }
        end
      end

      def __init_hydrated_dyn!
        @errors = []
        @error_details = []
        @id_previously_changed = false
        @persisted = false
        @destroyed = false
        @__dyn_attrs = {}
      end

      def __set_dyn_attr_raw(key, value)
        @__dyn_attrs[key] = value
      end

      def [](key)
        @__dyn_attrs[key.to_s]
      end

      def []=(key, value)
        @__dyn_attrs[key.to_s] = value
      end

      def has_attribute?(name)
        @__dyn_attrs.key?(name.to_s)
      end

      def attributes
        @__dyn_attrs.dup
      end

      def id
        @__dyn_attrs[self.class.primary_key]
      end

      def id=(value)
        @__dyn_attrs[self.class.primary_key] = value
      end

      def stamps_timestamps?
        cols = self.class.schema_columns
        cols.include?(:created_at) || cols.include?(:updated_at)
      end

      def fill_timestamps(creating)
        now = ActiveSupport.db_now
        cols = self.class.schema_columns
        @__dyn_attrs["created_at"] = now if creating && cols.include?(:created_at) && @__dyn_attrs["created_at"].nil?
        @__dyn_attrs["updated_at"] = now if cols.include?(:updated_at)
        nil
      end

      def _adapter_insert
        conn = ActiveRecord::Base.connection
        pk = self.class.primary_key
        cols = []
        vals = []
        self.class.__dyn_columns_meta.each do |meta|
          cname = meta[:name]
          val = @__dyn_attrs[cname]
          next if cname == pk && val.nil?
          cols << Connection.quote_identifier(cname)
          vals << conn.quote(self.class.__encode_dyn_value(meta, val))
        end
        sql = "INSERT INTO #{self.class._table_sql} (#{cols.join(", ")}) VALUES (#{vals.join(", ")})"
        ActiveRecord.adapter.execute_ddl(sql)
        pk_val = @__dyn_attrs[pk]
        pk_val.nil? ? Db.last_insert_rowid : pk_val
      end

      def _adapter_update
        conn = ActiveRecord::Base.connection
        pk = self.class.primary_key
        only = @__write_only
        assignments = []
        self.class.__dyn_columns_meta.each do |meta|
          cname = meta[:name]
          next if cname == pk
          next if only && !only.include?(cname)
          next unless @__dyn_attrs.key?(cname)
          assignments << "#{Connection.quote_identifier(cname)} = #{conn.quote(self.class.__encode_dyn_value(meta, @__dyn_attrs[cname]))}"
        end
        return if assignments.empty?
        sql = "UPDATE #{self.class._table_sql} SET #{assignments.join(", ")} WHERE #{Connection.quote_identifier(pk)} = #{conn.quote(@__dyn_attrs[pk])}"
        ActiveRecord.adapter.execute_ddl(sql)
        nil
      end

      def _adapter_reload
        conn = ActiveRecord::Base.connection
        pk = self.class.primary_key
        sql = "SELECT #{self.class._columns_sql} FROM #{self.class._table_sql} WHERE #{Connection.quote_identifier(pk)} = #{conn.quote(@__dyn_attrs[pk])} LIMIT 1"
        rows = ActiveRecord.adapter.select_rows(sql)
        raise RecordNotFound, "Couldn't find #{self.class.name} with '#{pk}'=#{@__dyn_attrs[pk]}" if rows.empty?
        meta_by_name = {}
        self.class.__dyn_columns_meta.each { |c| meta_by_name[c[:name]] = c }
        rows[0].each do |k, v|
          key = k.to_s
          meta = meta_by_name[key]
          @__dyn_attrs[key] = meta ? self.class.__decode_dyn_value(meta, v) : v
        end
        _note_reloaded
        self
      end

      def _adapter_delete
        conn = ActiveRecord::Base.connection
        pk = self.class.primary_key
        sql = "DELETE FROM #{self.class._table_sql} WHERE #{Connection.quote_identifier(pk)} = #{conn.quote(@__dyn_attrs[pk])}"
        ActiveRecord.adapter.execute_ddl(sql)
        nil
      end
    end
  end

  class Base
    @@__cruby_reset_tables = {}

    def self.__cruby_table_reset?(tbl)
      !tbl.nil? && @@__cruby_reset_tables[tbl.to_s] == true
    end

    def self.__cruby_clear_local_column_metadata
      @__rh_column_defaults = nil
      @__cruby_schema_column_names = nil
      @__cruby_column_names_reset = true
      @__cruby_schema_col_set = nil
      @__cruby_schema_non_pk_pairs = nil
      nil
    end

    def self.reset_column_information
      __cruby_clear_local_column_metadata
      tbl = (table_name.to_s if respond_to?(:table_name) && !table_name.nil?)
      if tbl && !tbl.empty?
        @@__cruby_reset_tables[tbl] = true
        if respond_to?(:descendants)
          descendants.each do |sub|
            sub_tbl = (sub.table_name.to_s if sub.respond_to?(:table_name) && !sub.table_name.nil?)
            sub.__cruby_clear_local_column_metadata if sub_tbl == tbl
          end
        end
      end
      nil
    end

    def self.table_name=(name)
      @__dynamic_table_name = name.to_s
      if instance_method(:_adapter_insert).owner == ActiveRecord::Base
        unless singleton_class.ancestors.include?(DynamicTableModel::ClassMethods)
          extend(DynamicTableModel::ClassMethods)
          include(DynamicTableModel::InstanceMethods)
        end
        __cruby_clear_local_column_metadata
      end
      ActiveRecord::Base._cruby_invalidate_table_cache! if ActiveRecord::Base.respond_to?(:_cruby_invalidate_table_cache!)
      @__dynamic_table_name
    end

    # Rails' `ActiveRecord::AttributeMethods#values_at`: evaluates each
    # named attribute/method and returns their values in order.
    def values_at(*methods)
      methods.flatten.map { |method| public_send(method) }
    end
  end

  class SchemaMigration
    TABLE_NAME = "schema_migrations"

    def initialize(pool = nil)
      @pool = pool
    end

    def table_name
      TABLE_NAME
    end

    def table_exists?
      ActiveRecord::Base.connection.table_exists?(TABLE_NAME)
    end

    def create_table
      return if table_exists?
      ActiveRecord::Base.connection.execute(
        "CREATE TABLE IF NOT EXISTS \"#{TABLE_NAME}\" (\"version\" varchar NOT NULL PRIMARY KEY)"
      )
    end

    def versions
      return [] unless table_exists?
      ActiveRecord::Base.connection
        .select_rows("SELECT version FROM \"#{TABLE_NAME}\" ORDER BY version")
        .map { |row| row[0].to_s }
    end

    def integer_versions
      versions.map(&:to_i)
    end

    def create_version(version)
      create_table
      v = version.to_s
      conn = ActiveRecord::Base.connection
      conn.execute("INSERT OR IGNORE INTO \"#{TABLE_NAME}\" (\"version\") VALUES (#{conn.quote(v)})")
      v
    end

    def delete_version(version)
      return unless table_exists?
      conn = ActiveRecord::Base.connection
      conn.execute("DELETE FROM \"#{TABLE_NAME}\" WHERE \"version\" = #{conn.quote(version.to_s)}")
    end
  end

  class MigrationProxy
    attr_reader :name, :version, :filename

    def initialize(name, version, filename)
      @name = name
      @version = version.to_i
      @filename = filename
    end

    def migration
      @migration ||= begin
        require @filename
        klass = Object.const_get(@name)
        klass.new(@name, @version)
      end
    end

    def disable_ddl_transaction
      migration.disable_ddl_transaction
    end

    def migrate(direction)
      migration.migrate(direction)
    end
  end

  class MigrationContext
    FILENAME_PATTERN = /\A(\d+)_([_a-z0-9]+)\.rb\z/i

    attr_reader :migrations_paths, :schema_migration

    def initialize(migrations_paths = nil, schema_migration = nil)
      default_paths = if defined?(Rails) && Rails.respond_to?(:root)
        [Rails.root.join("db/migrate").to_s]
      else
        ["db/migrate"]
      end
      @migrations_paths = Array(migrations_paths || default_paths).map { |p| File.expand_path(p.to_s) }
      @schema_migration = schema_migration || SchemaMigration.new
    end

    def migrations
      entries = []
      @migrations_paths.each do |dir|
        next unless File.directory?(dir)
        Dir.children(dir).sort.each do |file|
          m = FILENAME_PATTERN.match(file)
          next unless m
          version = m[1].to_i
          class_name = m[2].split("_").map(&:capitalize).join
          entries << MigrationProxy.new(class_name, version, File.join(dir, file))
        end
      end
      entries.sort_by(&:version)
    end

    def get_all_versions
      @schema_migration.integer_versions
    end

    def run(direction, version)
      target = version.to_i
      proxy = migrations.find { |m| m.version == target }
      raise ArgumentError, "No migration with version number #{target}" if proxy.nil?
      dir = direction.to_sym
      @schema_migration.create_table
      done = get_all_versions
      return proxy if dir == :up && done.include?(target)
      return proxy if dir == :down && !done.include?(target)
      run_one(proxy, dir)
    end

    def up(target_version = nil)
      @schema_migration.create_table
      done = get_all_versions
      migrations.each do |proxy|
        break if target_version && proxy.version > target_version.to_i
        next if done.include?(proxy.version)
        run_one(proxy, :up)
      end
    end

    def down(target_version = nil)
      @schema_migration.create_table
      done = get_all_versions
      migrations.reverse_each do |proxy|
        break if target_version && proxy.version <= target_version.to_i
        next unless done.include?(proxy.version)
        run_one(proxy, :down)
      end
    end

    def migrate(target_version = nil)
      return up(target_version) if target_version.nil?
      current = get_all_versions.max || 0
      target_version.to_i < current ? down(target_version) : up(target_version)
    end

    private

    def run_one(proxy, direction)
      mig = proxy.migration
      execute_step = -> {
        mig.migrate(direction)
        if direction == :up
          @schema_migration.create_version(proxy.version)
        else
          @schema_migration.delete_version(proxy.version)
        end
      }
      if mig.disable_ddl_transaction || ActiveRecord::Base.connection.transaction_open?
        execute_step.call
      else
        ActiveRecord::Base.transaction do
          execute_step.call
        end
      end
      proxy
    end
  end

  module ConnectionAdapters
    class DbPool
      def schema_migration
        @schema_migration ||= ActiveRecord::SchemaMigration.new(self)
      end

      def migration_context
        ActiveRecord::MigrationContext.new(nil, schema_migration)
      end
    end
  end
end
