//! kt-paperclip's `has_attached_file`, reading side (`ingest::paperclip`, `runtime/gems/paperclip/`).

use super::paperclip_app::{SCRIPT, app};

#[test]
fn an_attachment_is_read_as_the_gem_reads_it() {
    app().run_ruby(SCRIPT).assert_runs_reporting("storing, processing and deleting its file is not modeled");
}

/// The reader is there; what would store a file is still an error, on the declaration and where it is called.
#[test]
fn what_the_runtime_does_not_do_stays_reported() {
    let runner = "class Runner\n  def show\n    Pic.create!.photo.url(:thumb)\n  end\n\n  def again\n    Pic.create!.photo.reprocess!\n  end\nend\n";
    let errors = app().write("app/models/runner.rb", runner).check_errors();
    let of = |text: &str| errors.iter().filter(|e| e.contains(text)).count();
    assert_eq!(of("storing, processing and deleting its file is not modeled"), 3, "{errors:#?}");
    assert_eq!(of("reprocess! lacks a shared runtime"), 1, "{errors:#?}");
    assert_eq!(errors.len(), 4, "{errors:#?}");

    let store = "class Runner\n  def store(file)\n    pic = Pic.create!\n    pic.photo = file\n  end\nend\n";
    let (_, errors) = app().write("app/models/runner.rb", store).emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("has_attached_file")), "{errors:#?}");
}

/// A local assigned twice has no one value to write into the reader: the declaration keeps the error it had.
#[test]
fn options_that_cannot_be_read_leave_the_declaration_refused() {
    let errors = app()
        .write("app/models/pic.rb", "class Pic < ApplicationRecord\n  sizes = { thumb: \"1x1\" }\n  sizes = { thumb: \"2x2\" } if ENV[\"BIG\"]\n  has_attached_file :photo, styles: sizes\nend\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("`has_attached_file` in the body of `Pic` is not modelled")), "{errors:#?}");
}
