# frozen_string_literal: true
# An attribute value that is an ARRAY, for the ruby family: Rails'
# `tag_option` joins it with spaces, and for `class:` first runs
# `build_tag_values` — its conditional-class form, where a String is
# itself and a Hash contributes the keys whose value is truthy. MEASURED
# against Rails 8.1: nil, false and "" are dropped (`build_tag_values`
# drops a falsy conditional element, e.g. `[cond && "hot"]` with `cond`
# false), nothing is deduplicated (`["direct", "direct"]` renders both),
# and an empty list is `class=""`. The shared
# `ActionView::ViewHelpers.attr_value_text`
# (runtime/ruby) renders every value with `to_s` and says why the rest
# lives here: a walk over an untyped Array is not a shape every strict
# emitter answers.
#
# The site is campfire's `link_to_room(room, **attributes, &)`, which
# forwards `class: [ "direct", unread: membership.unread? ]` to the
# runtime's `render_attrs` — every room link in the sidebar.
#
# Required by BOTH boots (the spinel scaffold's and the CRuby overlay's)
# after the chain that defines the shared method, and `walk_dir_flat`
# copies it into every tree under runtime/attr_value_text.rb.
#
# Not modelled: a NESTED Array inside the class list (Rails flattens
# it); no corpus site nests one, and it renders through `to_s`.
module ActionView
  module ViewHelpers
    def self.attr_value_text(name, v)
      return v.to_s unless v.is_a?(Array)
      tokens = []
      v.each do |item|
        if item.is_a?(Hash)
          item.each do |ik, iv|
            tokens << ik.to_s unless iv.nil? || iv.to_s == "false"
          end
        elsif !item.nil? && item != false
          tokens << item.to_s unless item.to_s == ""
        end
      end
      tokens.join(" ")
    end

    # Rails' rule for a value under `data:`: what is not a String, a Symbol or a number is its JSON, which a Stimulus
    # value reads. Under `aria:` a list or a Hash is the tokens a `class:` one is.
    def self.nested_attr_text(name, v)
      if name.start_with?("aria-")
        return attr_value_text(name, v.is_a?(Hash) ? [v] : v)
      end
      return ActiveSupport::JSON.encode(v) if v.is_a?(Array) || v.is_a?(Hash) || v.is_a?(Time)
      # JSON Strings, quotes and all. Asked of `defined?` first: a Spinel tree may load no Date.
      return "\"#{v.strftime("%Y-%m-%dT%H:%M:%S.%L%:z")}\"" if defined?(DateTime) && v.is_a?(DateTime)
      return ActiveSupport::JSON.encode(v.to_s) if v.is_a?(Range) || defined?(Date) && v.is_a?(Date)
      v.to_s
    end

    # The shared one, over a Time's own text with its milliseconds, which `to_s` drops and `time_field` writes.
    def self.temporal_attr(name, kind, value)
      return "" if value.nil?
      text = temporal_text(kind, value.is_a?(Time) ? value.strftime("%Y-%m-%d %H:%M:%S.%L") : value.to_s)
      text == "" ? "" : " #{name}=\"#{html_escape(text)}\""
    end
  end
end
