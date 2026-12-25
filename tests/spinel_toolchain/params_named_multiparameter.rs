use super::params_named_multiparameter_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_permitted_multiparameter_key_keeps_its_name_in_the_hash_natively() {
    app().run_spinel(SCRIPT).assert_passes();
}
