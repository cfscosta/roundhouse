class Thing < ApplicationRecord
  belongs_to :owner
  normalizes :code, with: ->(code) { code.strip.downcase }
  scope :named, ->(n) { where(name: n) }
  scope :busy, -> { where("views > 4") }

  def self.receiverless(o, n) = find_or_create_by!(owner: o, name: n)
  def self.called_values(o, n) = Thing.find_or_create_by!(owner_id: o.id, name: n.to_s)
  def self.called_key(o, n) = find_or_create_by!(owner: Owner.find(o.id), name: n) { |t| t.views = 8 }
  def self.block_local(o, n) = Thing.find_or_create_by!(owner: Owner.find(o.id), name: n) { |t| extra = 4; t.views = extra }
  def self.listed(o, n) = o.things.find_or_create_by!(name: n)
  def self.listed_block(o, n) = o.things.find_or_create_by(name: n) { |t| t.views = 9 }
  def self.listed_new(o, n) = o.things.find_or_initialize_by(owner: Owner.find(o.id), name: n)
  def self.deep(o, n) = o.itself_owner.itself_owner.things.find_or_create_by!(name: n)
  def self.found(o, n) = Owner.find(o.id).things.find_or_create_by(name: n) { |t| t.views = 3 }
  def self.unsaved(_o, n) = Owner.new(name: "u").things.find_or_create_by!(name: n)
  def self.scoped(o, n) = Thing.named(n).find_or_create_by!(owner: o)
  def self.under_record(o, n) = Thing.where(owner: o).find_or_create_by!(name: n)
  def self.under_list(o, n) = o.things.where(views: 6).find_or_create_by!(name: n)
  def self.normalized(o, n) = Thing.find_or_create_by!(owner_id: o.id, name: n, code: " AB ")
  def self.normalized_list(o, n) = o.things.find_or_create_by!(name: n, code: " AB ")
  def self.by_id(o, n) = Thing.find_or_create_by!(id: 990, owner: o, name: n)
  def self.cast(o, n) = Thing.where(views: "41").find_or_create_by!(owner_id: o.id, name: n)
  def self.either(o, n) = Thing.where(views: 41).or(Thing.where(views: 42)).find_or_create_by!(owner_id: o.id, name: n)
  def self.either_kept(o, n) = Thing.where(owner_id: o.id, views: 41).or(Thing.where(owner_id: o.id, views: 42)).find_or_create_by!(name: n)
  def self.either_as_the_owner(o, n) = o.things.where(views: 1).or(o.things.where(views: 2)).find_or_create_by!(name: n)
  def self.either_unowned(o, n) = o.things.where(views: 9).or(Thing.where(name: "x")).find_or_create_by!(name: n)
  def self.either_coded(o, n) = o.either_coded(n)
  def self.merged(o, n) = Thing.where(views: 41).merge(Thing.where(status: 2)).find_or_create_by!(owner_id: o.id, name: n)
  def self.list(o, n) = Thing.where(views: [41, 42]).find_or_create_by!(owner_id: o.id, name: n)
  def self.one_of_list(o, n) = Thing.where(views: [41]).find_or_create_by!(owner_id: o.id, name: n)
  def self.range(o, n) = Thing.where(views: (41..42)).find_or_create_by!(owner_id: o.id, name: n)
  def self.qualified(o, n) = Thing.where("things.views" => 41).find_or_create_by!(owner_id: o.id, name: n)
  def self.negated(o, n) = Thing.where.not(views: 41).find_or_create_by!(owner_id: o.id, name: n)
  def self.twice(o, n) = Thing.where(views: 41).where(views: 42).find_or_create_by!(owner_id: o.id, name: n)
  def self.given_again(o, n) = Thing.where(views: 41).find_or_create_by!(owner_id: o.id, name: n, views: 5)
  def self.written_out(o, n) = Thing.busy.find_or_create_by!(owner_id: o.id, name: n)
  def self.ordered(o, n) = Thing.where(views: 7).order(:id).limit(3).find_or_create_by!(owner_id: o.id, name: n)
  def self.block_scoped(o, n) = Thing.where(views: 41).find_or_create_by!(owner_id: o.id, name: n) { |t| [3].each { |i| t.status = i } }
  def self.block_unused(o, n) = o.things.find_or_create_by!(name: n) { 5 }
  def self.block_nested(o, n) = o.things.find_or_create_by!(name: n) { |t| [1, 2].each { |i| t.views = i } }
  def self.block_or(o, n) = o.things.find_or_create_by!(name: n) { |t| t.views ||= 6; seen = t; seen.status = 2 }

  def self.ids_of(o) = o.things.ids
  def self.names_of(o) = o.things.order(:id).map { |t| t.name }

  def self.batch_sizes(o)
    sizes = []
    rows = Thing.where(owner_id: o.id).load
    rows.in_batches(of: 100) do |batch|
      sizes << batch.to_a.size
      batch.find_or_create_by!(name: "batched", owner_id: o.id)
      sizes << batch.to_a.size
    end
    sizes
  end
end
