//! #2457: files whose leading comments hold the frozen-string directive in a
//! form a text search reads wrongly, shared by the Ruby lane and the Spinel
//! lane. The answers are Ruby 4.0.9's.

/// The comments, and whether Ruby freezes the file's String literals.
pub const HEADERS: [(&str, bool); 14] = [
    ("# TODO: enable frozen_string_literal: true after the migration\n", false),
    ("\u{feff}# frozen_string_literal: true\n", true),
    ("# frozen_string_literal: \"true\"\n", true),
    ("# frozen_string_literal: false\n# frozen_string_literal: true\n", true),
    ("# frozen_string_literal: true\n# frozen_string_literal: false\n", false),
    ("# frozen_string_literal: truex\n", false),
    ("## frozen_string_literal: true\n", false),
    ("# frozen_string_literal: true\n", true),
    ("# FROZEN-string-literal : TRUE\n", true),
    ("# -*- coding: utf-8; frozen_string_literal: true -*-\n", true),
    ("#!/usr/bin/env ruby\n\n# frozen_string_literal: true\n", true),
    ("=begin\nx\n=end\n# frozen_string_literal: true\n", true),
    ("=begin\n# frozen_string_literal: true\n=end\n\n", false),
    ("X = 1\n# frozen_string_literal: true\n", false),
];

pub fn note(n: usize, header: &str) -> (String, String) {
    (format!("app/models/note{n}.rb"), format!("{header}class Note{n}\n  def self.buffer\n    buffer = \"v\"\n    buffer\n  end\nend\n"))
}

/// Under Spinel, which freezes every bare literal, or CRuby told to.
pub fn script() -> String {
    let mut script: String = HEADERS
        .iter()
        .enumerate()
        .map(|(n, (_, frozen))| {
            let mut check = format!("raise \"Note{n}\" unless Note{n}.buffer.frozen? == {frozen}\n");
            if !frozen {
                check.push_str(&format!("raise \"Note{n} append\" unless (Note{n}.buffer << \"1\") == \"v1\"\n"));
            }
            check
        })
        .collect();
    script.push_str("puts \"frozen directives passed\"\n");
    script
}
