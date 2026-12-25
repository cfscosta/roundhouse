//! The native half of `emit_and_run::frozen_directive`.

use super::emit_and_run;
use super::frozen_directive_app::{note, script, HEADERS};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_file_s_literals_are_frozen_as_ruby_freezes_them_natively() {
    let mut app = emit_and_run::real_blog();
    for (n, (header, _)) in HEADERS.iter().enumerate() {
        let (path, text) = note(n, header);
        app = app.write(&path, &text);
    }
    let run = app.run_spinel_slim(&[], &script());
    run.assert_passes();
    assert!(run.stdout.contains("frozen directives passed"), "{}", run.stdout);
}
