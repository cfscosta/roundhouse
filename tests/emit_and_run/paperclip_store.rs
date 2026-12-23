//! kt-paperclip's storing side on this machine's files (`runtime/gems/paperclip/storing.rb`).

use super::paperclip_store_app::{SCRIPT, app};

#[test]
fn a_file_is_kept_replaced_and_deleted_as_the_gem_does() {
    app().run_ruby(SCRIPT).assert_passes();
}

/// Where the files would go elsewhere, or through a processor of the app's own, the declaration still says so.
#[test]
fn a_storage_the_runtime_lacks_stays_reported() {
    let bucket = "class Doc < ApplicationRecord\n  has_attached_file :file, storage: :s3, bucket: \"b\"\nend\n";
    let errors = app().write("app/models/doc.rb", bucket).check_errors();
    assert!(errors.iter().any(|e| e.contains("storing its file under `storage:` is not modeled")), "{errors:#?}");
    let style = "class Doc < ApplicationRecord\n  has_attached_file :file, styles: { thumb: { geometry: \"4x4\", processors: [:mine] } }\nend\n";
    let errors = app().write("app/models/doc.rb", style).check_errors();
    assert!(errors.iter().any(|e| e.contains("storing its file under a style's `processors:` is not modeled")), "{errors:#?}");
}

/// Another target's tree has no such runtime, which `check` does not see.
#[test]
fn a_strict_target_reports_the_attachment() {
    let (_, errors) = app().emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("has_attached_file")), "{errors:#?}");
}
