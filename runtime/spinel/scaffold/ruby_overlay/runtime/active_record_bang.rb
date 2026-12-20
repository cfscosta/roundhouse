# frozen_string_literal: true
# CRuby-only ActiveRecord::Base extensions: `find_by!`, record equality, `sanitize_sql` in pieces,
# error lists made on first read.
#
# Lives on the CRuby overlay, not shared runtime/ruby/active_record/base.rb:
# the shared Base transpiles method-by-method into every target's model
# modules, and the strict targets don't carry a generic `find_by/1` for it
# to call (elixir CI: `undefined function find_by/1` in every model).
# Class-method inheritance makes this reach every model on CRuby. When
# lobsters comes up on another target, that target grows its own variant.
module ActiveRecord
  class Base
    class << self
      alias_method :_shared_find_by, :find_by
    end

    def self.find_by(conditions = nil, *args, **kwargs)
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
      _shared_find_by(conditions)
    end

    def self.find_by!(conditions = nil, *args, **kwargs)
      result = find_by(conditions, *args, **kwargs)
      raise RecordNotFound.new("Couldn't find #{name}", name, primary_key) if result.nil?
      result
    end

    def self.first_or_initialize(attrs = nil, &block)
      all.first_or_initialize(attrs, &block)
    end

    def self.cache
      was = Db.query_cache_enabled?
      Db.query_cache_begin unless was
      begin
        yield
      ensure
        Db.query_cache_end unless was
      end
    end

    # Rails' `sanitize_sql([sql, *binds])` supporting both positional `?` and
    # named `:key` Hash binds across full UTF-8, skipping single- and double-
    # quoted SQL literals (including doubled `''`/`""` escapes) and `::` casts.
    class << self
      alias_method :_shared_sanitize_sql, :sanitize_sql
    end

    def self._escape_sql_bind(value)
      if value.is_a?(Array)
        value.empty? ? "NULL" : value.map { |v| _escape_sql_bind(v) }.join(", ")
      elsif value.is_a?(ActiveRecord::Relation)
        value.to_sql
      elsif value.is_a?(ActiveRecord::Base)
        ActiveRecord.adapter.escape_value(value._primary_key_value)
      else
        ActiveRecord.adapter.escape_value(value)
      end
    end

    def self.sanitize_sql(statement)
      return _shared_sanitize_sql(statement) unless statement.is_a?(Array)
      return "" if statement.empty?
      sql = statement[0].to_s
      if statement.length == 2 && statement[1].is_a?(Hash)
        return _sanitize_sql_named(sql, statement[1])
      end
      unless sql.ascii_only?
        has_special = false
        idx = 1
        while idx < statement.length
          v = statement[idx]
          if v.is_a?(Array) || v.is_a?(ActiveRecord::Base) || v.is_a?(ActiveRecord::Relation)
            has_special = true
            break
          end
          idx += 1
        end
        return _shared_sanitize_sql(statement) unless has_special
        return _sanitize_sql_positional_unicode(sql, statement)
      end
      out = +""
      bind = 1
      copied = 0
      n = sql.bytesize
      q = sql.index("?")
      s = sql.index("'")
      d = sql.index("\"")
      while q
        open = s && s < q ? s : nil
        open = d if d && d < q && (open.nil? || d < open)
        if open
          close = sql.index(open == s ? "'" : "\"", open + 1)
          break if close.nil?
          from = close + 1
          s = sql.index("'", from) if s && s < from
          d = sql.index("\"", from) if d && d < from
          q = sql.index("?", from) if q < from
          next
        end
        out << sql.byteslice(copied, q - copied) if q > copied
        if bind < statement.length
          out << _escape_sql_bind(statement[bind])
          bind += 1
        end
        copied = q + 1
        q = sql.index("?", copied)
      end
      out << sql.byteslice(copied, n - copied) if copied < n
      out.empty? ? "" : out
    end
    class << self
      alias_method :sanitize_sql_array, :sanitize_sql
    end

    def self._sanitize_sql_positional_unicode(sql, statement)
      out = +""
      bind = 1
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
        elsif ch == "?"
          if bind < statement.length
            out << _escape_sql_bind(statement[bind])
            bind += 1
          end
          i += 1
        else
          out << ch
          i += 1
        end
      end
      out.empty? ? "" : out
    end

    def self._sanitize_sql_named(sql, values)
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
          elsif (i == 0 || sql[i - 1] != ":") && i + 1 < n && sql[i + 1].match?(/[A-Za-z_]/)
            j = i + 1
            j += 1 while j < n && sql[j].match?(/[A-Za-z0-9_]/)
            key_str = sql[i + 1, j - i - 1]
            key_sym = key_str.to_sym
            if values.key?(key_sym)
              out << _escape_sql_bind(values[key_sym])
            elsif values.key?(key_str)
              out << _escape_sql_bind(values[key_str])
            else
              raise ActiveRecord::StatementInvalid, "missing value for :#{key_str} in #{sql}"
            end
            i = j
          else
            out << ch
            i += 1
          end
        else
          out << ch
          i += 1
        end
      end
      out.empty? ? "" : out
    end

    # Rails record equality: same class + same persisted id (AR core's
    # `==`). Without it, `@showing_user != @user` compares OBJECT
    # IDENTITY — two hydrations of the same row are never equal, so
    # users/show rendered its own-profile "Send a Message" subnav for
    # everyone. `eql?`/`hash` follow AR core so Hash/Set membership
    # agrees with `==`.
    #
    # AR core guards on `!id.nil?`, but an unsaved record's `id` is 0 here
    # (roundhouse#1478), so that guard let any two new records of a class
    # be equal and hash alike: `[a, b].uniq` kept one. A record has a key
    # when it was saved (`persisted?`, or `destroyed?`: a destroyed record
    # keeps its id) or was given an id that isn't the unsaved one: 0, or
    # `""` for a string primary key such as a uuid. Both sides need one,
    # so `==` stays symmetric, as Rails' is for a new record built with an
    # id (`Article.new(id: 1) == Article.find(1)`).
    def ==(other)
      super ||
        (other.instance_of?(self.class) && _equality_key? && other._equality_key? && other.id == id)
    end
    alias eql? ==

    def hash
      _equality_key? ? [self.class, id].hash : super
    end

    # AR core's `<=>`: records of one class order by their keys
    # (`to_key`, nil for a record without one), so `[bob, dave].sort`
    # sorts by id; another class compares as Object's does.
    def <=>(other)
      return super unless other.is_a?(self.class)
      mine = _equality_key? ? [id] : nil
      theirs = other._equality_key? ? [other.id] : nil
      mine <=> theirs
    end

    def _equality_key?
      persisted? || destroyed? || !(id.nil? || id == 0 || id == "")
    end
  
    # Rails' `errors[attribute]` asked with a name the lowering does not see (`object.errors[attribute_name]` in a
    # gem's builder): the accumulator answers it from the details, an Integer index as the Array it is. So does
    # `messages`, read from code the compiler does not lower (a spec's `errors.messages.dig(:title)`).
    class ErrorMessages < Array
      def initialize(record, messages)
        super(messages)
        @record = record
      end

      def [](*args)
        key = args.first
        args.size == 1 && (key.is_a?(Symbol) || key.is_a?(String)) ? @record.error_messages_for(key.to_s) : super
      end

      def clear
        super
        @record.error_details.clear
        self
      end

      def messages
        ActiveSupport.errors_messages(@record.error_details)
      end

      def of_kind?(attribute, message = :invalid)
        attr = attribute.to_s
        if message.is_a?(Symbol)
          kind = message.to_s
          @record.error_details.any? { |d| d.attribute == attr && d.symbolic && d.kind == kind }
        else
          @record.error_messages_for(attr).include?(message.to_s)
        end
      end

      def added?(attribute, message = :invalid)
        attr = attribute.to_s
        if message.is_a?(Symbol)
          kind = message.to_s
          @record.error_details.any? { |d| d.attribute == attr && d.symbolic && d.kind == kind && d.optionless }
        else
          @record.error_messages_for(attr).include?(message.to_s)
        end
      end

      def full_messages
        to_a
      end

      def attribute_names
        @record.error_details.map { |d| d.attribute.to_sym }.uniq
      end

      def clear
        @record.error_details.clear
        super
      end

      # Runtime fallback for `errors.add(attribute, type = :invalid, **options)`
      # when a dynamic attribute or unlowered keyword form (`errors.add(:url, :invalid, message: "...")`)
      # reaches CRuby without compile-time `lower::errors_add` expansion.
      DEFAULT_ERROR_MESSAGES = {
        invalid: "is invalid",
        blank: "can't be blank",
        empty: "can't be empty",
        taken: "has already been taken",
        present: "must be blank",
        accepted: "must be accepted",
        inclusion: "is not included in the list",
        exclusion: "is reserved",
        confirmation: "doesn't match"
      }.freeze

      def add(attribute, type = :invalid, **options)
        attr = attribute.to_s
        symbolic = type.is_a?(Symbol)
        kind = type.to_s
        msg = if !options[:message].nil?
          raw = options[:message]
          raw = raw.call if raw.respond_to?(:call)
          raw.is_a?(Symbol) ? _resolve_error_symbol(raw, options) : raw.to_s
        elsif symbolic
          _resolve_error_symbol(type, options)
        elsif type.respond_to?(:call)
          type.call.to_s
        else
          kind
        end
        full = if attr == "base"
          msg
        else
          human = @record.class.respond_to?(:human_attribute_name) ? @record.class.human_attribute_name(attr) : ActiveSupport.humanize(attr.tr(".", "_"))
          "#{human} #{msg}"
        end
        self << full
        optionless = options.all? { |k, _| k == :message || k == :strict }
        detail = ActiveRecord::ErrorDetail.new(attr, kind, msg, full, symbolic, optionless)
        @record.error_details << detail
        detail
      end

      private

      def _resolve_error_symbol(sym, options)
        if defined?(::I18n) && ::I18n.respond_to?(:t)
          opts = options.reject { |k, _| k == :message || k == :strict }
          translated = begin
            ::I18n.t(:"errors.messages.#{sym}", **opts, default: :"__rh_missing__")
          rescue StandardError
            :"__rh_missing__"
          end
          return translated.to_s unless translated == :"__rh_missing__"
        end
        DEFAULT_ERROR_MESSAGES.fetch(sym) { sym.to_s.tr("_", " ") }
      end
    end

    # Rails' `ActiveRecord::AutosaveAssociation#destroyed_by_association`:
    # nil on direct destroys, or the parent association reflection during
    # dependent destruction. Avoids NameError in `before_destroy`/`after_destroy`
    # callbacks that guard on `unless destroyed_by_association`.
    attr_accessor :destroyed_by_association

    # Base's constructor without the two error lists: a record makes them when one is first read,
    # as Rails' `errors` does (`@errors ||= Errors.new(self)`). A page builds many records it never
    # validates, Campfire's room page about 130, and each made two empty Arrays. The shared body
    # (base.rb) keeps them for the strict targets, whose `@errors` holds no nil; it stays reachable
    # as `_shared_initialize`, so a test can hold the two to the same ivars.
    alias_method :_shared_initialize, :initialize

    def initialize(_attrs = {})
      @id_previously_changed = false
      @persisted = false
      @destroyed = false
    end

    NO_ERROR_MESSAGES = [].freeze

    def errors
      e = @errors
      return @errors = ErrorMessages.new(self, NO_ERROR_MESSAGES) if e.nil?
      @errors = ErrorMessages.new(self, e) if e.instance_of?(Array)
      @errors
    end

    def error_details
      @error_details ||= []
    end

    # The Dirty baseline every hydrated row takes (`_note_hydrated`), copied as a table: the shared body
    # (connection.rb) builds the copy key by key, hashing and storing each column of each row again, and a
    # page hydrates many rows (Campfire's room page about 130). That copy is always a plain Hash;
    # `transform_values` keeps an identity Hash's comparison and the indifferent Hash answers its own class,
    # so those two are copied the old way. The shared body stays reachable as `_shared_attributes_snapshot`.
    alias_method :_shared_attributes_snapshot, :_attributes_snapshot

    def _attributes_snapshot
      snap = attributes.transform_values { |value| value.is_a?(Array) ? value.dup : value }
      snap.instance_of?(Hash) && !snap.compare_by_identity? ? snap : {}.merge!(snap)
    end

    # Rails' `ActiveModel::AttributeMethods::BeforeTypeCast#read_attribute_before_type_cast`:
    # returns the raw stored ivar (`@<attr>_raw` for temporal columns, `@<attr>`
    # for serialized / rich-text columns like `ActionText::RichText#body`, or
    # `self[attr]` fallback) before type-casting wrappers like `ActionText::Content`.
    def read_attribute_before_type_cast(attr_name)
      key = attr_name.to_s
      raw_ivar = :"@#{key}_raw"
      return instance_variable_get(raw_ivar) if instance_variable_defined?(raw_ivar)
      ivar = :"@#{key}"
      return instance_variable_get(ivar) if instance_variable_defined?(ivar)
      self[key]
    end

    # Rails' `attribute_in_database`: parse temporal columns' stored timestamp
    # strings into zoned `Time` objects, matching `#slice` and column readers.
    def attribute_in_database(name)
      val = attribute_was(name.to_s)
      if val.is_a?(String) && self.class.schema_time_columns.include?(name.to_sym)
        ActiveSupport.present_db(ActiveSupport.parse_db_time(val))
      else
        val
      end
    end

    # Rails' new-record dirty baseline: compare unsaved records against their
    # schema column defaults instead of `nil` so boolean/integer/string column
    # defaults (`false`, `0`, `"web"`) are not reported as pending changes on a
    # freshly initialized record. Un-defaulted NOT NULL string/timestamp columns
    # initialized to `""` stay unreported while `""` and report `[nil, value]`
    # once assigned a non-empty value.
    #
    # Never run `after_initialize` or a custom user `initialize` on the phantom
    # snapshot record: synthesized constructors with `after_initialize` accept
    # `(EMPTY_ATTRS, true)` (`defer_initialize_callbacks`) to populate schema and
    # `attribute` defaults while skipping initialization callbacks.
    def self._new_record_defaults_snapshot
      @_new_record_defaults_snapshot ||= begin
        init_params = instance_method(:initialize).parameters
        if init_params.length >= 2 && init_params[1][1] == :defer_initialize_callbacks
          obj = allocate
          obj.send(:initialize, ActiveRecord::Base::EMPTY_ATTRS, true)
          obj.attributes.freeze
        elsif init_params == [[:opt, :attrs]]
          obj = allocate
          obj.define_singleton_method(:after_initialize) { nil }
          obj.send(:initialize, ActiveRecord::Base::EMPTY_ATTRS)
          obj.attributes.freeze
        else
          ActiveRecord::Base::EMPTY_ATTRS
        end
      rescue StandardError
        ActiveRecord::Base::EMPTY_ATTRS
      end
    end

    def changes_to_save
      previous = @__last_saved_attributes
      defaults = previous.nil? ? self.class._new_record_defaults_snapshot : nil
      touched = @__touched_updated_at
      forced = @__forced_changes
      changes = {}
      attributes.each do |key, value|
        if previous.nil?
          default_val = defaults.key?(key) ? defaults[key] : nil
          if default_val == ""
            if !value.nil? && value != ""
              changes[key] = [nil, value]
            elsif !forced.nil? && forced.include?(key)
              changes[key] = [nil, value]
            end
          else
            prev = default_val
            prev = touched if key == "updated_at" && !touched.nil?
            changes[key] = [prev, value] if prev != value || (!forced.nil? && forced.include?(key))
          end
        else
          prev = previous[key]
          prev = touched if key == "updated_at" && !touched.nil?
          changes[key] = [prev, value] if prev != value || (!forced.nil? && forced.include?(key))
        end
      end
      changes
    end

    def attribute_was(name)
      key = name.to_s
      pair = changes_to_save[key]
      pair.nil? ? attributes[key] : pair[0]
    end

    # Rails' GlobalID::Identification#to_global_id / #to_gid / #to_sgid.
    def to_global_id(options = {})
      app_name = options[:app] || (defined?(Rails) && Rails.respond_to?(:application) && Rails.application.respond_to?(:global_id_app) ? Rails.application.global_id_app : "app")
      GlobalID::Value.new(app_name, self.class.name, _primary_key_value)
    end
    alias_method :to_gid, :to_global_id

    def to_sgid(options = {})
      purpose = options[:for] || "default"
      signed = GlobalID.signed(self.class.name, _primary_key_value, purpose)
      GlobalID::SignedValue.new(signed)
    end
  end

  class Connection
    def select_values(sql, _name = nil)
      select_rows(sql).map(&:first)
    end

    def quoted_true
      "1"
    end

    def quoted_false
      "0"
    end
  end

  class Result
    def length
      @rows.length
    end
  end

  class RecordInvalid
    def initialize(record = nil)
      @record = record
      msg = if record.nil?
        "Validation failed"
      elsif record.respond_to?(:errors)
        errs = record.errors.respond_to?(:full_messages) ? record.errors.full_messages : record.errors
        "Validation failed: #{Array(errs).join(", ")}"
      else
        "Validation failed"
      end
      super(msg)
    end
  end
end

module GlobalID
  class Value
    attr_reader :app, :model_name, :model_id

    def initialize(app, model_name, model_id)
      @app = app.to_s
      @model_name = model_name.to_s
      @model_id = model_id
    end

    def to_s
      "gid://#{@app}/#{@model_name}/#{@model_id}"
    end

    def to_param
      Base64.urlsafe_encode64_nopad(to_s)
    end

    def ==(other)
      other.is_a?(Value) && to_s == other.to_s
    end
    alias_method :eql?, :==

    def hash
      to_s.hash
    end
  end

  class SignedValue
    def initialize(token)
      @token = token.to_s
    end

    def to_s
      @token
    end
    alias_method :to_param, :to_s

    def ==(other)
      to_s == other.to_s
    end
  end
end
