//! kt-paperclip's `storage: :s3` (`runtime/gems/paperclip/s3.rb`).

use super::paperclip_s3_app::{SCRIPT, app};

#[test]
fn a_file_is_kept_in_a_bucket_as_the_gem_keeps_it() {
    app().run_ruby(SCRIPT).assert_passes();
}

/// An option of the bucket's that the runtime does not carry out is still named.
#[test]
fn a_bucket_option_it_lacks_stays_reported() {
    let doc = "class Doc < ApplicationRecord\n  has_attached_file :file, use_accelerate_endpoint: true\nend\n";
    let errors = app().write("app/models/doc.rb", doc).check_errors();
    assert!(errors.iter().any(|e| e.contains("storing its file under `use_accelerate_endpoint:` is not modeled")), "{errors:#?}");
}
