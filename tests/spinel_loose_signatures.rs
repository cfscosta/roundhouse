//! The Spinel tree ships the signatures Spinel gives up on untyped, and the Ruby tree ships them as they are.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

fn signatures(target: BuildTarget) -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, out);
            } else if path.extension().is_some_and(|e| e == "rbs") {
                out.push((path.strip_prefix(root).unwrap().display().to_string(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let (tree, errors) = emit_and_run::real_blog().emit(target);
    assert!(errors.is_empty(), "{errors:?}");
    let mut out = Vec::new();
    walk(&tree, &tree, &mut out);
    out
}

#[test]
fn the_spinel_tree_alone_ships_the_listed_signatures_untyped() {
    let spinel = signatures(BuildTarget::Spinel);
    // A method renamed or removed leaves its line behind: take it out of `src/spinel_loose_signatures.txt`.
    assert_eq!(roundhouse::spinel_signatures::undeclared(&spinel), Vec::<String>::new());
    let mut again = spinel.clone();
    roundhouse::spinel_signatures::loosen(&mut again);
    assert!(again == spinel, "a listed signature of the tree still has its type");
    let base = |files: &[(String, String)], end: &str| files.iter().find(|(p, _)| p.ends_with(end)).unwrap().1.clone();
    assert!(base(&spinel, "runtime/active_record/base.rbs").contains("def id=: (untyped) -> Integer"));
    assert!(base(&signatures(BuildTarget::Ruby), "runtime/active_record/base.rbs").contains("def id=: (Integer) -> Integer"));
}
