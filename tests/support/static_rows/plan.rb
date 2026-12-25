class Plan < StaticBase
  field :deal, default: false
  field :note, default: "none"

  self.data = [
    { id: 1, name: "a", deal: true, since: Time.utc(2025, 2, 5) },
    { id: 2, name: "b", since: Time.utc(2026, 1, 1) },
    { id: 3, name: "c", note: "n", since: nil }
  ]

  scope :deals, -> { all.select { |plan| plan.deal } }
  scope :after, ->(time) { all.select { |plan| plan.since && plan.since > time } }
  scope :named, ->(first, last = "b") { all.select { |plan| plan.name >= first && plan.name <= last } }
  scope :firsts, ->(count) do
    found = []
    all.each do |plan|
      next if plan.deal
      found << plan
      break if found.size >= count
    end
    return found
  end
end
