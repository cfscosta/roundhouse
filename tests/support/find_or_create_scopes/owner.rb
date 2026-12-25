class Owner < ApplicationRecord
  has_many :things

  def itself_owner = self

  def self.with_things(id) = Owner.includes(:things).find(id)
end
