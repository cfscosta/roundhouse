//! The native half is `spinel_toolchain/optional_block_param_yield.rs`.

use super::optional_block_param_yield_contract as contract;
use super::emit_and_run;
use roundhouse::project::BuildTarget;

#[test]
fn an_optional_block_parameter_takes_what_the_yield_supplies() {
    let run = contract::app().run_ruby(contract::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("optional block params passed"), "{}", run.stdout);
}

/// The signatures name what Ruby passes: the yielded type, joined with the default's where the yield may stop short,
/// and the default's alone where it always does (a strict lambda is given the row whole).
#[test]
fn the_signatures_name_the_yielded_types() {
    let (emitted, errors) = contract::app().emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    let sig = std::fs::read_to_string(emitted.join("sig/app/models/gadgets.rbs")).unwrap();
    for want in [
        "def self.supplied: (Integer v)",
        "def self.maybe: ((Integer | String) v)",
        "def self.valued: (Integer v)",
        "def self.indexed: (Integer v)",
        "def self.whole: ([String, Integer] v)",
        "def self.lambda_row: (String v)",
        "def self.missing: (String v)",
    ] {
        assert!(sig.contains(want), "{want} missing:\n{sig}");
    }
}

#[test]
fn a_wrong_use_of_the_supplied_value_is_refused() {
    let errors = |block: &str| {
        let method = format!("class Article < ApplicationRecord\n  def self.sums = {block}\n\n");
        emit_and_run::real_blog().edit("app/models/article.rb", "class Article < ApplicationRecord\n", &method).emit(BuildTarget::Ruby).1
    };
    let supplied = errors("[[1, 2]].map { |a, b = \"\"| b + \"x\" }");
    assert!(supplied.iter().any(|e| e.contains("Integer + String")), "{supplied:#?}");
    let default = errors("[1].map { |a, b = \"\"| b + 1 }");
    assert!(default.iter().any(|e| e.contains("String + Integer")), "{default:#?}");
    let right = errors("[[1, 2]].map { |a, b = \"\"| b + 1 }");
    assert!(right.is_empty(), "{right:#?}");
}
