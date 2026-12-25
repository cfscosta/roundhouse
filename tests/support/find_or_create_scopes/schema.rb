ActiveRecord::Schema.define do
  create_table(:owners) { |t| t.string :name; t.string :token }
  create_table(:notes) { |t| t.string :subject_type; t.integer :subject_id; t.string :body; t.integer :views, default: 0 }
  create_table(:things) do |t|
    t.string :name
    t.string :code
    t.integer :status, default: 0
    t.integer :views, default: 0
    t.integer :owner_id
    t.string :owner_token
  end
end
