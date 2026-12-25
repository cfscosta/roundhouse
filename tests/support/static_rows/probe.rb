LINES = []
names = ->(plans) { plans.map { |plan| plan.name }.join(",") }
LINES << Plan.all.map { |plan| [plan.name, plan.deal, plan.note, plan.since&.year].inspect }.join(" ")
LINES << Plan.field_names.inspect
LINES << [names.call(Plan.deals), names.call(Plan.after(Time.utc(2025, 6, 1))), names.call(Plan.named("a")), names.call(Plan.named("b", "c"))].inspect
LINES << Plan.scopes.keys.inspect
LINES << (begin; Plan.after; rescue ArgumentError => e; e.message; end)
LINES << (begin; Plan.deals(1); rescue ArgumentError => e; e.message; end)
LINES << names.call(Plan.firsts(1))
