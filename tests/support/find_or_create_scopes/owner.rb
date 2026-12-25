class Owner < ApplicationRecord
  has_many :things

  def itself_owner = self
end
