# frozen_string_literal: true
# CRuby/JRuby I18n integration for `ActiveSupport::NumberHelper`: reads
# `I18n.locale` when `:locale` is omitted and resolves `number.*` format
# tables from the app's loaded I18n catalog (e.g. `rails-i18n` or
# `config/locales/*.yml`).
require_relative "i18n_locale" if File.exist?(File.expand_path("i18n_locale.rb", __dir__))

module ActiveSupport
  module NumberHelper
    I18N_MISSING = "__roundhouse_number_i18n_missing__"

    class << self
      alias_method :_shared_locale_profile, :locale_profile
      alias_method :_shared_register_locale, :register_locale
    end

    def self.register_locale(locale, *args, **kwargs)
      (@explicit_locales ||= {})[locale.to_sym] = true
      _shared_register_locale(locale, *args, **kwargs)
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

    def self._i18n_profile_for(locale)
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
      return nil unless any_found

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

      {
        format: { separator: eff_sep, delimiter: eff_delim },
        currency: currency,
        percentage: percentage,
        precision: precision,
        human: base[:human],
      }
    end

    def self.locale_profile(options)
      explicit = options.key?(:locale) && !options[:locale].nil?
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
  end
end
