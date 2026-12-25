# What active_hash 4.1's `Base` does for `scope`, `field` and `data=`, without the rest of it.
class StaticBase
  class << self
    attr_accessor :scopes

    def the_meta_class
      class << self
        self
      end
    end

    def field_names
      @field_names ||= []
    end

    def all
      @records || []
    end

    def data=(rows)
      @records = nil
      auto_assign_fields(rows)
      rows.each do |row|
        insert new(row)
      end
    end

    def insert(record)
      @records ||= []
      @records << record
    end

    def auto_assign_fields(rows)
      (rows || []).inject([]) do |names, row|
        row.symbolize_keys!
        row.keys.each do |key|
          unless key.to_s == "id"
            names << key
          end
        end
        names
      end.uniq.each do |key|
        field key
      end
    end

    def field(name, options = {})
      name = name.to_sym
      field_names << name
      define_reader(name, options[:default])
    end

    def define_reader(name, default)
      unless instance_methods.include?(name)
        define_method(name) do
          attributes[name].nil? ? default : attributes[name]
        end
      end
    end

    def scope(name, body)
      raise ArgumentError, "body needs to be callable" unless body.respond_to?(:call)

      self.scopes ||= {}
      self.scopes[name] = body

      the_meta_class.instance_eval do
        define_method(name) do |*args|
          instance_exec(*args, &body)
        end
      end
    end
  end

  attr_reader :attributes

  def initialize(attributes = {})
    @attributes = attributes
  end
end
