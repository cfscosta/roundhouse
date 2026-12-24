# frozen_string_literal: true
module ActiveSupport
  # Shared implementation used by the typed Hash#deep_merge call lowering.
  # Recursively combine only Hash/Hash value pairs; all other right-hand
  # values replace the left, as Rails 8.1.4 does.
  def self.deep_merge(left, other_hash)
    raise NoMethodError, "undefined method 'deep_merge' for #{left.nil? ? "nil" : "an instance of #{left.class}"}" unless left.is_a?(Hash)
    merged = left.dup
    other_hash.each do |key, other_value|
      if left.key?(key) && left[key].is_a?(Hash) && other_value.is_a?(Hash)
        current_value = left[key]
        merged[key] = ActiveSupport.deep_merge(current_value, other_value)
      else
        merged[key] = other_value
      end
    end
    merged
  end

  # Not `deep_merge` and then `to_s` on the keys: the merge would hold String and Symbol keys at once, which Spinel cannot.
  def self.deep_merge_for_json(left, other_hash)
    raise NoMethodError, "undefined method 'deep_merge' for #{left.nil? ? "nil" : "an instance of #{left.class}"}" unless left.is_a?(Hash)
    merged = {}
    left.each do |key, value|
      if other_hash.key?(key)
        other_value = other_hash[key]
        if value.is_a?(Hash) && other_value.is_a?(Hash)
          merged[key.to_s] = ActiveSupport.deep_merge_for_json(value, other_value)
        else
          merged[key.to_s] = other_value
        end
      else
        merged[key.to_s] = value
      end
    end
    other_hash.each do |key, other_value|
      merged[key.to_s] = other_value unless left.key?(key)
    end
    merged
  end

  # Rails' deep_merge!: the receiver's own entries are written in place, and a Hash/Hash pair becomes the merge of the
  # two, a new Hash, as Rails 8.1.4's `this_val.deep_merge(other_val)` gives it. The receiver is the answer.
  def self.deep_merge!(left, other_hash)
    raise NoMethodError, "undefined method 'deep_merge!' for #{left.nil? ? "nil" : "an instance of #{left.class}"}" unless left.is_a?(Hash)
    other_hash.each do |key, other_value|
      if left.key?(key) && left[key].is_a?(Hash) && other_value.is_a?(Hash)
        current_value = left[key]
        left[key] = ActiveSupport.deep_merge(current_value, other_value)
      else
        left[key] = other_value
      end
    end
    left
  end
end
