//! Print the same typed Relation library used by the Rust CLI.
fn main() -> Result<(), String> {
    roundhouse::stack::run(|| {
        print!("{}", roundhouse::emit::rust::emit_relation_library()?);
        Ok(())
    })
}
