//! `tests/rubyzip_forms.rb` compiled by Spinel over `runtime/spinel/rubyzip.rb`, against what the gem printed.

use std::path::Path;
use std::process::Command;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn the_port_answers_what_the_gem_does_on_spinel() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("roundhouse-rubyzip-forms-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::copy(root.join("runtime/spinel/rubyzip.rb"), dir.join("rubyzip.rb")).expect("copy");
    std::fs::copy(root.join("tests/rubyzip_forms.rb"), dir.join("forms.rb")).expect("copy");
    let build = Command::new("spinel").args(["forms.rb", "-O", "0", "-o", "forms"]).current_dir(&dir).output().expect("spinel is on PATH");
    assert!(build.status.success(), "{}{}", String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr));
    let run = Command::new(dir.join("forms")).arg("made").current_dir(&dir).output().expect("run forms");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), include_str!("../rubyzip_forms.expected"));
}
