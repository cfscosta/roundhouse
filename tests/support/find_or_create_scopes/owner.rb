class Owner < ApplicationRecord
  has_many :things
  has_many :coded, class_name: "Thing", primary_key: :token, foreign_key: :owner_token
  has_many :notes, as: :subject

  def itself_owner = self
  def either_coded(n) = coded.where(views: 9).or(Thing.where(name: "x")).find_or_create_by!(name: n, owner_id: id)
  def either_note(body) = notes.where(views: 1).or(Note.where(views: 2)).find_or_create_by!(body: body)

  def self.with_things(id) = Owner.includes(:things).find(id)
end
