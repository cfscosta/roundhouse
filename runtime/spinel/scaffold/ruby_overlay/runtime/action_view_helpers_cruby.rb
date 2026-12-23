# frozen_string_literal: true
# CRuby-only spellings of five shared ViewHelpers hot paths.
#
# The shared bodies are written in the one shape every target emitter
# lowers (see the comments on `boolean_attr?` and `needs_url_escape?`
# in action_view/view_helpers.rb): `||` chains of `==` / `include?`, and
# `out = out + ...` concatenation. Under CRuby those are 45 comparisons
# per attribute, 32 scans per URL value, and a new String per attribute
# appended; every sidebar room link goes through them all. Same output.
module ActionView
  module ViewHelpers
    # Rails' BOOLEAN_ATTRIBUTES — the shared `boolean_attr?` chain, as a set.
    BOOLEAN_ATTRIBUTE_SET = %w[
      allowfullscreen allowpaymentrequest async autofocus autoplay checked
      compact controls declare default defaultchecked defaultmuted
      defaultselected defer disabled enabled formnovalidate hidden
      indeterminate inert ismap itemscope loop multiple muted nohref
      nomodule noresize noshade novalidate nowrap open pauseonexit
      playsinline pubdate readonly required reversed scoped seamless
      selected sortable truespeed typemustmatch visible
    ].to_h { |name| [name, true] }.freeze

    def self.boolean_attr?(name)
      BOOLEAN_ATTRIBUTE_SET.key?(name)
    end

    # One scan with the pattern the gsub that follows uses.
    def self.needs_url_escape?(s)
      s.match?(URL_ESCAPE_PATTERN)
    end

    # The shared `xml_name_escape`'s rule, with anchored regexps the
    # shared body cannot use (its patterns are the shared constants): a
    # valid name answers after one `match?` and no new String.
    XML_NAME_SAFE = /\A[@:A-Z_a-z][@:A-Z_a-z.0-9-]*\z/
    XML_NAME_BLANK = /\A[\t\n\x0b\f\r ]*\z/

    def self.xml_name_escape(name)
      return name if name.match?(XML_NAME_SAFE)
      return "" if name.match?(XML_NAME_BLANK)
      name[0].gsub(XML_NAME_INVALID_START, "_") + name[1..].gsub(XML_NAME_INVALID_CHAR, "_")
    end

    # The shared `escape_segment`'s bytes: the unreserved ones, the
    # sub-delims, `:` and `@` as they are, every other byte as `%XX`.
    # A segment with nothing to escape (an id, a signed id) is one copy;
    # the rest is one `gsub` over the bytes, where the shared body adds two
    # new Strings per byte.
    SEGMENT_PLAIN = /\A[0-9A-Za-z\-._~!$&'()*+,;=:@]*\z/
    SEGMENT_ESCAPED_BYTE = /[^0-9A-Za-z\-._~!$&'()*+,;=:@]/n
    SEGMENT_PERCENT = (0..255).map { |b| format("%%%02X", b).freeze }.freeze

    def self.escape_segment(s)
      return "" if s.empty?
      # A plain String copy, as the shared body answers, even for a subclass in (an html_safe buffer stays unsafe).
      return String.new(s).force_encoding(Encoding::UTF_8) if s.ascii_only? && s.match?(SEGMENT_PLAIN)
      s.b.gsub(SEGMENT_ESCAPED_BYTE) { |byte| SEGMENT_PERCENT[byte.ord] }.force_encoding(Encoding::UTF_8)
    end

    # An attribute's escaped name depends on its key alone, and an app writes
    # the same few names on every row: each is kept, per key, in a frozen Hash
    # that a miss replaces whole (a lost race only recomputes), up to
    # ATTRIBUTE_NAMES_CAP keys. Only Symbols and UTF-8 or ASCII Strings are
    # kept; a String key is copied frozen, so a caller changing its own
    # String afterwards meets a miss, not the old name. Only such a key is
    # looked up: a String subclass equal to a kept key is a Hash hit by
    # content, and its own `to_s` names it.
    ATTRIBUTE_NAMES_CAP = 512

    def self.attribute_name_key?(k)
      k.instance_of?(Symbol) || (k.instance_of?(String) && (k.encoding == Encoding::UTF_8 || k.ascii_only?))
    end

    def self.attribute_name(k)
      kept = attribute_name_key?(k)
      names = @rh_attribute_names
      if kept
        name = names && names[k]
        return name unless name.nil?
      end
      name = xml_name_escape(k.to_s)
      if kept && (names.nil? || names.size < ATTRIBUTE_NAMES_CAP)
        name = name.frozen? ? name : name.dup.freeze
        @rh_attribute_names = (names || {}).merge((k.is_a?(String) ? k.dup.freeze : k) => name).freeze
      end
      name
    end

    # A nested `data:` / `aria:` name, kept the same way per outer and inner key.
    def self.nested_attribute_name(k, inner_k)
      kept = attribute_name_key?(k) && attribute_name_key?(inner_k)
      names = @rh_nested_attribute_names
      if kept
        inner = names && names[k]
        name = inner && inner[inner_k]
        return name unless name.nil?
      end
      name = xml_name_escape(k.to_s + "-" + inner_k.to_s.tr("_", "-"))
      if kept &&
         (names.nil? || names.size < ATTRIBUTE_NAMES_CAP) && (inner.nil? || inner.size < ATTRIBUTE_NAMES_CAP)
        name = name.frozen? ? name : name.dup.freeze
        kept_inner = (inner || {}).merge((inner_k.is_a?(String) ? inner_k.dup.freeze : inner_k) => name).freeze
        @rh_nested_attribute_names = (names || {}).merge((k.is_a?(String) ? k.dup.freeze : k) => kept_inner).freeze
      end
      name
    end

    def self.render_attrs(attrs)
      return "" if attrs.empty?
      out = +""
      attrs.each do |k, v|
        next if v.nil?
        name = attribute_name(k)
        # A blank name is no attribute, as in the shared body.
        next if name.empty?
        if v.is_a?(Hash) && name == "class"
          out << " class=\"" << attr_escape(v.filter_map { |ck, cv| ck.to_s if cv && !ck.to_s.empty? }.join(" ")) << "\""
        elsif v.is_a?(Hash)
          v.each do |inner_k, inner_v|
            next if inner_v.nil?
            inner_name = nested_attribute_name(k, inner_k)
            next if inner_name.empty?
            out << " " << inner_name << "=\"" << attr_escape(inner_v.to_s) << "\""
          end
        elsif boolean_attr?(name)
          out << " " << name << "=\"" << name << "\"" unless v == false
        else
          out << " " << name << "=\"" << attr_escape(attr_value_text(name, v)) << "\""
        end
      end
      out
    end

    DYNAMIC_INPUT_TYPES = {
      "text_field" => "text",
      "url_field" => "url",
      "email_field" => "email",
      "number_field" => "number",
      "range_field" => "range",
      "search_field" => "search",
      "telephone_field" => "tel",
      "color_field" => "color",
      "datetime_local_field" => "datetime-local",
      "date_field" => "date",
      "hidden_field" => "hidden",
      "password_field" => "password",
      "file_field" => "file"
    }.freeze

    def self.form_field_name(model_name, field_str, multiple: false)
      base = model_name.empty? ? field_str : "#{model_name}[#{field_str}]"
      multiple ? "#{base}[]" : base
    end

    def self.form_field_id(id_prefix, model_name, field_str)
      sanitized_obj = model_name.gsub(/\]\[|[^-a-zA-Z0-9:.]/, "_").sub(/_$/, "")
      sanitized_field = field_str.sub(/\?\z/, "").gsub(/\]\[|[^-a-zA-Z0-9:.]/, "_").sub(/_$/, "")
      parts = []
      parts << id_prefix unless id_prefix.empty?
      parts << sanitized_obj unless sanitized_obj.empty?
      parts << sanitized_field unless sanitized_field.empty?
      parts.join("_")
    end

    def self.form_opt_key?(opts, sym_key)
      opts.key?(sym_key) || opts.key?(sym_key.to_s)
    end

    def self.form_opt_pop(opts, sym_key)
      return opts.delete(sym_key) if opts.key?(sym_key)
      opts.delete(sym_key.to_s)
    end

    def self.form_read_record_value(record, field_str)
      # Never read from a Hash (e.g. `fields_for :credentials` where the nested
      # object is a stored credentials Hash — Rails keeps those fields write-only
      # and Hash methods like `#key`/`#size` are not form attributes).
      return nil if record.nil? || record.is_a?(Hash)
      sym = field_str.to_sym
      return nil unless record.respond_to?(sym)
      m = record.method(sym)
      return nil unless m.arity == 0 || m.arity == -1
      record.public_send(sym)
    end

    def self.form_builder_label_open(model_name, id_prefix, field, opts = {}, extra_opts = nil)
      field_str = field.to_s
      attrs = opts.is_a?(Hash) ? opts.dup : {}
      attrs.merge!(extra_opts) if extra_opts.is_a?(Hash)
      unless form_opt_key?(attrs, :for)
        attrs[:for] = form_field_id(id_prefix, model_name, field_str)
      end
      "<label#{render_attrs(attrs)}>"
    end

    def self.form_builder_field(method_name, model_name, id_prefix, record, field, rest_args = [])
      field_str = field.to_s
      case method_name
      when "label"
        text = nil
        opts = {}
        if rest_args.length >= 2 && rest_args[1].is_a?(Hash)
          text = rest_args[0]
          opts = rest_args[1].dup
        elsif rest_args.length == 1
          if rest_args[0].is_a?(Hash)
            opts = rest_args[0].dup
          else
            text = rest_args[0]
          end
        end
        unless form_opt_key?(opts, :for)
          opts[:for] = form_field_id(id_prefix, model_name, field_str)
        end
        label_text = text.nil? ? ActiveSupport.humanize(field_str) : text.to_s
        rendered_text = (text.respond_to?(:html_safe?) && text.html_safe?) ? label_text : html_escape(label_text)
        "<label#{render_attrs(opts)}>#{rendered_text}</label>"
      when "text_area"
        opts = rest_args.last.is_a?(Hash) ? rest_args.last.dup : {}
        has_val = form_opt_key?(opts, :value)
        val = has_val ? form_opt_pop(opts, :value) : form_read_record_value(record, field_str)
        opts[:name] = form_field_name(model_name, field_str) unless form_opt_key?(opts, :name)
        opts[:id] = form_field_id(id_prefix, model_name, field_str) unless form_opt_key?(opts, :id)
        body = val.nil? ? "" : html_escape(val.to_s)
        "<textarea#{render_attrs(opts)}>\n#{body}</textarea>"
      when "select"
        choices = rest_args[0]
        options = rest_args[1].is_a?(Hash) ? rest_args[1].dup : {}
        html_opts = rest_args[2].is_a?(Hash) ? rest_args[2].dup : {}
        selected = form_opt_key?(options, :selected) ? form_opt_pop(options, :selected) : form_read_record_value(record, field_str)
        disabled_opt = form_opt_pop(options, :disabled)
        has_include_blank = form_opt_key?(options, :include_blank)
        include_blank = form_opt_pop(options, :include_blank)
        prompt = form_opt_pop(options, :prompt)
        include_hidden = form_opt_key?(options, :include_hidden) ? form_opt_pop(options, :include_hidden) : true
        form_opt_pop(options, :object)
        form_opt_pop(options, :index)
        form_opt_pop(options, :namespace)
        # Remaining non-behavioral keys passed in the 2nd hash (e.g. `f.select f, choices, required: true`)
        # flow into HTML attributes without overriding explicit `html_opts`.
        options.each do |k, v|
          html_opts[k] = v unless form_opt_key?(html_opts, k.to_sym)
        end
        multiple = !!(html_opts[:multiple] || html_opts["multiple"])
        html_opts[:name] = form_field_name(model_name, field_str, multiple: multiple) unless form_opt_key?(html_opts, :name)
        html_opts[:id] = form_field_id(id_prefix, model_name, field_str) unless form_opt_key?(html_opts, :id)
        out = +""
        if multiple && include_hidden
          name_val = html_opts[:name] || html_opts["name"]
          hidden_attrs = { name: name_val.to_s, type: "hidden", value: "", autocomplete: "off" }
          disabled_attr = html_opts[:disabled] || html_opts["disabled"]
          hidden_attrs[:disabled] = disabled_attr if disabled_attr
          out << "<input" << render_attrs(hidden_attrs) << " />"
        end
        out << "<select" << render_attrs(html_opts) << ">"
        if prompt && (selected.nil? || selected.to_s.empty?)
          prompt_text = prompt == true ? "Please select" : prompt.to_s
          out << "<option value=\"\">" << html_escape(prompt_text) << "</option>"
        end
        required_attr = !!(html_opts[:required] || html_opts["required"])
        size_attr = html_opts[:size] || html_opts["size"]
        single_row = size_attr.nil? || size_attr.to_i <= 1
        effective_blank = if has_include_blank
          include_blank
        elsif required_attr && !multiple && single_row && !prompt
          true
        else
          false
        end
        if effective_blank
          blank_text = effective_blank == true ? "" : html_escape(effective_blank.to_s)
          out << "<option value=\"\" label=\" \">" << blank_text << "</option>"
        end
        if choices.is_a?(String)
          out << choices
        elsif choices.respond_to?(:each)
          selected_list = selected.is_a?(Array) ? selected.map(&:to_s) : nil
          disabled_list = disabled_opt.is_a?(Array) ? disabled_opt.map(&:to_s) : nil
          choices.each do |item|
            if item.is_a?(Array)
              opt_text = item[0]
              opt_val = item.length > 1 ? item[1] : item[0]
              opt_attrs = item[2].is_a?(Hash) ? item[2].dup : {}
            else
              opt_text = item
              opt_val = item
              opt_attrs = {}
            end
            val_str = opt_val.to_s
            is_selected = selected_list ? selected_list.include?(val_str) : (!selected.nil? && val_str == selected.to_s)
            is_disabled = disabled_list ? disabled_list.include?(val_str) : (!disabled_opt.nil? && val_str == disabled_opt.to_s)
            out << "<option"
            out << " selected=\"selected\"" if is_selected
            out << " disabled=\"disabled\"" if is_disabled
            out << " value=\"" << html_escape(val_str) << "\""
            out << render_attrs(opt_attrs) unless opt_attrs.empty?
            out << ">" << html_escape(opt_text.to_s) << "</option>"
          end
        end
        out << "</select>"
        out
      when "check_box"
        opts = rest_args[0].is_a?(Hash) ? rest_args[0].dup : {}
        checked_value = (rest_args.length > 1 ? rest_args[1] : "1").to_s
        unchecked_value = rest_args.length > 2 ? rest_args[2] : "0"
        include_hidden = form_opt_key?(opts, :include_hidden) ? form_opt_pop(opts, :include_hidden) : true
        name = form_opt_key?(opts, :name) ? (opts[:name] || opts["name"]) : form_field_name(model_name, field_str)
        opts[:name] = name unless form_opt_key?(opts, :name)
        opts[:id] = form_field_id(id_prefix, model_name, field_str) unless form_opt_key?(opts, :id)
        opts[:type] = "checkbox"
        opts[:value] = checked_value
        unless form_opt_key?(opts, :checked)
          v = form_read_record_value(record, field_str)
          is_checked = if v == true
            true
          elsif v.is_a?(Integer)
            v == checked_value.to_i && checked_value.match?(/\A-?\d+\z/)
          elsif !v.nil? && v != false
            v.to_s == checked_value
          else
            false
          end
          opts[:checked] = "checked" if is_checked
        end
        out = +""
        if include_hidden && !unchecked_value.nil?
          hidden_attrs = { name: name.to_s, type: "hidden", value: unchecked_value.to_s, autocomplete: "off" }
          disabled_attr = opts[:disabled] || opts["disabled"]
          hidden_attrs[:disabled] = disabled_attr if disabled_attr
          form_attr = opts[:form] || opts["form"]
          hidden_attrs[:form] = form_attr if form_attr
          out << "<input" << render_attrs(hidden_attrs) << " />"
        end
        out << "<input" << render_attrs(opts) << " />"
        out
      when "radio_button"
        tag_value = rest_args[0].to_s
        opts = rest_args[1].is_a?(Hash) ? rest_args[1].dup : {}
        opts[:type] = "radio"
        opts[:value] = tag_value
        opts[:name] = form_field_name(model_name, field_str) unless form_opt_key?(opts, :name)
        unless form_opt_key?(opts, :id)
          sanitized_val = tag_value.downcase.gsub(/\s/, "_").gsub(/[^-\w]/, "")
          opts[:id] = "#{form_field_id(id_prefix, model_name, field_str)}_#{sanitized_val}"
        end
        unless form_opt_key?(opts, :checked)
          v = form_read_record_value(record, field_str)
          opts[:checked] = "checked" if !v.nil? && v.to_s == tag_value
        end
        "<input#{render_attrs(opts)} />"
      else
        input_type = DYNAMIC_INPUT_TYPES[method_name]
        return "" unless input_type
        opts = rest_args.last.is_a?(Hash) ? rest_args.last.dup : {}
        valueless = (method_name == "password_field" || method_name == "file_field")
        has_val = form_opt_key?(opts, :value)
        val = has_val ? form_opt_pop(opts, :value) : (valueless ? nil : form_read_record_value(record, field_str))
        opts[:type] = input_type unless form_opt_key?(opts, :type)
        opts[:value] = val.to_s unless val.nil?
        multiple = !!(opts[:multiple] || opts["multiple"]) && method_name == "file_field"
        include_hidden = method_name == "file_field" && form_opt_key?(opts, :include_hidden) ? !!form_opt_pop(opts, :include_hidden) : false
        opts[:name] = form_field_name(model_name, field_str, multiple: multiple) unless form_opt_key?(opts, :name)
        opts[:id] = form_field_id(id_prefix, model_name, field_str) unless form_opt_key?(opts, :id)
        out = +""
        if multiple && include_hidden
          name_val = opts[:name] || opts["name"]
          hidden_attrs = { name: name_val.to_s, type: "hidden", value: "", autocomplete: "off" }
          disabled_attr = opts[:disabled] || opts["disabled"]
          hidden_attrs[:disabled] = disabled_attr if disabled_attr
          out << "<input" << render_attrs(hidden_attrs) << " />"
        end
        out << "<input" << render_attrs(opts) << " />"
        out
      end
    end

    # Evaluate a lazy CRuby `render layout:` block (or pass a pre-rendered
    # String / nil through) when a layout partial actually reaches `<%= yield %>`.
    def self.render_yield(value)
      value.is_a?(Proc) ? value.call.to_s : value.to_s
    end

    # Rails' `tag_options` for a single dynamic attribute: expand nested Hash
    # values (`data: { fact: "save" }`, `aria: { label: "x" }`, `class: { a: true }`)
    # through `render_attrs`, honor boolean attributes (`disabled: true/false`),
    # and coerce array/token values with `attr_value_text`.
    def self.tag_attr(key, value)
      return "" if value.nil?
      return render_attrs({ key => value }) if value.is_a?(Hash)
      name = attribute_name(key)
      return "" if name.empty?
      if boolean_attr?(name)
        value == false ? "" : " #{name}=\"#{name}\""
      else
        " #{name}=\"#{html_escape(attr_value_text(name, value))}\""
      end
    end

    # Rails' `text_area_tag`: omit default `:name`/`:id` when `opts` supplies
    # an explicit override so rendered `<textarea>` elements never carry
    # duplicate `id=` or `name=` attributes.
    def self.text_area_tag(name, content = nil, opts = {})
      name_s = name.to_s
      head = {}
      unless opts.is_a?(Hash) && (opts.key?(:name) || opts.key?("name"))
        head[:name] = name_s
      end
      unless opts.is_a?(Hash) && (opts.key?(:id) || opts.key?("id"))
        head[:id] = sanitize_to_id(name_s)
      end
      "<textarea#{render_attrs(head)}#{render_attrs(opts)}>\n#{html_escape(content.to_s)}</textarea>"
    end

    # Rails' `ActionView::Helpers::TextHelper#highlight`: highlight matching
    # phrases inside `text` (sanitized by default unless `sanitize: false`).
    def self.highlight(text, phrases, options = {}, &block)
      raw_text = text.to_s
      do_sanitize = options.is_a?(Hash) && options.key?(:sanitize) ? options[:sanitize] : true
      highlighter = (options.is_a?(Hash) && options[:highlighter]) || '<mark>\1</mark>'
      source = do_sanitize ? sanitize(raw_text).to_s : raw_text
      list = Array(phrases).compact.reject { |p| p.respond_to?(:empty?) && p.empty? }
      return SafeString.new(source) if source.empty? || list.empty?
      union = Regexp.union(list.map { |p| p.is_a?(Regexp) ? p : /#{Regexp.escape(p.to_s)}/i })
      re = /(#{union})/
      # Walk HTML tags vs text segments so plain `>` in text is never mistaken
      # for a tag boundary while markup tags remain untouched.
      highlighted = source.gsub(/(<[^>]*>)|([^<]+)/) do |seg|
        if Regexp.last_match(1)
          seg
        elsif block
          seg.gsub(re) { |match| block.call(match).to_s }
        else
          seg.gsub(re, highlighter.to_s)
        end
      end
      SafeString.new(highlighted)
    end

    def self.form_input_tag(ty, name, id, value_attr, opts)
      out = {}
      if opts.is_a?(Hash)
        opts.each do |k, v|
          out[k.to_s] = v
        end
      end
      if out.key?("type") && (out["type"].nil? || out["type"] == false)
        out.delete("type")
      end
      maxlength = out["maxlength"]
      size_attr = (!out.key?("size") && !maxlength.nil? && !maxlength.to_s.empty?) ? %( size="#{html_escape(maxlength.to_s)}") : ""
      type_attr = out.key?("type") ? "" : %( type="#{html_escape(ty)}")
      val_part = out.key?("value") ? "" : value_attr
      name_attr = (out.key?("name") || name.empty?) ? "" : %( name="#{html_escape(name)}")
      id_attr = (out.key?("id") || id.empty?) ? "" : %( id="#{html_escape(id)}")
      "<input#{render_attrs(out)}#{size_attr}#{type_attr}#{val_part}#{name_attr}#{id_attr} />"
    end

    def self.form_text_area_tag(name, id, escaped_body, opts)
      out = {}
      if opts.is_a?(Hash)
        opts.each do |k, v|
          out[k.to_s] = v
        end
      end
      body = if out.key?("value")
        raw_val = out.delete("value")
        raw_val.nil? ? "" : html_escape(raw_val.to_s)
      else
        escaped_body
      end
      if out.key?("size")
        size = out.delete("size")
        unless size.nil?
          parts = size.to_s.split("x", 2)
          out["cols"] = parts[0] unless out.key?("cols")
          out["rows"] = parts[1] if parts.length > 1 && !out.key?("rows")
        end
      end
      name_attr = (out.key?("name") || name.empty?) ? "" : %( name="#{html_escape(name)}")
      id_attr = (out.key?("id") || id.empty?) ? "" : %( id="#{html_escape(id)}")
      "<textarea#{render_attrs(out)}#{name_attr}#{id_attr}>\n#{body}</textarea>"
    end

    # Block-form `link_to(url, html_options = {}) { ... }` parity on CRuby:
    # when a block is passed, the first argument is the href and the second
    # is the html_options hash; the block's result becomes the link body.
    class << self
      alias_method :_rh_shared_link_to, :link_to
    end

    def self.link_to(text_or_href = nil, href_or_opts = nil, opts = EMPTY_HTML_OPTS, &block)
      if block_given?
        href = url_for(text_or_href).to_s
        given = href_or_opts.is_a?(Hash) ? href_or_opts : EMPTY_HTML_OPTS
        attrs = render_attrs(given)
        attrs = "#{attrs} href=\"#{attr_escape(href)}\"" unless given.key?(:href) || given.key?("href")
        body = yield.to_s
        "<a#{attrs}>#{html_escape(body)}</a>".html_safe
      else
        _rh_shared_link_to(text_or_href, href_or_opts, opts)
      end
    end
  end
end

module ActiveSupport
  if respond_to?(:present_in_zone)
    class << self
      alias_method :_rh_shared_present_in_zone, :present_in_zone

      def present_in_zone(t, zone)
        out = _rh_shared_present_in_zone(t, zone)
        out.instance_variable_set(:@__rh_time_zone_name, zone.name) unless out.frozen?
        out
      end
    end
  end

  if const_defined?(:TimeZone)
    module TimeZoneLocalNameTag
      def local(*args)
        out = super
        out.instance_variable_set(:@__rh_time_zone_name, @name) if out.is_a?(Time) && !out.frozen? && @name
        out
      end
    end

    class TimeZone
      # Rails' `ActiveSupport::TimeZone#local(year, month = 1, day = 1, hour = 0, min = 0, sec = 0, usec = 0)`:
      # resolves a civil wall-clock tuple in this zone and tags the resulting
      # `Time` with `@__rh_time_zone_name` so `t.time_zone` round-trips.
      def local(year, month = 1, day = 1, hour = 0, min = 0, sec = 0, usec = 0)
        whole_sec = sec.to_i
        nsec = (((sec - whole_sec) * 1_000_000_000) + (usec.to_f * 1_000)).round
        out = ActiveSupport.use_zone(@name) do
          ActiveSupport.local_time(year, month, day, hour, min, whole_sec, nsec)
        end
        out.instance_variable_set(:@__rh_time_zone_name, @name) unless out.frozen?
        out
      end unless method_defined?(:local)
    end

    TimeZone.prepend(TimeZoneLocalNameTag)
  end

  if const_defined?(:Inflector) && Inflector.respond_to?(:transliterate)
    module Inflector
      class << self
        alias_method :_rh_shared_transliterate, :transliterate

        # Normalize NFD combining marks (e.g. "c\u0327") to NFC ("ç") before
        # ASCII transliteration so decomposed diacritics map cleanly instead of
        # leaving "?" placeholders.
        def transliterate(string, replacement = "?")
          normalized = string.to_s
          normalized = normalized.unicode_normalize(:nfc) if normalized.encoding == Encoding::UTF_8 && normalized.valid_encoding?
          _rh_shared_transliterate(normalized, replacement)
        end
      end
    end
  end
end

module ActionView
  # Dynamic helper fallback for `Views::*` modules on CRuby when a template
  # calls `send(helper_name, ...)` (e.g. `send(:check_box_tag, ...)` or
  # `send(:radio_button_tag, ...)`). Consults the app-helper proxy first so app
  # overrides take precedence over framework helpers, matching static dispatch.
  module ViewDynamicDispatch
    def method_missing(name, *args, **kwargs, &block)
      if defined?(ActionController::Base) && ActionController::Base.respond_to?(:rh_app_helpers_proxy)
        proxy = ActionController::Base.rh_app_helpers_proxy
        return proxy.public_send(name, *args, **kwargs, &block) if proxy.respond_to?(name)
      end
      if ActionView::ViewHelpers.respond_to?(name)
        return ActionView::ViewHelpers.public_send(name, *args, **kwargs, &block)
      end
      super
    end

    def respond_to_missing?(name, include_private = false)
      (defined?(ActionController::Base) && ActionController::Base.respond_to?(:rh_app_helpers_proxy) && ActionController::Base.rh_app_helpers_proxy.respond_to?(name)) ||
        ActionView::ViewHelpers.respond_to?(name) ||
        super
    end

    def self.install_on(mod)
      return unless mod.is_a?(Module)
      mod.constants(false).each do |const_name|
        child = mod.const_get(const_name, false)
        next unless child.is_a?(Module) && !child.is_a?(Class)
        child.extend(self) unless child.is_a?(self)
        install_on(child)
      end
    end
  end
end

# Rails' `ApplicationController.helpers` class-level proxy: exposes registered
# `app/helpers/*` (and included lib helper owner) module functions according to
# the compiler's `helper_method_index`, falling back to `ActionView::ViewHelpers`
# and `RouteHelpers` for callers that hold a reference
# (`helpers = ApplicationController.helpers; helpers.foo(...)`).
# `ActionController::Base.helpers` itself returns `ActionView::ViewHelpers`,
# matching Rails where app helpers are mounted on `ApplicationController`.
module ActionController
  class HelperProxy
    def initialize(modules, method_owners = {})
      @modules = modules
      @method_owners = method_owners
    end

    def method_missing(name, *args, **kwargs, &block)
      owner = @method_owners[name.to_s]
      if owner && owner.respond_to?(name)
        return owner.public_send(name, *args, **kwargs, &block)
      end
      @modules.each do |mod|
        return mod.public_send(name, *args, **kwargs, &block) if mod.respond_to?(name)
      end
      if ActionView::ViewHelpers.respond_to?(name)
        return ActionView::ViewHelpers.public_send(name, *args, **kwargs, &block)
      end
      if defined?(RouteHelpers) && RouteHelpers.respond_to?(name)
        return RouteHelpers.public_send(name, *args, **kwargs, &block)
      end
      super
    end

    def respond_to_missing?(name, include_private = false)
      owner = @method_owners[name.to_s]
      (owner && owner.respond_to?(name)) ||
        @modules.any? { |mod| mod.respond_to?(name) } ||
        ActionView::ViewHelpers.respond_to?(name) ||
        (defined?(RouteHelpers) && RouteHelpers.respond_to?(name)) ||
        super
    end
  end

  class Base
    def self.rh_helper_modules
      @rh_helper_modules ||= []
    end

    def self.rh_helper_method_owners
      @rh_helper_method_owners ||= {}
    end

    def self.register_helpers(*mods, method_owners: nil)
      list = ActionController::Base.rh_helper_modules
      mods.each { |m| list << m if m && !list.include?(m) }
      if method_owners.is_a?(Hash)
        owners = ActionController::Base.rh_helper_method_owners
        method_owners.each { |k, v| owners[k.to_s] = v if v }
      end
      ActionController::Base.instance_variable_set(:@rh_helpers_proxy, nil)
    end

    def self.rh_app_helpers_proxy
      proxy = ActionController::Base.instance_variable_get(:@rh_helpers_proxy)
      if proxy.nil?
        proxy = HelperProxy.new(
          ActionController::Base.rh_helper_modules,
          ActionController::Base.rh_helper_method_owners
        )
        ActionController::Base.instance_variable_set(:@rh_helpers_proxy, proxy)
      end
      proxy
    end

    def self.helpers
      return ActionView::ViewHelpers if equal?(ActionController::Base)
      ActionController::Base.rh_app_helpers_proxy
    end
  end
end

module I18n
  def self.localize(object, format: :default, locale: nil)
    ActionView::ViewHelpers.localize(object, format: format, locale: locale)
  end unless respond_to?(:localize)

  def self.l(object, format: :default, locale: nil)
    ActionView::ViewHelpers.localize(object, format: format, locale: locale)
  end unless respond_to?(:l)
end
