//! `find_or_create_by` where the lowering leaves it to the runtime, against what Rails 8.1.4 answers for the same calls
//! (`find_or_create_scopes/oracle.rb`).

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("db/schema.rb", include_str!("find_or_create_scopes/schema.rb"))
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/owner.rb", include_str!("find_or_create_scopes/owner.rb"))
        .write("app/models/note.rb", include_str!("find_or_create_scopes/note.rb"))
        .write("app/models/thing.rb", include_str!("find_or_create_scopes/thing.rb"))
}

pub fn script() -> String {
    format!(
        r##"{}
WANT = {:?}
raise "#{{LINES.size}} lines, want #{{WANT.split("\n").size}}" unless LINES.size == WANT.split("\n").size
apart = LINES.zip(WANT.split("\n")).reject {{ |line, want| line == want }}
raise apart.map {{ |line, want| "#{{line}}\nwant #{{want}}" }}.join("\n") unless apart.empty?
puts "find-or-create scopes passed"
"##,
        include_str!("find_or_create_scopes/calls.rb"),
        include_str!("find_or_create_scopes/rails.txt")
    )
}
