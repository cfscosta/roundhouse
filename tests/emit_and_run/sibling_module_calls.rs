//! A module's call on its own `self` of a method a sibling module defines, the class that includes both answering it
//! (aasm's persistence module calls `aasm_skipping_validations` of its ORM module with a String): the argument was left
//! out of the parameter's type, so the sidecar said what the class's own calls pass, and Spinel believed it.

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/machine_names.rb", "module MachineNames\n  def shown(names)\n    names.map { |name| label(name) }.join(\",\") + label(\"text\") + own(\"mine\")\n  end\n\n  def defaults\n    [titled(name: \"text\"), counted(\"text\"), counted, shadowed(\"text\")].join(\",\")\n  end\nend\n")
        .write("app/models/machine_labels.rb", "module MachineLabels\n  def label(name)\n    \"<#{name.inspect}>\"\n  end\n\n  def sized(count)\n    count + 1\n  end\n\n  def titled(name: \"fallback\")\n    name.to_s\n  end\n\n  def shadowed(value)\n    \"near \" + value.to_s\n  end\nend\n")
        .write("app/models/machine_numbers.rb", "module MachineNumbers\n  def shadowed(value)\n    value.to_s\n  end\nend\n")
        .write("app/models/counter.rb", "class Counter\n  include MachineNumbers\n\n  def one = shadowed(1)\nend\n")
        .write("app/models/quiet_machine.rb", "class QuietMachine < Machine\n  def shown(names) = names.size.to_s\n\n  def defaults = \"none\"\n\n  def own(value)\n    \"quiet \" + value.to_s\n  end\n\n  def two = own(2)\nend\n")
        .write("app/models/machine.rb", "class Machine\n  include MachineNames\n  include MachineNumbers\n  include MachineLabels\n\n  def own(value)\n    value.to_s\n  end\n\n  def counted(value = 1)\n    value.to_s\n  end\n\n  def go\n    label(:default) + own(:sym) + sized(1).to_s\n  end\nend\n")
}

const SCRIPT: &str = "m = Machine.new\nraise m.go unless m.go == \"<:default>sym2\"\ngot = m.shown([\"a\", :b])\nraise got unless got == \"<\\\"a\\\">,<:b><\\\"text\\\">mine\"\nraise m.defaults unless m.defaults == \"text,text,1,near text\"\nraise Counter.new.one unless Counter.new.one == \"1\"\nraise QuietMachine.new.two unless QuietMachine.new.two == \"quiet 2\"\nputs \"sibling modules passed\"\n";

#[test]
fn a_sibling_modules_call_is_part_of_the_parameters_type() {
    let (emitted, errors) = app().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let read = |name: &str| ["app/models", "sig/app/models"].map(|d| emitted.join(d).join(name)).iter().find_map(|p| std::fs::read_to_string(p).ok()).expect(name);
    let labels = read("machine_labels.rbs");
    assert!(!labels.contains("def label: (Symbol name)"), "{labels}");
    assert!(labels.contains("def sized: (Integer count)"), "{labels}");
    let machine = read("machine.rbs");
    assert!(!machine.contains("def own: (Symbol value)"), "{machine}");
    let titled = labels.lines().find(|l| l.contains("def titled:")).expect("titled");
    assert!(!titled.contains("Hash"), "{titled}");
    let counted = machine.lines().find(|l| l.contains("def counted:")).expect("counted");
    assert!(counted.contains("untyped") || (counted.contains("Integer") && counted.contains("String")), "{counted}");
    // A subclass that redefines the calling methods never runs them.
    let quiet = read("quiet_machine.rbs");
    assert!(!quiet.lines().any(|l| l.contains("def own:") && l.contains("String |")) && !quiet.contains("(String value)"), "{quiet}");
    let numbers = read("machine_numbers.rbs");
    assert!(numbers.contains("def shadowed: (Integer value)"), "{numbers}");
    app().run_ruby(SCRIPT).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_string_and_a_symbol_reach_a_sibling_modules_method_on_spinel() {
    let run = app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("sibling modules passed"), "{}", run.stdout);
}
