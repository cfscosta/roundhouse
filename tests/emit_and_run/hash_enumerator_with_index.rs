//! The native half is `spinel_toolchain/hash_enumerator_with_index.rs`.

use super::hash_enumerator_with_index_contract as contract;
use super::emit_and_run;
use roundhouse::project::BuildTarget;

#[test]
fn a_constant_built_by_with_index_over_a_hash_reads_as_ruby() {
    let run = contract::app().run_ruby(contract::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("hash with_index passed"), "{}", run.stdout);
}

/// The block is given the value and an Integer index, so a wrong use of either is still refused.
#[test]
fn a_wrong_use_of_the_index_is_refused() {
    let (_emitted, errors) = emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  def self.wrong = { \"a\" => 1 }.transform_values.with_index { |v, i| i + \"x\" }\n\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("incompatible operand types: Integer + String")), "{errors:#?}");
}

/// No typed target's Hash has the enumerator.
#[test]
fn a_typed_target_refuses_the_hash_enumerator() {
    for target in [BuildTarget::Typescript, BuildTarget::Rust, BuildTarget::Go] {
        let (_emitted, errors) = contract::app().emit(target);
        assert!(errors.iter().any(|e| e.contains("Hash enumerator with_index")), "{target:?}: {errors:#?}");
    }
}
