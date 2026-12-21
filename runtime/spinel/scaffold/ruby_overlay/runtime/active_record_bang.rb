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
    def self.find_by!(conditions)
      result = find_by(conditions)
      raise RecordNotFound.new("Couldn't find #{name}", name, primary_key) if result.nil?
      result
    end

    # Rails' `sanitize_sql([sql, *binds])` for a statement in ASCII. The shared body
    # (connection.rb), written in the shape every target lowers, adds two new Strings per
    # character: Campfire's 230-character search statement cost 460 objects. Here the marks are
    # found with `index` and the text between two placeholders is copied in one piece. The same
    # rules: a `?` outside a quoted literal takes the next bind or, with none left, is dropped; a
    # quote runs to the same quote, or to the end. The answer is the shared body's String: a new
    # UTF-8 one, or its frozen "" when nothing was written. A statement with a character outside
    # ASCII takes the shared body.
    class << self
      alias_method :_shared_sanitize_sql, :sanitize_sql
    end

    def self.sanitize_sql(statement)
      sql = statement[0].to_s
      return _shared_sanitize_sql(statement) unless sql.ascii_only?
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
          out << ActiveRecord.adapter.escape_value(statement[bind])
          bind += 1
        end
        copied = q + 1
        q = sql.index("?", copied)
      end
      out << sql.byteslice(copied, n - copied) if copied < n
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
  end

  # CRuby `instantiation.active_record` instrumentation for generated model
  # hydration paths (`_hydrate_all` and direct `from_stmt` readers). Zero
  # allocation when no listener is subscribed to `"instantiation.active_record"`.
  module HydrateAllInstrumentation
    def _hydrate_all(sql)
      listening = defined?(ActiveSupport::Notifications) &&
                  ActiveSupport::Notifications.respond_to?(:listening?) &&
                  ActiveSupport::Notifications.listening?("instantiation.active_record")
      start = listening ? ActiveSupport::Notifications.monotonic_now : nil
      prev = Thread.current[:__rh_instantiation_batched]
      Thread.current[:__rh_instantiation_batched] = true
      begin
        results = super
      ensure
        Thread.current[:__rh_instantiation_batched] = prev
      end
      if listening && results.is_a?(Array) && !results.empty?
        ActiveSupport::Notifications.publish(
          "instantiation.active_record",
          start,
          ActiveSupport::Notifications.monotonic_now,
          { record_count: results.length, class_name: name }
        )
      end
      results
    end
  end

  module FromStmtInstrumentation
    def from_stmt(stmt)
      listening = !Thread.current[:__rh_instantiation_batched] &&
                  defined?(ActiveSupport::Notifications) &&
                  ActiveSupport::Notifications.respond_to?(:listening?) &&
                  ActiveSupport::Notifications.listening?("instantiation.active_record")
      start = listening ? ActiveSupport::Notifications.monotonic_now : nil
      rec = super
      if listening && !rec.nil?
        ActiveSupport::Notifications.publish(
          "instantiation.active_record",
          start,
          ActiveSupport::Notifications.monotonic_now,
          { record_count: 1, class_name: name }
        )
      end
      rec
    end
  end

  class Base
    @cruby_subclasses = []

    class << self
      def _cruby_subclasses
        ActiveRecord::Base.instance_variable_get(:@cruby_subclasses)
      end

      def _cruby_models_for_table(table)
        t = table.to_s
        _cruby_subclasses.select do |klass|
          next false unless klass.respond_to?(:table_name)
          begin
            klass.table_name.to_s == t
          rescue NotImplementedError
            false
          end
        end
      end

      def inherited(subclass)
        super
        subs = ActiveRecord::Base.instance_variable_get(:@cruby_subclasses)
        subs << subclass unless subs.include?(subclass)
      end

      def singleton_method_added(method_name)
        super
        if method_name == :_hydrate_all && !@_cruby_hydrate_all_hooked
          @_cruby_hydrate_all_hooked = true
          singleton_class.prepend(ActiveRecord::HydrateAllInstrumentation)
        elsif method_name == :from_stmt && !@_cruby_from_stmt_hooked
          @_cruby_from_stmt_hooked = true
          singleton_class.prepend(ActiveRecord::FromStmtInstrumentation)
        end
      end
    end
  end

  class Connection
    # Rails' `DatabaseStatements#select_rows(sql, name = nil, binds = [])`:
    # return positional value Arrays in SQL projection order directly from the
    # prepared statement rather than via `Hash#values`, so queries selecting two
    # identically-named columns from joined tables (e.g. `a.wip, b.wip, c.count`)
    # keep every projected column instead of collapsing colliding Hash keys.
    def select_rows(sql, _name = nil, binds = [])
      query_sql = if binds.nil? || (binds.respond_to?(:empty?) && binds.empty?)
        sql.to_s
      else
        values = binds.map do |bind|
          if bind.respond_to?(:value_for_database)
            bind.value_for_database
          elsif bind.respond_to?(:value)
            bind.value
          else
            bind
          end
        end
        ActiveRecord::Base.sanitize_sql([sql.to_s] + values)
      end
      Db.enter_slot(@slot, @base) if @slot != -1
      begin
        stmt = if defined?(SqliteAdapter::DML_QUERY) && query_sql.match?(SqliteAdapter::DML_QUERY)
          Db.exec_returning(ActiveRecord::Relation.inline_sql(query_sql))
        else
          Db.prepare(query_sql)
        end
        rows = []
        begin
          ncols = Db.column_count(stmt)
          while Db.step?(stmt)
            row = Array.new(ncols)
            i = 0
            while i < ncols
              row[i] = Db.column_value(stmt, i)
              i += 1
            end
            rows << row
          end
        ensure
          Db.finalize(stmt)
        end
        rows
      ensure
        Db.leave_slot if @slot != -1
      end
    end
  end
end

# Rails' `GlobalID.app` and `GlobalID::Locator.use` custom locator registry on
# CRuby, including `BaseLocator`, `UnscopedLocator`, and consultation from
# `GlobalID::Locator.locate` / `locate_signed` / `ActionText::Attachable.locate`.
module GlobalID
  def self.app
    @app || (defined?(Rails) && Rails.respond_to?(:application) ? Rails.application.global_id_app : "app")
  end

  def self.app=(name)
    @app = name.nil? ? nil : name.to_s
  end

  module Locator
    class ParsedGid
      attr_reader :app, :model_name, :model_id

      def initialize(app, model_name, model_id)
        @app = app.to_s
        @model_name = model_name.to_s
        @model_id = model_id.to_s
      end

      def model_class
        klass = Object.const_get(@model_name)
        return klass if klass.is_a?(Class) && defined?(ActiveRecord::Base) && klass < ActiveRecord::Base
        return klass if klass.is_a?(Class) && defined?(ActiveStorage::Blob) && klass <= ActiveStorage::Blob
        nil
      rescue NameError
        nil
      end

      def to_s
        "gid://#{@app}/#{@model_name}/#{@model_id}"
      end
      alias_method :uri, :to_s

      def ==(other)
        other.respond_to?(:to_s) && to_s == other.to_s
      end
    end

    class BaseLocator
      def locate(gid, options = {})
        klass = gid.model_class
        return nil if klass.nil?
        id = GlobalID::Locator.cast_id(gid.model_id.to_s)
        if options.is_a?(Hash) && options[:includes] && klass.respond_to?(:includes)
          klass.includes(options[:includes]).find(id)
        else
          klass.find(id)
        end
      end

      def locate_many(gids, options = {})
        gids.map { |gid| locate(gid, options) }
      end
    end

    class UnscopedLocator < BaseLocator
      def locate(gid, options = {})
        klass = gid.model_class
        return nil if klass.nil?
        if klass.respond_to?(:unscoped)
          klass.unscoped { super }
        else
          super
        end
      end
    end

    class BlockLocator
      def initialize(block)
        @block = block
      end

      def locate(gid, options = {})
        @block.arity == 1 ? @block.call(gid) : @block.call(gid, options)
      end
    end

    class << self
      def locators
        @locators ||= {}
      end

      def use(app, locator = nil, &locator_block)
        raise ArgumentError, "No locator provided. Pass a locator or a block." unless locator || locator_block
        locators[app.to_s.downcase] = locator || BlockLocator.new(locator_block)
      end

      def find_locator(app)
        locators[app.to_s.downcase]
      end

      alias_method :_rh_shared_locate, :locate if method_defined?(:locate)
      alias_method :_rh_shared_locate_signed, :locate_signed if method_defined?(:locate_signed)

      def _rh_parse_gid_input(gid_param)
        if gid_param.respond_to?(:app) && gid_param.respond_to?(:model_name) && gid_param.respond_to?(:model_id)
          return ParsedGid.new(gid_param.app, gid_param.model_name, gid_param.model_id)
        end
        raw = gid_param.to_s
        parts = raw.start_with?("gid://") ? parts_from_uri(raw) : parts_from(raw)
        return nil if parts.nil?
        ParsedGid.new(parts[0], parts[1], parts[2])
      end

      def _rh_only_allows?(gid, only)
        return true if only.nil?
        allowed = only.is_a?(Array) ? only : [only]
        klass = gid.model_class
        allowed.any? do |entry|
          gid.model_name == entry.name || (klass && entry.is_a?(Module) && klass <= entry)
        end
      end

      def locate(gid_param, only: nil, **options)
        gid = _rh_parse_gid_input(gid_param)
        return nil if gid.nil?
        return nil unless _rh_only_allows?(gid, only)
        if (custom = find_locator(gid.app))
          return custom.locate(gid, options)
        end
        if only.is_a?(Class)
          return only.find(cast_id(gid.model_id))
        end
        BaseLocator.new.locate(gid, options)
      end

      def locate_signed(sgid, only: nil, **options)
        purpose = options[:for]
        parts = parts_from_signed(sgid, purpose)
        return nil if parts.nil?
        gid = ParsedGid.new(parts[0], parts[1], parts[2])
        return nil unless _rh_only_allows?(gid, only)
        if (custom = find_locator(gid.app))
          return custom.locate(gid, options)
        end
        if only.is_a?(Class)
          return only.find(cast_id(gid.model_id))
        end
        BaseLocator.new.locate(gid, options)
      end
    end
  end
end

if defined?(ActionText::Attachable)
  module ActionText
    module Attachable
      class << self
        alias_method :_rh_generated_locate, :locate if method_defined?(:locate)

        def locate(model_name, id)
          app = GlobalID.app
          if (custom = GlobalID::Locator.find_locator(app))
            gid = GlobalID::Locator::ParsedGid.new(app, model_name, id.to_s)
            begin
              return custom.locate(gid, {})
            rescue ActiveRecord::RecordNotFound
              return nil
            end
          end
          respond_to?(:_rh_generated_locate) ? _rh_generated_locate(model_name, id) : nil
        end
      end
    end
  end
end

# Memoize `Rails.env` (keyed by environment name), `Rails.application`, and
# `Rails::Application#config` on CRuby so stubs such as
# `Rails.env.stub(:development?, true)` and
# `Rails.application.config.stub(:enable_reloading, true)` target the live
# object read by app code, matching Rails.
if defined?(Rails)
  module Rails
    class << self
      def env
        name = self.env_name
        key = name.nil? || name.empty? ? "development" : name
        (@_cruby_envs ||= {})[key] ||= Env.new(key)
      end

      def application
        @_cruby_application ||= Application.new
      end
    end

    class Application
      def config
        @_cruby_config ||= FrameworkConfig.new
      end
    end
  end
end
