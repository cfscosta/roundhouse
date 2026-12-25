# frozen_string_literal: true
# CRuby/JRuby I18n integration for `ActiveSupport::NumberHelper`: reads
# `I18n.locale` when `:locale` is omitted and resolves `number.*` format
# tables from the app's loaded I18n catalog (e.g. `rails-i18n` or
# `config/locales/*.yml`).
require_relative "i18n_locale" if File.exist?(File.expand_path("i18n_locale.rb", __dir__))

if defined?(::I18n) && ::I18n.respond_to?(:available_named)
  module ::I18n
    class << self
      alias_method :_rh_shared_available_named, :available_named unless method_defined?(:_rh_shared_available_named)

      # O(1) RCU Hash index for frozen `config_available_locales` arrays on CRuby.
      # Falls back to linear scan whenever a custom config returns a mutable Array.
      def available_named(name)
        list = config_available_locales
        if list.frozen?
          cache = @_rh_avail_map_cache
          return cache[1][name] if cache && cache[0].equal?(list)
          map = {}
          i = 0
          n = list.length
          while i < n
            l = list[i]
            s = l.to_s
            map[s.frozen? ? s : s.dup.freeze] = l unless map.key?(s)
            i += 1
          end
          map.freeze
          @_rh_avail_map_cache = [list, map].freeze
          return map[name]
        end
        _rh_shared_available_named(name)
      end
    end
  end
end

module ActiveSupport
  module NumberHelper
    I18N_MISSING = "__roundhouse_number_i18n_missing__"
    I18N_PROFILE_MISS = :__rh_i18n_profile_miss__
    I18N_PROFILE_CACHE_CAP = 128
    EMPTY_OPTIONS = {}.freeze
    DECIMAL_BODY_RE = /\A[+-]?(?:\d+\.?\d*|\.\d+)\z/.freeze

    class << self
      alias_method :_shared_locale_profile, :locale_profile
      alias_method :_shared_register_locale, :register_locale
      alias_method :_shared_number_to_delimited, :number_to_delimited
    end

    # Single-pass Regexp validation replacing the shared character-by-character
    # `value[index, 1].to_s` loop. Matches the shared helper on whitespace,
    # signs, single decimal point, and rejecting e/E/d/D exponents.
    def self.valid_decimal_string?(text)
      return false unless text.is_a?(String) && text.valid_encoding?
      return true if DECIMAL_BODY_RE.match?(text)
      stripped = text.strip
      !stripped.empty? && DECIMAL_BODY_RE.match?(stripped)
    rescue Encoding::CompatibilityError, ArgumentError
      false
    end

    # Internal read-only option normalization that avoids allocating a Hash when
    # `options` is nil, empty, or already exclusively Symbol-keyed without a
    # default value or default_proc.
    def self._symbolize_options_ro(options)
      return EMPTY_OPTIONS if options.nil? || (options.is_a?(Hash) && options.empty?)
      if options.is_a?(Hash) && options.default.nil? && options.default_proc.nil?
        all_sym = true
        options.each_key do |k|
          unless k.is_a?(Symbol)
            all_sym = false
            break
          end
        end
        return options if all_sym
      end
      symbolize_options(options)
    end
    private_class_method :_symbolize_options_ro

    # Preserve fresh mutable Hash ownership for callers such as
    # `ActionView::Helpers::NumberHelper.delegate_number_helper_method` that
    # call `normalized.delete(:raise)` on the returned Hash.
    def self.symbolize_options(options)
      return {} if options.nil? || (options.is_a?(Hash) && options.empty?)
      if options.is_a?(Hash) && options.default.nil? && options.default_proc.nil?
        all_sym = true
        options.each_key do |k|
          unless k.is_a?(Symbol)
            all_sym = false
            break
          end
        end
        return options.dup if all_sym
      end
      normalized = {}
      options.each do |key, value|
        symbol = if key.is_a?(Symbol)
          key
        elsif key.is_a?(String)
          key.to_sym
        else
          raise ArgumentError, "number option keys must be Symbols or Strings"
        end
        normalized[symbol] = value
      end
      normalized
    end

    def self.register_locale(locale, *args, **kwargs)
      (@explicit_locales ||= {})[locale.to_sym] = true
      @_rh_i18n_profile_cache = nil
      _shared_register_locale(locale, *args, **kwargs)
    end

    def self._deep_freeze_profile(obj)
      if obj.is_a?(Hash)
        obj.each_value { |v| _deep_freeze_profile(v) }
        obj.freeze
      elsif obj.is_a?(String)
        obj.freeze
      else
        obj
      end
    end

    def self._i18n_decode_opaque(fields)
      return nil unless fields.is_a?(Array) && !fields.empty?
      case fields[0].to_s
      when "I" then fields[1].to_s.to_i
      when "F" then fields[1].to_s.to_f
      when "B" then fields[1].to_s == "true"
      else nil
      end
    end

    def self._i18n_lookup(key, locale)
      return nil unless defined?(::I18n)
      if ::I18n.respond_to?(:runtime_leaves) && ::I18n.respond_to?(:runtime_chain)
        leaves = ::I18n.runtime_leaves
        opaque = ::I18n.respond_to?(:runtime_opaque) ? ::I18n.runtime_opaque : {}
        loc = ::I18n.respond_to?(:locale_name) ? ::I18n.locale_name(locale) : locale.to_s
        ::I18n.runtime_chain(loc).each do |l|
          full = "#{l}.#{key}"
          return leaves[full] if leaves.key?(full)
          return _i18n_decode_opaque(opaque[full]) if opaque.key?(full)
        end
        return nil
      end
      return nil unless ::I18n.respond_to?(:t)
      val = ::I18n.t(key, locale: locale, default: I18N_MISSING)
      val == I18N_MISSING ? nil : val
    rescue StandardError
      nil
    end

    def self._i18n_catalog_cache_key(locale)
      return nil unless defined?(::I18n) && ::I18n.respond_to?(:runtime_leaves) && ::I18n.respond_to?(:runtime_chain)
      leaves = ::I18n.runtime_leaves
      opaque = ::I18n.respond_to?(:runtime_opaque) ? ::I18n.runtime_opaque : EMPTY_OPTIONS
      chains = ::I18n.respond_to?(:runtime_chains) ? ::I18n.runtime_chains : EMPTY_OPTIONS
      env = defined?(::I18nHost) && ::I18nHost.respond_to?(:env_name) ? ::I18nHost.env_name : ""
      cfg = defined?(::I18nHost) && ::I18nHost.respond_to?(:config_name) ? ::I18nHost.config_name : ""
      enforce = ::I18n.respond_to?(:enforce_available_locales) ? ::I18n.enforce_available_locales : true
      [locale, env, cfg, enforce, leaves.object_id, leaves.size, opaque.object_id, opaque.size, chains.object_id, chains.size]
    end

    def self._i18n_profile_for(locale)
      # Enforce active I18n.config locale availability before touching the cache
      # so a restricted config (e.g. English-only) neither poisons the cache with
      # a miss nor bypasses rejection via an entry cached under another config.
      if defined?(::I18n) && ::I18n.respond_to?(:locale_name)
        begin
          ::I18n.locale_name(locale)
        rescue StandardError
          return nil
        end
      end
      cache_key = _i18n_catalog_cache_key(locale)
      if cache_key
        cache = @_rh_i18n_profile_cache
        if cache && cache.key?(cache_key)
          hit = cache[cache_key]
          return hit.equal?(I18N_PROFILE_MISS) ? nil : hit
        end
      end

      base = @locale_formats[DEFAULT_LOCALE]
      base_fmt = base[:format] || { separator: ".", delimiter: "," }
      base_cur = base[:currency] || { unit: "$", format: "%u%n", negative_format: "-%u%n", separator: ".", delimiter: ",", precision: 2 }
      base_pct = base[:percentage] || { delimiter: "", format: "%n%" }
      base_prec = base[:precision] || { delimiter: "" }
      sep = _i18n_lookup("number.format.separator", locale)
      delim = _i18n_lookup("number.format.delimiter", locale)
      cur_unit = _i18n_lookup("number.currency.format.unit", locale)
      cur_fmt = _i18n_lookup("number.currency.format.format", locale)
      cur_neg = _i18n_lookup("number.currency.format.negative_format", locale)
      cur_sep = _i18n_lookup("number.currency.format.separator", locale)
      cur_delim = _i18n_lookup("number.currency.format.delimiter", locale)
      cur_prec = _i18n_lookup("number.currency.format.precision", locale)
      cur_sig = _i18n_lookup("number.currency.format.significant", locale)
      cur_strip = _i18n_lookup("number.currency.format.strip_insignificant_zeros", locale)
      pct_delim = _i18n_lookup("number.percentage.format.delimiter", locale)
      pct_fmt = _i18n_lookup("number.percentage.format.format", locale)
      pct_prec = _i18n_lookup("number.percentage.format.precision", locale)
      prec_delim = _i18n_lookup("number.precision.format.delimiter", locale)
      prec_prec = _i18n_lookup("number.precision.format.precision", locale)

      any_found = !(sep.nil? && delim.nil? && cur_unit.nil? && cur_fmt.nil? && cur_neg.nil? &&
                    cur_sep.nil? && cur_delim.nil? && cur_prec.nil? && cur_sig.nil? && cur_strip.nil? &&
                    pct_delim.nil? && pct_fmt.nil? && pct_prec.nil? && prec_delim.nil? && prec_prec.nil?)
      profile = if any_found
        eff_sep = (sep || base_fmt[:separator]).to_s
        eff_delim = (delim || base_fmt[:delimiter]).to_s
        currency = base_cur.merge(
          separator: (cur_sep || eff_sep).to_s,
          delimiter: (cur_delim || eff_delim).to_s
        )
        currency[:unit] = cur_unit.to_s unless cur_unit.nil?
        unless cur_fmt.nil?
          currency[:format] = cur_fmt.to_s
          currency[:negative_format] = "-#{cur_fmt}" if cur_neg.nil?
        end
        currency[:negative_format] = cur_neg.to_s unless cur_neg.nil?
        currency[:precision] = cur_prec.to_i unless cur_prec.nil?
        currency[:significant] = cur_sig unless cur_sig.nil?
        currency[:strip_insignificant_zeros] = cur_strip unless cur_strip.nil?

        percentage = base_pct.dup
        percentage[:delimiter] = pct_delim.to_s unless pct_delim.nil?
        percentage[:format] = pct_fmt.to_s unless pct_fmt.nil?
        percentage[:precision] = pct_prec.to_i unless pct_prec.nil?

        precision = base_prec.dup
        precision[:delimiter] = prec_delim.to_s unless prec_delim.nil?
        precision[:precision] = prec_prec.to_i unless prec_prec.nil?

        _deep_freeze_profile({
          format: { separator: eff_sep, delimiter: eff_delim },
          currency: currency,
          percentage: percentage,
          precision: precision,
          human: base[:human],
        })
      end

      if cache_key
        prev = @_rh_i18n_profile_cache
        next_cache = (prev && prev.size < I18N_PROFILE_CACHE_CAP) ? prev.dup : {}
        next_cache[cache_key.freeze] = profile.nil? ? I18N_PROFILE_MISS : profile
        @_rh_i18n_profile_cache = next_cache.freeze
      end
      profile
    end

    def self.locale_profile(options)
      explicit = !options.nil? && !options.empty? && options.key?(:locale) && !options[:locale].nil?
      locale = if explicit
        options[:locale]
      elsif defined?(::I18n) && ::I18n.respond_to?(:locale) && !::I18n.locale.nil?
        ::I18n.locale
      else
        DEFAULT_LOCALE
      end
      locale = locale.to_sym if locale.is_a?(String)
      registered = @locale_formats[locale]
      if !registered.nil? && (locale != DEFAULT_LOCALE || (@explicit_locales && @explicit_locales[locale]))
        return registered
      end
      from_i18n = _i18n_profile_for(locale)
      return from_i18n unless from_i18n.nil?
      return registered unless registered.nil?
      return @locale_formats[DEFAULT_LOCALE] unless explicit
      raise ArgumentError, "unsupported number locale: #{locale}"
    end

    def self._cruby_group_integer_digits(str, delimiter)
      return str if delimiter.empty?
      neg = str.getbyte(0) == 45
      start_pos = neg ? 1 : 0
      digits_len = str.bytesize - start_pos
      return str if digits_len <= 3
      groups = (digits_len - 1) / 3
      out = String.new(capacity: str.bytesize + groups * delimiter.bytesize)
      out << "-" if neg
      head = digits_len % 3
      head = 3 if head == 0
      out << str.byteslice(start_pos, head)
      pos = start_pos + head
      total = str.bytesize
      while pos < total
        out << delimiter << str.byteslice(pos, 3)
        pos += 3
      end
      out
    end

    # Fast-path number_to_delimited for Integers, Floats, BigDecimals, and
    # decimal Strings without a custom `:delimiter_pattern`: skips `split(".")`
    # and the shared O(N^2) string-prepend loop while keeping locale validation
    # and edge-case semantics identical to the shared implementation.
    def self.number_to_delimited(number, options = EMPTY_OPTIONS)
      return nil if number.nil?
      if number.instance_of?(Integer) && (options.nil? || (options.is_a?(Hash) && options.empty?))
        return number.to_s if number >= -999 && number <= 999
        delim = locale_profile(EMPTY_OPTIONS)[:format][:delimiter].to_s
        return _cruby_group_integer_digits(number.to_s, delim)
      end
      opts = _symbolize_options_ro(options.nil? ? EMPTY_OPTIONS : options)
      return _shared_number_to_delimited(number, opts) if opts[:delimiter_pattern]
      return number.to_s if number.is_a?(String) && !valid_decimal_string?(number)
      formats = locale_format(opts)
      separator = opts.fetch(:separator, formats[:separator]).to_s
      delimiter = opts.fetch(:delimiter, formats[:delimiter]).to_s
      value = decimal_input(number).to_s
      return _shared_number_to_delimited(number, opts) unless value.ascii_only?
      sign = ""
      first = value.getbyte(0)
      if first == 45 || first == 43
        sign = first == 45 ? "-" : "+"
        value = value.byteslice(1, value.bytesize - 1)
      end
      dot = value.index(".")
      if dot
        return _shared_number_to_delimited(number, opts) if value.index(".", dot + 1)
        integer = _cruby_group_integer_digits(value.byteslice(0, dot), delimiter)
        if dot + 1 < value.bytesize
          frac = value.byteslice(dot + 1, value.bytesize - dot - 1)
          "#{sign}#{integer}#{separator}#{frac}"
        else
          sign.empty? ? integer : "#{sign}#{integer}"
        end
      else
        integer = _cruby_group_integer_digits(value, delimiter)
        sign.empty? ? integer : "#{sign}#{integer}"
      end
    end
  end
end
