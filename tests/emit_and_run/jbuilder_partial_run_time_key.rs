//! #2534: a local passed only under a run-time key binds the name the partial reads.

use super::jbuilder_cases::{assert_renders, Case};

const PARTIALS: &[(&str, &str)] = &[
    ("widgets/_captioned", "json.caption caption\n"),
    ("widgets/_mixed", "json.caption caption.upcase\njson.size size\njson.id @widget.id\n"),
    ("widgets/_helped", "json.caption caption\njson.from controller_name\n"),
    ("widgets/_asked", "json.caption caption if defined?(caption)\njson.z 1\n"),
];

const CASES: &[Case] = &[
    ("one_key", r##"kind = "captioned"
key = :caption
json.partial!("widgets/#{kind}", key => "hello")
"##, r#"{"caption":"hello"}"#),
    ("last_key_wins", r##"kind = "captioned"
key = :caption
again = "caption".to_sym
json.partial!("widgets/#{kind}", key => "hello", again => "bye")
"##, r#"{"caption":"bye"}"#),
    ("beside_a_literal", r##"kind = "mixed"
key = :caption
json.partial!("widgets/#{kind}", key => "hello", size: 3)
"##, r#"{"caption":"HELLO","size":3,"id":1}"#),
    ("helper", r##"kind = "helped"
key = :caption
json.partial!("widgets/#{kind}", key => "hello")
"##, r#"{"caption":"hello","from":"widgets"}"#),
    ("over_a_helper", r##"kind = "helped"
key = :caption
over = :controller_name
json.partial!("widgets/#{kind}", key => "hello", over => "mine")
"##, r#"{"caption":"hello","from":"mine"}"#),
    ("asked_for", r##"kind = "asked"
key = :title
json.partial!("widgets/#{kind}", key => "hello")
"##, r#"{"z":1}"#),
];

const UNBOUND: &[Case] = &[
    ("other_key", r##"kind = "captioned"
key = :title
json.partial!("widgets/#{kind}", key => "hello")
"##, "undefined local variable or method 'caption' for module Views::Widgets"),
    ("callers_own", r##"kind = "captioned"
key = :title
caption = "mine"
json.partial!("widgets/#{kind}", key => "hello")
json.own caption
"##, "undefined method 'caption' for module Views::Widgets"),
    ("literal_caller", r#"json.partial!("widgets/captioned", other: 1)
"#, "undefined local variable or method 'caption' for module Views::Widgets"),
];

#[test]
fn a_local_under_a_run_time_key_binds_the_name_the_partial_reads() {
    assert_renders(CASES, PARTIALS);
}

#[test]
fn a_name_no_run_time_key_binds_raises() {
    assert_renders(UNBOUND, PARTIALS);
}
