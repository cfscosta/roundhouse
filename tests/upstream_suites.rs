//! Gems' own test files, unmodified, against the runtime an emitted Ruby
//! tree ships, each file held to its ledger. `scripts/upstream-suite` does
//! the work; docs/development/upstream-suites.md describes a suite.

#[path = "support/prerequisite.rs"]
mod prerequisite;

use std::process::{Command, Output};

fn upstream_suite(args: &[&str]) -> Option<Output> {
    let probe = Command::new("ruby").args(["-e", "require 'minitest'; require 'sqlite3'"]).output();
    if !probe.is_ok_and(|o| o.status.success()) {
        prerequisite::missing("ruby with the minitest and sqlite3 gems");
        return None;
    }
    let output = Command::new("ruby")
        .arg("scripts/upstream-suite")
        .args(args)
        .args(["--roundhouse", env!("CARGO_BIN_EXE_roundhouse")])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run scripts/upstream-suite");
    Some(output)
}

#[test]
fn every_upstream_suite_matches_its_ledger() {
    let Some(output) = upstream_suite(&[]) else { return };
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "{text}");
    assert!(text.contains("activesupport/test/number_helper_test.rb: 24/24 pass"), "{text}");
}
