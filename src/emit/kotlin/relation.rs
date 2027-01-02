//! Link the typed Ruby library to model companions and the JVM adapter.
use super::{
    EmittedFile, library,
    naming::{camel, type_name},
};
use crate::{
    App,
    dialect::LibraryClass,
    ident::ClassId,
    lower::{
        relation_api::join_path,
        relation_calls::{self, RelationCalls},
    },
};
use std::fmt::Write;

thread_local! {
    static INPUTS: std::cell::RefCell<crate::det::HashSet<crate::span::Span>> = std::cell::RefCell::default();
    static BOUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static EMITTING_HOST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn has_binding() -> bool {
    BOUND.get()
}

pub(super) fn imports() -> &'static str {
    if has_binding() {
        "import roundhouse.shared.*\n\n"
    } else {
        ""
    }
}

pub(super) fn set_binding(calls: Option<&mut RelationCalls>) {
    BOUND.set(calls.is_some());
    INPUTS.set(
        calls
            .map(|calls| std::mem::take(&mut calls.inputs))
            .unwrap_or_default(),
    );
}

pub(super) fn bound_input(span: &crate::span::Span) -> bool {
    has_binding() && INPUTS.with_borrow(|inputs| inputs.contains(span))
}

pub(super) fn emitting_host() -> bool {
    EMITTING_HOST.get()
}

pub(super) fn prepare_registered(calls: &RelationCalls) -> Result<LibraryClass, String> {
    let mut relation = calls.library()?;
    // The closed overloads require a condition even though Ruby defaults it to nil.
    for m in relation.methods_mut() {
        if matches!(
            m.name.as_str(),
            "where" | "filter_hash" | "filter_subquery" | "exclude_hash" | "exclude_subquery"
        ) {
            m.params[0].default = None;
        }
    }
    super::expr::register_instance_methods(
        relation.name.0.as_str(),
        library::instance_method_names(&relation),
    );
    Ok(relation)
}

pub(super) fn register_extensions(calls: &RelationCalls) {
    for (model, path) in &calls.creates {
        super::expr::register_extension(
            &type_name(model.0.as_str()),
            camel(&format!("{path}_relation")),
        );
    }
}

pub(super) fn files(
    app: &App,
    calls: &RelationCalls,
    relation: LibraryClass,
    bound: &[ClassId],
) -> Result<Vec<EmittedFile>, String> {
    let mut extra = relation_calls::parameter_library()?;
    extra.extend(relation_calls::association_path_library()?);
    super::reset_registries();
    library::register_class_hierarchy(&extra);
    library::register_class_hierarchy(std::slice::from_ref(&relation));
    let previous = EMITTING_HOST.replace(true);
    let mut code = include_str!("../../../runtime/kotlin/relation_host.kt").to_owned();
    code.push('\n');
    for class in extra {
        code.push_str(&library::emit_library_class(&class));
    }
    code += &library::emit_with_host_base(&relation, Some(" : ShallowClone<Relation<M>>()"));
    EMITTING_HOST.set(previous);
    let mut links = String::from("package roundhouse\n\nimport roundhouse.shared.*\n");
    if calls.writes || !calls.preloads.is_empty() || !calls.creates.is_empty() {
        code += include_str!("../../../runtime/kotlin/relation_write_host.kt");
    }
    for id in bound {
        let model = type_name(id.0.as_str());
        writeln!(
            links,
            "\nfun {model}.Companion._sharedRelation(): roundhouse.shared.Relation<{model}> {{"
        )
        .unwrap();
        writeln!(links, "    val descriptor = roundhouse.shared.ModelDescriptor(_tableSql(), _columnsSql(), tableName(), schemaColumns(), ::_hydrateAll)").unwrap();
        for (_, key) in calls.joins.iter().filter(|(owner, _)| owner == id) {
            let path = join_path(app, id, key.as_str()).ok_or("lost association path")?;
            writeln!(
                links,
                "    descriptor.paths[{:?}] = mutableListOf(",
                key.as_str()
            )
            .unwrap();
            for edge in path {
                let fields = [
                    &edge.owner.table.0,
                    &edge.owner_key,
                    &edge.target.table.0,
                    &edge.target_key,
                ];
                writeln!(
                    links,
                    "        mutableListOf({}),",
                    fields
                        .iter()
                        .map(|s| format!("{:?}", s.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
                .unwrap();
            }
            links += "    )\n";
        }
        for (_, path) in calls.preloads.iter().filter(|(owner, _)| owner == id) {
            let edges = join_path(app, id, path.as_str()).ok_or("lost preload path")?;
            writeln!(
                links,
                "    descriptor.loaders[{:?}] = {{ owners ->",
                path.as_str()
            )
            .unwrap();
            links += "        val keys0 = owners.map { listOf(it.id) }\n";
            for (n, edge) in edges.iter().enumerate() {
                let fk = edge.target_key.as_str();
                let target = type_name(edge.target.name.0.as_str());
                writeln!(links,"        val rows{n} = loadEdge(keys{n}, {fk:?}, {target}.Companion::where) {{ it.{} }}",camel(fk)).unwrap();
                if n + 1 < edges.len() {
                    writeln!(
                        links,
                        "        val keys{} = rows{n}.map {{ rows -> rows.map {{ it.id }} }}",
                        n + 1
                    )
                    .unwrap();
                }
            }
            writeln!(
                links,
                "        owners.forEachIndexed {{ i, owner -> owner.{}(rows{}[i]) }}\n    }}",
                camel(&format!("_preload_{path}")),
                edges.len() - 1
            )
            .unwrap();
        }
        links += "    return roundhouse.shared.Relation(descriptor)\n}\n";
        for (_, path) in calls.creates.iter().filter(|(owner, _)| owner == id) {
            let edges = join_path(app, id, path.as_str()).ok_or("missing association")?;
            let target = type_name(edges[0].target.name.0.as_str());
            let inverse = relation_calls::inverse(&edges[0]).ok_or("missing inverse")?;
            let fk = edges[0].target_key.as_str();
            let accessor = camel(&format!("{path}_relation"));
            let preload = camel(&format!("_preload_{inverse}"));
            writeln!(
                links,
                r#"fun {model}.{accessor}(): roundhouse.shared.Relation<{target}> {{
    val rows = {target}.where(mapOf({fk:?} to id))
    rows.model.build = {{ attrs ->
        check(persistedPred()) {{ "cannot create through an unsaved association owner" }}
        {target}(attrs).also {{ it.{preload}(this) }}
    }}
    rows.model.persist = {{ row -> row.also {{ it.save() }} }}
    return rows
}}"#
            )
            .unwrap();
        }
        for (_, method) in calls.join_methods.iter().filter(|(owner, _)| owner == id) {
            let arg = match method.as_str() {
                "where_missing" | "where_associated" => "path",
                _ => "mutableListOf(path)",
            };
            let name = camel(method.as_str());
            writeln!(
                links,
                "fun {model}.Companion.{name}(path: String) = _sharedRelation().{name}({arg})"
            )
            .unwrap();
        }
        if calls.transactions.contains(id) {
            writeln!(links,"fun {model}.Companion.transaction(block: () -> roundhouse.shared.TransactionOutcome) = Db.transaction {{ block() == roundhouse.shared.TransactionOutcome.COMMIT }}").unwrap();
        }
        // Companion objects cannot inherit a common static API.
        links.push_str(
            &include_str!("../../../runtime/kotlin/relation_companion.kt")
                .replace("Model.Companion", &format!("{model}.Companion")),
        );
    }
    Ok(vec![
        EmittedFile {
            path: "src/main/kotlin/shared/Relation.kt".into(),
            content: code,
        },
        EmittedFile {
            path: "src/main/kotlin/RelationModels.kt".into(),
            content: links,
        },
    ])
}
