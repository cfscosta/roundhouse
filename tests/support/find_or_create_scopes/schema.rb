ActiveRecord::Schema.define do
  create_table(:owners) { |t| t.string :name }
  create_table(:things) do |t|
    t.string :name
    t.string :code
    t.integer :status, default: 0
    t.integer :views, default: 0
    t.integer :owner_id
  end
end
