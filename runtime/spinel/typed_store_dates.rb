# frozen_string_literal: true
# Not in typed_store.rb: a date-free Spinel app cannot name `Date`.
module TypedStore
  def self.load_yaml(text)
    YAML.safe_load(text, permitted_classes: [Date])
  end

  # Not `YAML.dump` of the Date itself, which Spinel's psych refuses: its text goes in quoted and the quotes come off.
  def self.dump_yaml(hash)
    plain = {}
    dates = {}
    hash.each do |key, value|
      if value.is_a?(Date)
        plain[key] = value.strftime("%Y-%m-%d")
        dates[key] = value.strftime("%Y-%m-%d")
      else
        plain[key] = value
      end
    end
    out = YAML.dump(plain)
    dates.each do |key, day|
      line = YAML.dump({ key => day }).delete_prefix("---\n")
      out = out.sub("\n" + line, "\n" + line.sub(": '" + day + "'", ": " + day))
    end
    out
  end

  def self.cast_date(value)
    return nil if value.nil?
    return value if value.instance_of?(Date)
    return Date.new(value.year, value.month, value.day) if value.is_a?(Date) || value.is_a?(Time)
    raise TypeError, "can't cast #{value.class} to a date" unless value.is_a?(String)
    parts = Date._parse(value, false)
    return nil if parts[:year].nil? || parts[:mon].nil? || parts[:mday].nil?
    Date.new(parts[:year], parts[:mon], parts[:mday])
  rescue ArgumentError
    nil
  end
end
