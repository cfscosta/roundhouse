use super::emit_and_run;
use super::typed_store_dates_app::{app, script};
use roundhouse::project::BuildTarget;

#[test]
fn a_typed_store_date_reads_and_writes_as_the_gem_does() {
    app().run_ruby(&script()).assert_passes();
}

#[test]
fn a_typed_store_date_is_a_date_in_the_signature() {
    let (emitted, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let rbs = std::fs::read_to_string(emitted.join("app/models/user.rbs")).unwrap();
    for want in ["def starts_on: () -> Date\n", "def ends_on: () -> Date?"] {
        assert!(rbs.contains(want), "missing `{want}`:\n{rbs}");
    }
}

#[test]
fn an_app_with_no_store_date_carries_no_date_runtime() {
    for target in [BuildTarget::Ruby, BuildTarget::Spinel] {
        let (emitted, _) = emit_and_run::real_blog().emit(target);
        assert!(!emitted.join("runtime/typed_store_dates.rb").exists(), "{target:?}");
    }
}

#[test]
fn a_store_date_with_no_lowering_is_refused() {
    let errors = |line: &str| {
        app().write("app/models/user.rb", &format!("class User < ApplicationRecord\n  typed_store :settings do |s|\n    s.date :days, {line}\n  end\n\n  def label\n    days.to_fs(:default)\n  end\nend\n"))
            .emit(BuildTarget::Ruby)
            .1
    };
    let list = errors("array: true");
    assert!(list.iter().any(|e| e.contains("list of dates")), "{list:?}");
}

#[test]
fn a_store_dates_registered_format_is_refused() {
    let (_, errors) = app().write("config/initializers/date_formats.rb", "Date::DATE_FORMATS[:default] = \"%d\"\n").emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("Date::DATE_FORMATS")), "{errors:?}");
}
