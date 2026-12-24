# frozen_string_literal: true
# Not lowered into the lifecycle methods as the app's own are: a gem's `included(base)` hook registers these as it runs (aasm's `base.after_initialize`).
module ActiveRecord
  class Base
    RUNTIME_CALLBACKS = %i[
      after_initialize before_validation validate after_validation
      before_save after_save before_create after_create before_update after_update
      before_destroy after_destroy after_commit
    ].freeze

    RUNTIME_CALLBACKS.each do |kind|
      define_singleton_method(kind) do |*names, **options, &block|
        __register_runtime_callback(kind, names, options, block)
      end
    end

    def self.__register_runtime_callback(kind, names, options, block, prepend: false)
      unknown = options.keys - %i[if unless]
      raise ArgumentError, "roundhouse: #{kind} option #{unknown.inspect} is not supported at run time" unless unknown.empty?
      entries = names.map { |name| [name, options] }
      entries << [block, options] if block
      @__runtime_callbacks ||= Hash.new { |h, k| h[k] = [] }
      @__prepended_runtime_callbacks ||= Hash.new { |h, k| h[k] = [] }
      # Rails replaces a symbol registered again, with the later options.
      @__runtime_callbacks[kind].reject! { |callback, _| callback.is_a?(Symbol) && names.include?(callback) }
      @__prepended_runtime_callbacks[kind].reject! { |callback, _| callback.is_a?(Symbol) && names.include?(callback) }
      if @__skipped_runtime_callbacks && @__skipped_runtime_callbacks[kind]
        @__skipped_runtime_callbacks[kind].reject! { |cb| entries.any? { |e, _| e == cb } }
      end
      restored_compiled = []
      if @__skipped_compiled_callbacks && @__skipped_compiled_callbacks[kind]
        @__skipped_compiled_callbacks[kind].reject! do |cb|
          if names.include?(cb)
            restored_compiled << cb
            true
          else
            false
          end
        end
      end
      if options.empty? && !prepend && !restored_compiled.empty?
        entries.reject! { |callback, _| restored_compiled.include?(callback) }
      end
      if prepend
        @__prepended_runtime_callbacks[kind].unshift(*entries)
      else
        @__runtime_callbacks[kind].concat(entries)
      end
      ActiveRecord::Base.__bump_runtime_callbacks_version!
      __ensure_callback_hook!(kind)
    end

    def self.__ensure_callback_hook!(kind)
      __runtime_callbacks_module.module_eval do
        next if method_defined?(kind == :after_initialize ? :initialize : kind, false)
        if kind == :after_initialize
          # Not through the record's own `after_initialize`: the constructor calls it only when the app declares one.
          define_method(:initialize) do |*args, **kwargs, &blk|
            # The outermost wrapper runs the chain once the constructor is done; an ancestor's, reached through
            # `super`, only passes on.
            outer = !@__runtime_initializing
            @__runtime_initializing = true
            prev_kind = Thread.current[:__rh_active_callback_kind]
            Thread.current[:__rh_active_callback_kind] = :after_initialize
            begin
              super(*args, **kwargs, &blk)
            ensure
              Thread.current[:__rh_active_callback_kind] = prev_kind
            end
            return unless outer
            @__runtime_initializing = false
            # Not on a loaded record's empty shell: the hydration factory runs them once its columns are set.
            __run_runtime_callbacks(:after_initialize) unless Thread.current[:__roundhouse_hydrating]
          end
        else
          # Rails runs callbacks in declaration order, and a gem's `include` comes before the app's own.
          define_method(kind) do
            __run_runtime_callbacks_once(kind) do
              next nil if self.class.__compiled_callback_skipped?(kind, :__all__)
              prev_kind = Thread.current[:__rh_active_callback_kind]
              Thread.current[:__rh_active_callback_kind] = kind
              begin
                super()
              ensure
                Thread.current[:__rh_active_callback_kind] = prev_kind
              end
            end
          end
        end
      end
    end

    def self.__compiled_callback_skipped?(kind, filter)
      skipped = @__skipped_compiled_callbacks && @__skipped_compiled_callbacks[kind]
      return true if skipped && (skipped.include?(:__all__) || skipped.include?(filter))
      superclass.respond_to?(:__compiled_callback_skipped?) && superclass.__compiled_callback_skipped?(kind, filter)
    end

    def self.__ensure_compiled_filter_wrapper!(filter)
      return unless filter.is_a?(Symbol)
      was_private = private_method_defined?(filter)
      return unless was_private || method_defined?(filter)
      __runtime_callbacks_module.module_eval do
        next if method_defined?(filter, false) || private_method_defined?(filter, false)
        define_method(filter) do |*args, **kwargs, &blk|
          active_kind = Thread.current[:__rh_active_callback_kind]
          return nil if active_kind && self.class.__compiled_callback_skipped?(active_kind, filter)
          super(*args, **kwargs, &blk)
        end
        private filter if was_private
      end
    end

    def self.__normalize_callback_kind(name, type)
      t = type.to_sym
      n = name.to_sym
      kind = (t == :before && n == :validate) ? :validate : :"#{t}_#{n}"
      raise ArgumentError, "roundhouse: callback #{name.inspect} (#{type.inspect}) is not supported at run time" unless RUNTIME_CALLBACKS.include?(kind)
      kind
    end

    def self.set_callback(name, *filter_list, **options, &block)
      type = if filter_list.first.is_a?(Symbol) && %i[before after around].include?(filter_list.first)
        filter_list.shift
      else
        :before
      end
      kind = __normalize_callback_kind(name, type)
      return nil if filter_list.empty? && block.nil?
      prepend_entry = options.delete(:prepend)
      __register_runtime_callback(kind, filter_list, options, block, prepend: !!prepend_entry)
      nil
    end

    def self.skip_callback(name, *filter_list, **options)
      unknown = options.keys - %i[raise]
      raise ArgumentError, "roundhouse: skip_callback option #{unknown.inspect} is not supported at run time" unless unknown.empty?
      raise_if_missing = options.fetch(:raise, true)
      type = if filter_list.first.is_a?(Symbol) && %i[before after around].include?(filter_list.first)
        filter_list.shift
      else
        :before
      end
      kind = __normalize_callback_kind(name, type)
      changed = false
      if filter_list.empty?
        if @__runtime_callbacks && @__runtime_callbacks[kind] && !@__runtime_callbacks[kind].empty?
          @__runtime_callbacks[kind].clear
          changed = true
        end
        if @__prepended_runtime_callbacks && @__prepended_runtime_callbacks[kind] && !@__prepended_runtime_callbacks[kind].empty?
          @__prepended_runtime_callbacks[kind].clear
          changed = true
        end
        ((@__skipped_compiled_callbacks ||= {})[kind] ||= []) << :__all__
        __ensure_callback_hook!(kind)
        changed = true
      else
        effective_runtime = __runtime_callbacks_for(kind).map(&:first)
        has_compiled_hook = kind == :after_initialize || method_defined?(kind) || private_method_defined?(kind)
        filter_list.each do |filter|
          in_runtime = effective_runtime.include?(filter)
          in_compiled = has_compiled_hook && filter.is_a?(Symbol) && (method_defined?(filter) || private_method_defined?(filter))
          if !in_runtime && !in_compiled
            raise ArgumentError, "Callback #{filter.inspect} has not been defined" if raise_if_missing
            next
          end
          if @__runtime_callbacks && @__runtime_callbacks[kind]
            before_len = @__runtime_callbacks[kind].length
            @__runtime_callbacks[kind].reject! { |callback, _| callback == filter }
            changed = true if @__runtime_callbacks[kind].length != before_len
          end
          if @__prepended_runtime_callbacks && @__prepended_runtime_callbacks[kind]
            before_len = @__prepended_runtime_callbacks[kind].length
            @__prepended_runtime_callbacks[kind].reject! { |callback, _| callback == filter }
            changed = true if @__prepended_runtime_callbacks[kind].length != before_len
          end
          if in_runtime && superclass.respond_to?(:__runtime_callbacks_for) && superclass.__runtime_callbacks_for(kind).any? { |cb, _| cb == filter }
            ((@__skipped_runtime_callbacks ||= {})[kind] ||= []) << filter
            changed = true
          end
          if in_compiled
            list = ((@__skipped_compiled_callbacks ||= {})[kind] ||= [])
            list << filter unless list.include?(filter)
            __ensure_callback_hook!(kind)
            __ensure_compiled_filter_wrapper!(filter)
            changed = true
          end
        end
      end
      ActiveRecord::Base.__bump_runtime_callbacks_version! if changed
      nil
    end

    # Rails' `scope`: the body runs on the class, and a nil or false answer is the whole table.
    def self.scope(name, body, &block)
      raise ArgumentError, "roundhouse: a scope's extension block is not supported at run time" if block
      define_singleton_method(name) do |*args, **kwargs|
        # Not only a Proc: Rails calls any body that answers `call`.
        answer = body.respond_to?(:to_proc) ? instance_exec(*args, **kwargs, &body) : body.call(*args, **kwargs)
        answer || all
      end
      # Rails forwards a relation's call of the scope to the model under the relation's `scoping`, so the scope
      # starts from the relation's conditions (`Article.where(…).published`). Not over a Relation method of the name.
      return if Relation.method_defined?(name) && !Relation.instance_variable_get(:@__runtime_scopes)&.include?(name)
      (Relation.instance_variable_get(:@__runtime_scopes) || Relation.instance_variable_set(:@__runtime_scopes, [])) << name
      Relation.define_method(name) do |*args, **kwargs|
        target = model
        raise NoMethodError, "undefined method '#{name}' for an instance of ActiveRecord::Relation" unless target.respond_to?(name)
        scoping { target.public_send(name, *args, **kwargs) }
      end
    end

    def self.__runtime_callbacks_module
      @__runtime_callbacks_module ||= Module.new.tap do |mod|
        prepend(mod)
        singleton_class.prepend(__runtime_hydration_module)
      end
    end

    # Rails fires `after_initialize` on a loaded record after its columns are set, as `from_row` / `from_stmt`
    # set them after `new`.
    def self.__runtime_hydration_module
      Module.new do
        %i[from_row from_stmt].each do |factory|
          define_method(factory) do |*args, **kwargs, &blk|
            was = Thread.current[:__roundhouse_hydrating]
            Thread.current[:__roundhouse_hydrating] = true
            record = begin
              super(*args, **kwargs, &blk)
            ensure
              Thread.current[:__roundhouse_hydrating] = was
            end
            record.__run_runtime_callbacks(:after_initialize) if record.is_a?(ActiveRecord::Base) && !was
            record
          end
        end
      end
    end

    NO_RUNTIME_CALLBACKS = [].freeze

    def self.__runtime_callbacks_version
      @__runtime_callbacks_version ||= 0
    end

    def self.__bump_runtime_callbacks_version!
      @__runtime_callbacks_version = (@__runtime_callbacks_version || 0) + 1
    end

    def self.__runtime_callbacks_for(kind)
      own_pre = @__prepended_runtime_callbacks ? @__prepended_runtime_callbacks[kind] : []
      own_post = @__runtime_callbacks ? @__runtime_callbacks[kind] : []
      base = superclass.respond_to?(:__runtime_callbacks_for) ? superclass.__runtime_callbacks_for(kind) : []
      combined = own_pre + base + own_post
      skipped = @__skipped_runtime_callbacks && @__skipped_runtime_callbacks[kind]
      skipped && !skipped.empty? ? combined.reject { |cb, _| skipped.include?(cb) } : combined
    end

    def self.__resolved_runtime_callbacks_for(kind)
      ver = ActiveRecord::Base.__runtime_callbacks_version
      if @__resolved_runtime_callbacks_ver != ver
        @__resolved_runtime_callbacks = {}
        @__resolved_runtime_callbacks_ver = ver
      end
      cached = @__resolved_runtime_callbacks[kind]
      return cached unless cached.nil?
      chain = __runtime_callbacks_for(kind)
      resolved = if chain.empty?
        NO_RUNTIME_CALLBACKS
      else
        # An ancestor's symbol registered again below is the one entry, at its later place.
        chain.each_with_index.reject { |(cb, _), i| cb.is_a?(Symbol) && chain[(i + 1)..].any? { |(later, _)| later == cb } }.map(&:first).freeze
      end
      @__resolved_runtime_callbacks[kind] = resolved
    end

    # The subclass's wrapper runs the whole chain, its ancestors' entries first; an ancestor's own wrapper, reached
    # through `super`, only passes on, or its entries would run again.
    def __run_runtime_callbacks_once(kind)
      running = (@__runtime_callbacks_running ||= [])
      return yield if running.include?(kind)
      running << kind
      begin
        __run_runtime_callbacks(kind)
        yield
      ensure
        running.delete(kind)
      end
    end

    def __run_runtime_callbacks(kind)
      chain = self.class.__resolved_runtime_callbacks_for(kind)
      return if chain.empty?
      chain.each do |callback, options|
        next unless __runtime_callback_condition(options)
        __call_runtime_callback(callback, kind)
      end
    end

    # Rails hands a Proc that takes an argument the record, runs one that takes none on it, and calls a callback
    # object's method of the callback's name with the record.
    def __call_runtime_callback(callback, kind = nil)
      return send(callback) if callback.is_a?(Symbol) || callback.is_a?(String)
      return callback.public_send(kind, self) unless callback.is_a?(Proc) || kind.nil?
      callback.arity.zero? ? instance_exec(&callback) : instance_exec(self, &callback)
    end

    def __runtime_callback_condition(options)
      check = ->(c) { __call_runtime_callback(c) }
      Array(options[:if]).all?(&check) && Array(options[:unless]).none?(&check)
    end
  end
end
