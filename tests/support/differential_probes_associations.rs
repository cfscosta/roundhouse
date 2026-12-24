//! Association probes: what reading a `has_many` answers, operation by operation,
//! in the states of its list in `STATES` and from the places in `PLACES`. Nothing
//! writes through the association but `build`, which makes some of the states.
//!
//! A cell is an operation at a place (`assoc:first(2)#concern`), asked on every
//! state of the list: a tuple is `(state, the owner's class)`. The models, the
//! table's own and written once, run under ActiveRecord 8.1.4
//! (`differential_probes_association_oracle.rb`) and, compiled, in the emitted
//! Ruby blog; `differential_probes_association_calls.rb` seeds and asks both.
//! The rows make a wrong answer show: owners of different classes have the same
//! ids and different numbers of books, so a query on the wrong key counts
//! others; the order of the titles is not that of the ids; one book has no
//! owner at all, for a query on a key that is NULL.
//!
//! Beside each answer goes how many SELECTs it took, whatever each one reads.
//! Where the target answers right with another number of them than ActiveRecord's,
//! the cell is in a ledger of its own (`ruby-association-selects`): with more, the
//! same page is slower; with fewer, the answer came from what was in hand, which a
//! row written since may make wrong.

use super::*;

/// An association cell's name begins so: `assoc:<operation>#<place>`.
pub const ASSOCIATION_CELL: &str = "assoc:";

/// What is asked of the list: `(operation, the RBS type it answers, a Ruby
/// expression over the association {r})`.
pub const OPERATIONS: &[(&str, &str, &str)] = &[
    ("size", "Integer", "{r}.size"),
    ("count", "Integer", "{r}.count"),
    ("length", "Integer", "{r}.length"),
    ("empty?", "bool", "{r}.empty?"),
    ("any?", "bool", "{r}.any?"),
    ("none?", "bool", "{r}.none?"),
    ("many?", "bool", "{r}.many?"),
    ("exists?", "bool", "{r}.exists?"),
    ("first", "Book?", "{r}.first"),
    ("last", "Book?", "{r}.last"),
    ("first(2)", "Array[Book]", "{r}.first(2)"),
    ("last(1)", "Array[Book]", "{r}.last(1)"),
    ("last(2)", "Array[Book]", "{r}.last(2)"),
    ("take(2)", "Array[Book]", "{r}.take(2)"),
    ("to_a", "Array[Book]", "{r}.to_a"),
    ("map", "Array[String?]", "{r}.map { |book| book.title }"),
    ("map(&)", "Array[String?]", "{r}.map(&:title)"),
    ("pluck", "Array[String?]", "{r}.pluck(:title)"),
    ("ids", "Array[Integer?]", "{r}.ids"),
    ("sum(:id)", "Integer", "{r}.sum(:id)"),
    ("sum{}", "Integer", "{r}.sum { |book| book.title.to_s.length }"),
    ("sum(10){}", "Integer", "{r}.sum(10) { |book| book.title.to_s.length }"),
    // A book of a `Shelf`, of a `Crate`, of a `Stand`: each class is asked for its own and for the others'.
    ("include?(1)", "bool", "{r}.include?(Book.find(1))"),
    ("include?(3)", "bool", "{r}.include?(Book.find(3))"),
    ("include?(8)", "bool", "{r}.include?(Book.find(8))"),
    // Some titles of each class's books, the late row's and the built record's.
    ("where.size", "Integer", "{r}.where(title: %w[a b d e h i late new]).size"),
    ("where.first(2)", "Array[Book]", "{r}.where(title: %w[a b d e h i late new]).first(2)"),
    ("order.first(2)", "Array[Book]", "{r}.order(title: :desc).first(2)"),
    ("order.size", "Integer", "{r}.order(:title).size"),
    ("limit.size", "Integer", "{r}.limit(1).size"),
    ("limit.first(2)", "Array[Book]", "{r}.limit(1).first(2)"),
    // Two reads of the list in one body: a chain on it is not to change what the next one answers.
    ("where+last(1)", "Array[Book]", "{r}.where(title: %w[b e h]).to_a + {r}.last(1)"),
];

/// How an owner comes to hold its list: `(state, the Ruby that reads the owner,
/// how many times the operation is asked)`, `{C}` the owner's class, `{a}` its
/// association and `{k}` the key its books have (`OWNERS`). The last answer is
/// the cell's.
pub const STATES: &[(&str, &str, usize)] = &[
    ("read", "owner = {C}.find(1)", 1),
    ("again", "owner = {C}.find(1)", 2),
    ("loaded", "owner = {C}.includes(:{a}).find(1)", 1),
    ("listed", "owner = {C}.find(1)\nowner.{a}.to_a", 1),
    // Two, in the order they were built.
    ("built", "owner = {C}.find(1)\nowner.{a}.build(title: \"new\")\nowner.{a}.build(title: \"newer\")", 1),
    ("built+again", "owner = {C}.find(1)\nowner.{a}.build(title: \"new\")", 2),
    ("loaded+built", "owner = {C}.includes(:{a}).find(1)\nowner.{a}.build(title: \"new\")", 1),
    // A row another process writes once the list is read: only a query sees it.
    ("loaded+late", "owner = {C}.includes(:{a}).find(1)\nBook.create!(id: 90, title: \"late\", {k}: 1)", 1),
    ("new", "owner = {C}.new(name: \"n\")", 1),
    ("new+built", "owner = {C}.new(name: \"n\")\nowner.{a}.build(title: \"new\")\nowner.{a}.build(title: \"newer\")", 1),
    ("empty", "owner = {C}.find(2)", 1),
    ("empty+loaded", "owner = {C}.includes(:{a}).find(2)", 1),
    ("empty+loaded+late", "owner = {C}.includes(:{a}).find(2)\nBook.create!(id: 90, title: \"late\", {k}: 2)", 1),
    ("empty+built", "owner = {C}.find(2)\nowner.{a}.build(title: \"new\")", 1),
    // One saved and one not: `many?` counts the first alone, and the first two are not both rows.
    ("one+built", "owner = {C}.find(3)\nowner.{a}.build(title: \"new\")", 1),
    ("one+loaded+built", "owner = {C}.includes(:{a}).find(3)\nowner.{a}.build(title: \"new\")", 1),
];

/// Where the operation is written: `(place, what names the owner there, the
/// class or concern whose method it is, the classes that own a list there)`.
pub const PLACES: &[(&str, &str, &str, &[&str])] = &[
    // A method of the model.
    ("self", "", "Shelf", &["Shelf"]),
    // A method whose parameter a signature types.
    ("param", "owner.", "Shelf", &["Shelf"]),
    // A concern two models include.
    ("concern", "", "Stocked", &["Shelf", "Crate"]),
    // The body that reads the owner and puts it in its state.
    ("inline", "owner.", "Shelf", &["Shelf"]),
    // A method of the model, where a class with nothing to do with it (`Press`) has a method of the association's name.
    ("namesake", "", "Stand", &["Stand"]),
];

/// The classes that own a list: `(class, its has_many, the key its books have)`.
const OWNERS: &[(&str, &str, &str)] =
    &[("Shelf", "books", "shelf_id"), ("Crate", "books", "crate_id"), ("Stand", "volumes", "stand_id")];

/// The association cells' ids, and their controls'.
const ASSOCIATION_ID: usize = 3_000_000;
const ASSOCIATION_CONTROL_ID: usize = 3_900_000;

/// What the id of a cell's SELECT counts is past the cell's, in the oracle's
/// answers and the driver's.
pub const SELECTS: usize = 10_000_000;

const ASSOCIATION_LEDGER_HEADER: &str = "\
# Every association cell of tests/differential_probes.rs that the emitted Ruby does not answer
# as ActiveRecord 8.1.4 under load_defaults 8.1, one per line: <kind>\\t<cell>, and for `wrong`
# \\t<the (state, owner)s it answers otherwise on>, with what an ask raises where it does. Kinds as
# in ruby.ledger; panic: every ask raises. Rewritten by ROUNDHOUSE_PROBES_BLESS=1 on a run of the
# whole table.
";

const SELECTS_LEDGER_HEADER: &str = "\
# Every association cell of tests/differential_probes.rs that the emitted Ruby answers right
# with another number of SELECTs than ActiveRecord 8.1.4, more or fewer, one per line:
# wrong\\t<cell>\\t<the (state, owner, SELECTs run for ActiveRecord's)s>. The states it answers
# otherwise on are in ruby-association.ledger alone. Rewritten by ROUNDHOUSE_PROBES_BLESS=1 on a run
# of the whole table.
";

/// The models: `(name, path, what its file opens with)`, the cells' methods after it.
const MODELS: &[(&str, &str, &str)] = &[
    ("Stocked", "app/models/concerns/stocked.rb", "module Stocked\n  extend ActiveSupport::Concern\n"),
    ("Shelf", "app/models/shelf.rb", "class Shelf < ApplicationRecord\n  include Stocked\n  has_many :books\n"),
    ("Crate", "app/models/crate.rb", "class Crate < ApplicationRecord\n  include Stocked\n  has_many :books\n"),
    ("Stand", "app/models/stand.rb", "class Stand < ApplicationRecord\n  has_many :volumes, class_name: \"Book\"\n"),
    ("Press", "app/models/press.rb", "class Press\n  def volumes\n    []\n  end\n"),
    (
        "Book",
        "app/models/book.rb",
        "class Book < ApplicationRecord\n  belongs_to :shelf, optional: true\n  belongs_to :crate, optional: true\n  \
         belongs_to :stand, optional: true\n",
    ),
];

/// The tables the models read, as `db/schema.rb` writes them.
const TABLES: &str = r#"  create_table "shelves", force: :cascade do |t|
    t.string "name"
  end

  create_table "crates", force: :cascade do |t|
    t.string "name"
  end

  create_table "stands", force: :cascade do |t|
    t.string "name"
  end

  create_table "books", force: :cascade do |t|
    t.string "title"
    t.integer "shelf_id"
    t.integer "crate_id"
    t.integer "stand_id"
  end

"#;

const CALLS: &str = "differential_probes_association_calls.rb";

/// The place in a cell's name, and the class or concern its method is in.
fn place(cell: &str) -> (&'static str, &'static str) {
    let name = cell.rsplit_once('#').map_or(cell, |(_, place)| place);
    let &(name, _, class, _) = PLACES.iter().find(|p| p.0 == name).unwrap_or_else(|| panic!("{cell}: no such place"));
    (name, class)
}

/// How many times an operation is asked in `state`.
fn asks(state: &str) -> usize {
    STATES.iter().find(|s| s.0 == state).unwrap_or_else(|| panic!("no state {state:?}")).2
}

/// The method that reads an owner in `state`.
fn reader(state: &str) -> String {
    format!("fz_{}", state.replace('+', "_and_"))
}

/// The association and the key of the owner class `class`.
fn owned(class: &str) -> (&'static str, &'static str) {
    let &(_, association, key) = OWNERS.iter().find(|o| o.0 == class).unwrap_or_else(|| panic!("{class} owns no list"));
    (association, key)
}

/// The Ruby that leaves an owner of `class`, in `state`, in the local `owner`.
fn state_lines(state: &str, class: &str) -> String {
    let (_, ruby, _) = STATES.iter().find(|s| s.0 == state).unwrap_or_else(|| panic!("no state {state:?}"));
    let (association, key) = owned(class);
    let ruby = ruby.replace("{C}", class).replace("{a}", association).replace("{k}", key);
    ruby.lines().map(|l| format!("    {l}\n")).collect()
}

/// `operations` (as `OPERATIONS`; `{o}` names the owner alone) at every place,
/// on every state of every class that owns a list there, numbered from
/// `first_id`. A cell's body is its expression and the RBS type of its answer.
pub fn association_cells(operations: &[(&str, &str, &str)], first_id: usize) -> Vec<Probe> {
    let mut probes = Vec::new();
    for (k, &(operation, ret, expr)) in operations.iter().enumerate() {
        for (j, &(place, owner, _, classes)) in PLACES.iter().enumerate() {
            let tuples = STATES
                .iter()
                .flat_map(|(state, _, _)| classes.iter().map(move |class| vec![state.to_string(), class.to_string()]))
                .collect();
            let list = format!("{owner}{}", owned(classes[0]).0);
            probes.push(Probe {
                id: first_id + k * PLACES.len() + j,
                cell: format!("{ASSOCIATION_CELL}{operation}#{place}"),
                params: vec![],
                ret: Ty::S,
                body: vec![expr.replace("{r}", &list).replace("{o}", owner), ret.to_string()],
                tuples,
            });
        }
    }
    probes
}

/// Every operation at every place; under `ROUNDHOUSE_PROBES`, the cells whose
/// name contains it.
pub fn association_matrix() -> Vec<Probe> {
    let keep = cell_filter();
    association_cells(OPERATIONS, ASSOCIATION_ID).into_iter().filter(|p| keep(&p.cell)).collect()
}

/// The owner's name at every place, in every state: the scaffold (models, rows,
/// states, driver) with no read of the list but the state's own.
pub fn association_controls() -> Vec<Probe> {
    association_cells(&[("control", "String?", "{o}name")], ASSOCIATION_CONTROL_ID)
}

/// A cell's method; at `inline`, one for each state, which it opens with.
fn cell_methods(probe: &Probe) -> String {
    let (id, expr) = (probe.id, &probe.body[0]);
    match place(&probe.cell).0 {
        "param" => format!("  def self.fz_{id}(owner)\n    {expr}\n  end\n"),
        "inline" => probe
            .tuples
            .iter()
            .map(|t| {
                let (state, class) = (&t[0], &t[1]);
                let ask = format!("    {expr}\n").repeat(asks(state));
                format!("  def self.{}_{id}\n{}{ask}  end\n", reader(state), state_lines(state, class))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => format!("  def fz_{id}\n    {expr}\n  end\n"),
    }
}

/// The models with these cells in them and, for each class that owns a list,
/// a method per state that reads an owner in it.
fn association_models(probes: &[&Probe]) -> Vec<(&'static str, String)> {
    MODELS
        .iter()
        .map(|&(class, path, head)| {
            let mut src = head.to_string();
            if OWNERS.iter().any(|o| o.0 == class) {
                for (state, _, _) in STATES {
                    let _ = write!(src, "\n  def self.{}\n{}    owner\n  end\n", reader(state), state_lines(state, class));
                }
            }
            for p in probes.iter().filter(|p| place(&p.cell).1 == class) {
                let _ = write!(src, "\n{}", cell_methods(p));
            }
            src.push_str("end\n");
            (path, src)
        })
        .collect()
}

/// The signature of each cell that takes its owner as a parameter: nothing else
/// says what the parameter is.
fn association_signatures(probes: &[&Probe]) -> String {
    let mut rbs = String::from("class Shelf\n");
    for p in probes.iter().filter(|p| place(&p.cell).0 == "param") {
        let _ = writeln!(rbs, "  def self.fz_{}: (Shelf owner) -> {}", p.id, p.body[1]);
    }
    rbs.push_str("end\n");
    rbs
}

/// The Ruby that asks a cell on one tuple, in the oracle and in the driver.
fn association_ask(probe: &Probe, tuple: &[String]) -> String {
    let (state, class, id) = (&tuple[0], &tuple[1], probe.id);
    let (asks, reader) = (asks(state), reader(state));
    match place(&probe.cell).0 {
        "inline" => format!("fz_ask(1, -> {{ nil }}) {{ {class}.{reader}_{id} }}"),
        "param" => format!("fz_ask({asks}, -> {{ {class}.{reader} }}) {{ |owner| Shelf.fz_{id}(owner) }}"),
        _ => format!("fz_ask({asks}, -> {{ {class}.{reader} }}) {{ |owner| owner.fz_{id} }}"),
    }
}

/// What ActiveRecord answers for each cell, by id, and under the id past
/// `SELECTS` how many SELECTs it ran for each answer
/// (`differential_probes_association_oracle.rb`); `None` once
/// `prerequisite::missing` said why there is nothing.
pub fn activerecord(probes: &[Probe]) -> Option<BTreeMap<usize, Expected>> {
    let dir = scratch::dir("roundhouse-differential-probes-associations");
    let models = association_models(&probes.iter().collect::<Vec<_>>());
    let input = json!({
        "schema": format!("ActiveRecord::Schema.define do\n{TABLES}end\n"),
        "selects": SELECTS,
        "models": models.iter().map(|(path, src)| json!([path, src])).collect::<Vec<_>>(),
        "cells": probes.iter().map(|p| json!({
            "id": p.id, "tuples": p.tuples,
            "asks": p.tuples.iter().map(|t| association_ask(p, t)).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    });
    run_oracle(&dir, "differential_probes_association_oracle.rb", &input)
}

/// The cell whose method holds line `line` (1-based) of `src`, a model's file;
/// `None` in a state's reader, or outside them all.
fn cell_at(src: &str, line: usize) -> Option<usize> {
    let method = Regex::new(r"^\s*def (?:self\.)?(\w+[?!=]?)").unwrap();
    let cell = Regex::new(r"^fz_(?:[a-z_]+_)?(\d+)$").unwrap();
    let lines: Vec<&str> = src.lines().collect();
    let above = &lines[..line.min(lines.len())];
    let start = above.iter().rposition(|l| method.is_match(l))?;
    let ended = above[start..].iter().rev().skip(1).any(|l| *l == "  end");
    let name = method.captures(above[start]).filter(|_| !ended)?[1].to_string();
    cell.captures(&name)?[1].parse().ok()
}

/// The association cells in the emitted Ruby blog, for `settle`; it keeps the
/// last run's output, which holds the SELECT counts.
#[derive(Default)]
struct Associations {
    output: std::cell::RefCell<String>,
}

impl Stage for Associations {
    fn name(&self) -> &'static str {
        "association probes"
    }

    fn oracle(&self) -> &'static str {
        "ActiveRecord"
    }

    fn compose(&self, active: &[&Probe], _expected: &BTreeMap<usize, Expected>) -> emit_and_run::Overlay {
        let first_table = "  create_table \"articles\", force: :cascade do |t|\n";
        let mut overlay = emit_and_run::real_blog()
            .edit("db/schema.rb", first_table, &format!("{TABLES}{first_table}"))
            .write("sig/differential_probes.rbs", &association_signatures(active));
        for (path, src) in association_models(active) {
            overlay = overlay.write(path, &src);
        }
        overlay
    }

    fn refused(&self, rendered: &str, active: &[&Probe]) -> Option<usize> {
        let at = Regex::new(r"(app/models/[\w/]+\.rb):(\d+)").unwrap();
        let c = at.captures(rendered)?;
        let (_, src) = association_models(active).into_iter().find(|(path, _)| *path == &c[1])?;
        cell_at(&src, c[2].parse().ok()?)
    }

    fn run(&self, emitted: &Path, active: &[&Probe], expected: &BTreeMap<usize, Expected>) -> Option<Ran> {
        let calls = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support").join(CALLS);
        std::fs::copy(&calls, emitted.join(CALLS)).expect("copy the association calls");
        let mut driver = format!(
            "# encoding: utf-8\n$stdout.sync = true\nrequire File.expand_path(\"main\", Dir.pwd)\nMain.configure_default_adapter!\n\
             require \"json\"\nrequire_relative {CALLS:?}\nputs \"FZ-LOADED\"\nfz_seed\n"
        );
        for p in active {
            let asks: Vec<String> = expected[&p.id].tuples.iter().map(|t| association_ask(p, t)).collect();
            let _ = writeln!(driver, "fz_cell({}, {SELECTS}) {{ [\n  {}\n] }}", p.id, asks.join(",\n  "));
        }
        driver.push_str("puts \"FZ-DONE\"\n");
        std::fs::write(emitted.join("differential_probes_associations.rb"), driver).expect("write the association driver");
        let mut command = emit_and_run::ruby();
        command.args(["-W0", "differential_probes_associations.rb"]).current_dir(emitted).env("BLOG_DB", ":memory:");
        let ran = timed("ruby run", || run_within(command, run_limit()))?;
        *self.output.borrow_mut() = ran.stdout.clone();
        Some(ran)
    }

    /// The cells whose emitted method does not load: each emitted model's syntax
    /// errors, else the line of a model the load error names first.
    fn load_errors(&self, emitted: &Path, _active: &[&Probe], ran: &Ran) -> Vec<(usize, String)> {
        let mut prism = emit_and_run::ruby();
        prism.current_dir(emitted).args([
            "-rprism",
            "-e",
            "Dir[\"app/models/**/*.rb\"].sort.each { |f| Prism.parse_file(f).errors.each { |e| puts \"#{f}:#{e.location.start_line}: #{e.message}\" } }",
        ]);
        let syntax = run_within(prism, build_limit()).map(|r| r.stdout).unwrap_or_default();
        let at = Regex::new(r"(?m)^.*?(app/models/[\w/]+\.rb):(\d+).*$").unwrap();
        let (text, named) = if syntax.trim().is_empty() { (&ran.stderr, 1) } else { (&syntax, usize::MAX) };
        let owned = |c: regex::Captures| {
            let src = std::fs::read_to_string(emitted.join(&c[1])).ok()?;
            Some((cell_at(&src, c[2].parse().ok()?)?, c[0].trim().to_string()))
        };
        at.captures_iter(text).take(named).filter_map(owned).collect()
    }
}

/// A run's answers, and the SELECTs they took.
pub struct Associated {
    pub answers: Outcome,
    pub selects: Outcome,
}

/// The SELECTs of a run as an outcome of its own, from the program's output: a
/// cell is wrong on the asks it answers right (`answers`) with another number of
/// them than ActiveRecord's. Each of its tuples ends with the two counts, `2 for 1`.
fn selects_of(answers: &Outcome, output: &str) -> Outcome {
    let printed = printed_answers(output);
    let mut expected = BTreeMap::new();
    let mut verdicts = BTreeMap::new();
    for p in &answers.probes {
        let asked = &answers.expected[&p.id];
        let want = &answers.expected[&(p.id + SELECTS)].answers;
        let counts: Option<Vec<String>> =
            printed.get(&(p.id + SELECTS)).and_then(|counts| serde_json::from_str(counts).ok());
        // A cell that answered and has no counts would pass for one that took ActiveRecord's.
        let answered = matches!(&answers.verdicts[&p.id], Verdict::Ok | Verdict::Wrong { .. });
        assert!(
            !answered || counts.as_ref().is_some_and(|counts| counts.len() == want.len()),
            "{} answered, and its SELECT counts are {counts:?} for {} asks",
            p.cell,
            want.len()
        );
        let ran = counts.unwrap_or_else(|| want.clone());
        let right = |k: usize| match &answers.verdicts[&p.id] {
            Verdict::Ok => true,
            Verdict::Wrong { want, got } => want.len() == got.len() && same_answer(&want[k], &got[k]),
            _ => false,
        };
        let got: Vec<String> = (0..want.len()).map(|k| if right(k) { ran[k].clone() } else { want[k].clone() }).collect();
        let tuples = (0..want.len()).map(|k| [asked.tuples[k].clone(), vec![format!("{} for {}", got[k], want[k])]].concat());
        expected.insert(p.id, Expected { tuples: tuples.collect(), answers: want.clone() });
        verdicts.insert(p.id, if got == *want { Verdict::Ok } else { Verdict::Wrong { want: want.clone(), got } });
    }
    Outcome { probes: answers.probes.clone(), expected, verdicts, dropped: Vec::new() }
}

/// Run association cells on the Ruby target (`settle`), ActiveRecord first;
/// `None` once `prerequisite::missing` said why.
pub fn run_associations_of(probes: Vec<Probe>) -> Option<Associated> {
    let expected = timed("oracle", || activerecord(&[probes.clone(), association_controls()].concat()))?;
    settle_associations(probes, expected)
}

/// `run_associations_of` past the oracle, with ActiveRecord's answers given.
pub fn settle_associations(probes: Vec<Probe>, expected: BTreeMap<usize, Expected>) -> Option<Associated> {
    let stage = Associations::default();
    let mut answers = settle(&stage, probes, association_controls(), expected)?;
    let selects = selects_of(&answers, &stage.output.borrow());
    // An ask that raises is not one that answers wrong: its tuple says what it raises.
    for (id, verdict) in &answers.verdicts {
        let Verdict::Wrong { got, .. } = verdict else { continue };
        let tuples = &mut answers.expected.get_mut(id).expect("a settled cell's answers").tuples;
        for (tuple, answer) in tuples.iter_mut().zip(got) {
            if let Some((class, _)) = answer.strip_prefix("raised ").and_then(|raised| raised.split_once(": ")) {
                tuple.push(format!("raises {class}"));
            }
        }
    }
    Some(Associated { answers, selects })
}

/// The association test: run the cells, say what they covered, and hold their
/// answers to `tests/differential_probes/ruby-association.ledger` and their
/// SELECTs to `ruby-association-selects.ledger`.
pub fn check_associations(known: &[Known], known_selects: &[Known]) {
    let start = Instant::now();
    let probes = association_matrix();
    // A filter that selects only other cells is another test's.
    if probes.is_empty() {
        return;
    }
    let Some(Associated { answers: outcome, selects }) = run_associations_of(probes) else { return };
    print_times("ruby-association", start.elapsed());
    // A tuple ActiveRecord raises on is not asked, and no line of the ledger would say so.
    let unasked: Vec<&str> =
        outcome.probes.iter().filter(|p| outcome.expected[&p.id].tuples.len() != p.tuples.len()).map(|p| p.cell.as_str()).collect();
    assert!(unasked.is_empty(), "ActiveRecord raises in some state of these cells: {unasked:?}");
    let asked: usize = outcome.probes.iter().map(|p| p.tuples.len()).sum();
    // Written past the test harness's capture, so a passing run says what it covered.
    let summary = format!(
        "association probes, ruby: {} cells ({asked} asks) of {} operations at {} places in {} states\n",
        outcome.probes.len(),
        OPERATIONS.len(),
        PLACES.len(),
        STATES.len(),
    );
    let _ = std::io::Write::write_all(&mut std::io::stderr(), summary.as_bytes());
    judge("ruby-association", ASSOCIATION_LEDGER_HEADER, &outcome, known, &[]);
    judge("ruby-association-selects", SELECTS_LEDGER_HEADER, &selects, known_selects, &[]);
}

/// A cell's Ruby, for a message.
pub fn association_source(probe: &Probe) -> String {
    match place(&probe.cell).0 {
        "inline" => format!("owner = …\n{}\n", probe.body[0]),
        _ => cell_methods(probe),
    }
}
