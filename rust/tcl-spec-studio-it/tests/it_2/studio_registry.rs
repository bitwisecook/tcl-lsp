// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The studio's browse and export entry points against the live registry: the
//! command index, a loaded command's draft, the pack catalogue and the
//! files a pack exports.

use serde_json::{Value, json};
use tcl_spec_studio::schema;
use tcl_spec_studio::store::PackStore;
use tcl_spec_studio::{
    browsable_dialects, command_index, command_names, draft, format_pack, load_command,
    pack_catalogue, pack_export, pack_export_from,
};

#[test]
fn the_registry_index_is_populated_and_sorted() {
    crate::install_surfaces();
    let index = command_index("tcl9.0");
    let commands = index["commands"].as_array().expect("commands array");
    assert!(
        commands.len() > 100,
        "expected the full Tcl 9.0 command surface, got {}",
        commands.len()
    );
    let names: Vec<&str> = commands.iter().filter_map(|c| c["name"].as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted);
    assert!(names.contains(&"lappend"));
}

#[test]
fn loading_a_command_seeds_every_schema_field() {
    crate::install_surfaces();
    let loaded = load_command("lappend", "tcl9.0").expect("lappend exists in Tcl 9.0");
    for field in schema::COMMAND_FIELDS {
        assert!(
            loaded.get(field.key).is_some(),
            "loaded draft is missing {}",
            field.key
        );
    }
    assert_eq!(loaded["name"], json!("lappend"));
    assert_eq!(loaded[draft::SOURCE_DIALECT_KEY], json!("tcl9.0"));
}

#[test]
fn every_indexed_command_names_the_pack_that_declares_it() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "f5-irules", "spectcl"] {
        let index = command_index(dialect);
        for entry in index["commands"].as_array().expect("commands array") {
            assert!(
                entry["pack"].is_string(),
                "{} has no pack in {dialect}",
                entry["name"]
            );
        }
    }
}

#[test]
fn the_pack_catalogue_covers_every_indexed_command() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl9.0", "f5-irules"] {
        let catalogue = pack_catalogue(dialect);
        let packs = catalogue["packs"].as_array().expect("packs array");
        assert!(!packs.is_empty(), "{dialect} browses no packs");
        let total: usize = packs
            .iter()
            .map(|p| {
                assert!(
                    p["commands"].as_u64().unwrap_or(0) > 0,
                    "{dialect} lists an empty pack {}",
                    p["id"]
                );
                usize::try_from(p["commands"].as_u64().unwrap_or(0)).unwrap_or(0)
            })
            .sum();
        let indexed = command_index(dialect)["commands"]
            .as_array()
            .expect("commands array")
            .len();
        assert_eq!(total, indexed, "{dialect} pack counts miss commands");
    }
}

/// iRules declares its own `close`, so browsing iRules files it under
/// `irules` while Tcl 9.0 still files the core one under `tcl`.
#[test]
fn a_redeclared_command_follows_the_dialect_that_registered_it() {
    crate::install_surfaces();
    let pack_of = |dialect: &str, name: &str| {
        command_index(dialect)["commands"]
            .as_array()
            .expect("commands array")
            .iter()
            .find(|entry| entry["name"] == name)
            .map(|entry| entry["pack"].as_str().unwrap_or("").to_owned())
    };
    assert_eq!(pack_of("tcl9.0", "close").as_deref(), Some("tcl"));
    assert_eq!(pack_of("f5-irules", "close").as_deref(), Some("irules"));
}

/// A pack declaring `names`, exported into `pack` for `dialect`.
fn export_of(names: &[&str], pack: &str, dialect: &str) -> Value {
    let mut store = PackStore::empty("demo");
    for name in names {
        let mut d = draft::default_command_draft();
        d.insert("name".to_owned(), json!(name));
        store.set_command(name, &d, false);
    }
    pack_export(store.source(), pack, dialect)
}

fn kinds(export: &Value) -> Vec<&str> {
    export["files"]
        .as_array()
        .expect("files")
        .iter()
        .filter_map(|f| f["kind"].as_str())
        .collect()
}

fn paths(export: &Value) -> Vec<&str> {
    export["files"]
        .as_array()
        .expect("files")
        .iter()
        .filter_map(|f| f["path"].as_str())
        .collect()
}

fn module_source<'a>(export: &'a Value, kind: &str) -> &'a str {
    export["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|f| f["kind"] == json!(kind))
        .and_then(|f| f["source"].as_str())
        .unwrap_or_else(|| panic!("no {kind} in the export"))
}

/// The export is the pack, not whichever command the form happens to
/// hold: every command's `.rs`, the `mod.rs` that collects them, the
/// document itself, and the stub in both spellings.
#[test]
fn a_pack_exports_every_artefact_it_produces() {
    crate::install_surfaces();
    let mut store = PackStore::empty("demo");
    for name in ["greet", "farewell"] {
        let mut d = draft::default_command_draft();
        d.insert("name".to_owned(), json!(name));
        store.set_command(name, &d, false);
    }
    let export = pack_export(store.source(), "demo", "tcl9.0");
    assert_eq!(export["commands"], json!(2));
    let files = export["files"].as_array().expect("files");
    let kinds: Vec<&str> = files.iter().filter_map(|f| f["kind"].as_str()).collect();
    assert_eq!(
        kinds,
        ["spectcl", "rs", "rs", "rs-mod", "stub-file", "stub-inline"]
    );
    let paths: Vec<&str> = files.iter().filter_map(|f| f["path"].as_str()).collect();
    assert!(paths.contains(&"rust/tcl-registry/src/commands/demo/greet.rs"));
    assert!(paths.contains(&"rust/tcl-registry/src/commands/demo/mod.rs"));
    assert!(paths.contains(&"demo.tclspec"));

    // The collector names each module exactly as the rendered path files
    // it, which is the pairing a contributor otherwise has to keep by
    // hand.
    let module = files
        .iter()
        .find(|f| f["kind"] == "rs-mod")
        .and_then(|f| f["source"].as_str())
        .expect("mod.rs");
    assert!(module.contains("mod farewell;\nmod greet;"), "{module}");
    assert!(module.contains("farewell::spec(),"), "{module}");
    assert!(module.contains("pub fn demo_command_specs()"), "{module}");
}

/// A namespaced command is filed the way the registry files one — `::` as
/// a double underscore — so the collector carries the same lint
/// suppression every hand-written pack does.
#[test]
fn a_namespaced_command_is_filed_as_the_registry_files_one() {
    crate::install_surfaces();
    let export = export_of(&["HTTP::header"], "demo", "f5-irules");
    let module = module_source(&export, "rs-mod");
    assert!(module.contains("mod http__header;"), "{module}");
    assert!(module.contains("http__header::spec(),"), "{module}");
    assert!(module.contains("#![allow(non_snake_case)]"), "{module}");
    assert!(
        paths(&export).contains(&"rust/tcl-registry/src/commands/demo/http__header.rs"),
        "{:?}",
        paths(&export)
    );
}

/// The `mod.rs` is written *into* `tcl-registry`, which does not alias
/// itself: `use tcl_registry::CommandSpec;` there is `E0432`, and the
/// file the studio advertised as a drop-in did not compile.
#[test]
fn the_exported_module_compiles_inside_the_registry_crate() {
    crate::install_surfaces();
    let export = export_of(&["greet"], "demo", "tcl9.0");
    let module = module_source(&export, "rs-mod");
    assert!(!module.contains("use tcl_registry::"), "{module}");
    assert!(module.contains("use crate::spec::CommandSpec;"), "{module}");
}

/// `IP::ttl` and `ip_ttl` are both real iRules commands. Filing them at
/// one path emitted two files there and one `mod` line, so the pack
/// shipped one of the two and lost the other without saying so.
#[test]
fn two_commands_the_registry_files_apart_are_exported_apart() {
    crate::install_surfaces();
    let export = export_of(&["IP::ttl", "ip_ttl"], "demo", "f5-irules");
    assert_eq!(export["collisions"], json!([]));
    let paths = paths(&export);
    assert!(
        paths.contains(&"rust/tcl-registry/src/commands/demo/ip__ttl.rs"),
        "{paths:?}"
    );
    assert!(
        paths.contains(&"rust/tcl-registry/src/commands/demo/ip_ttl.rs"),
        "{paths:?}"
    );
    let module = module_source(&export, "rs-mod");
    assert!(module.contains("mod ip__ttl;"), "{module}");
    assert!(module.contains("mod ip_ttl;"), "{module}");
}

/// A collision no naming rule can resolve — the two names differ only in
/// a character no identifier carries — is reported rather than resolved
/// by whichever file the export happened to write last.
#[test]
fn a_residual_path_collision_is_reported_beside_the_files() {
    crate::install_surfaces();
    let export = export_of(&["a-b", "a_b"], "demo", "tcl9.0");
    assert_eq!(
        export["collisions"],
        json!([{
            "path": "rust/tcl-registry/src/commands/demo/a_b.rs",
            "commands": ["a-b", "a_b"],
        }])
    );
}

/// `commands/tcl/` is a real, populated directory. A whole-file `mod.rs`
/// offered for it is a drop-in that deletes every command already there.
#[test]
fn a_shipped_directory_is_exported_as_an_addition_not_a_replacement() {
    crate::install_surfaces();
    let export = export_of(&["greet"], "tcl", "tcl9.0");
    let shipped = kinds(&export);
    assert!(shipped.contains(&"rs-mod-add"), "{shipped:?}");
    assert!(!shipped.contains(&"rs-mod"), "{shipped:?}");
    let paths = paths(&export);
    assert!(
        !paths.contains(&"rust/tcl-registry/src/commands/tcl/mod.rs"),
        "{paths:?}"
    );
    let module = module_source(&export, "rs-mod-add");
    assert!(module.contains("NOT A DROP-IN FILE"), "{module}");
    assert!(!module.contains("pub fn tcl_command_specs()"), "{module}");

    // A directory the registry does not ship is still a whole file.
    let fresh = export_of(&["greet"], "mylib", "tcl9.0");
    assert!(kinds(&fresh).contains(&"rs-mod"), "{:?}", kinds(&fresh));
}

/// A **programmed** document is never rewritten: a form edit stands as a
/// patch pack over it (E-R12). The export renders what the registry
/// actually answers with, so it renders the override — not the
/// declaration the program computed before it.
#[test]
fn the_export_renders_a_standing_patch_not_the_document_under_it() {
    crate::install_surfaces();
    let program = "speclib fleet 1 {\n    foreach name {alpha} {\n        command fleet::$name {\n            synopsis {fleet::$name}\n            arity 0\n        }\n    }\n}\n";
    let mut store = PackStore::from_source(program);
    assert!(
        store.programmed().is_some(),
        "the document must be a program"
    );
    let mut edited = store
        .draft("fleet::alpha")
        .expect("the declared command")
        .clone();
    edited.insert(
        "hover".to_owned(),
        json!({ "summary": "patched by the form", "synopsis": [], "snippet": "",
                "source": "", "examples": "", "return_value": "" }),
    );
    store.set_command("fleet::alpha", &edited, false);
    assert_eq!(store.source(), program, "the program was rewritten");
    assert!(
        store.patch_source().is_some(),
        "the edit did not become a patch"
    );

    // Re-exporting source cannot include an independently retained form patch.
    let rendered_from_source = pack_export(store.source(), "demo", "tcl9.0");
    assert!(
        !rendered_from_source
            .to_string()
            .contains("patched by the form"),
        "the patch cannot be in the document — that is what makes it a patch"
    );

    let export = pack_export_from(&store, "demo", "tcl9.0");
    let rendered = export["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|f| f["command"] == json!("fleet::alpha"))
        .and_then(|f| f["source"].as_str())
        .expect("the rendered .rs");
    assert!(rendered.contains("patched by the form"), "{rendered}");
    // Both halves of the studio's state are in the export, so reloading
    // the pair restores what the author was looking at.
    assert!(
        paths(&export).contains(&"fleet-studio-overrides.tclspec"),
        "{:?}",
        paths(&export)
    );
}

#[test]
fn an_unknown_command_loads_as_none() {
    crate::install_surfaces();
    assert!(load_command("definitely::not::a::command", "tcl9.0").is_none());
}

#[test]
fn every_browsable_dialect_resolves_to_a_populated_registry() {
    crate::install_surfaces();
    for (name, _) in browsable_dialects() {
        assert!(
            !command_names(name).is_empty(),
            "{name} resolved to an empty registry"
        );
    }
}

#[test]
fn pack_formatting_uses_the_shared_spectcl_profile() {
    crate::install_surfaces();
    let source = "speclib demo 1 {\ncommand foo {\nsynopsis {foo value}\narity 1\n}\n}";
    assert_eq!(
        format_pack(source),
        "speclib demo 1 {\n    command foo {\n        synopsis {foo value}\n        arity 1\n    }\n}\n"
    );
}

#[test]
fn every_nested_property_names_the_form_row_it_is_edited_in() {
    crate::install_surfaces();
    for nested in schema::NESTED_FIELDS {
        assert!(
            schema::command_field(nested.field).is_some()
                || schema::subcommand_field(nested.field).is_some(),
            "{} is edited under {}, which is not a spec field",
            nested.key,
            nested.field
        );
        assert_eq!(
            schema::to_json()["nestedFields"]
                .as_array()
                .and_then(|rows| rows.iter().find(|row| row["key"] == nested.key))
                .map(|row| row["field"].clone()),
            Some(json!(nested.field)),
            "{} must carry its owning row on the wire",
            nested.key
        );
    }
}

#[test]
fn schema_json_carries_both_tables() {
    crate::install_surfaces();
    let schema = schema::to_json();
    assert_eq!(
        schema["command"].as_array().map(Vec::len),
        Some(schema::COMMAND_FIELDS.len())
    );
    assert_eq!(
        schema["subcommand"].as_array().map(Vec::len),
        Some(schema::SUBCOMMAND_FIELDS.len())
    );
    assert_eq!(schema["command"][0]["key"], "name");
    assert_eq!(
        schema["nestedFields"].as_array().map(Vec::len),
        Some(schema::NESTED_FIELDS.len())
    );
    assert_eq!(schema["nestedFields"][0]["key"], "taints_var_write");
    assert!(schema["nestedFields"][0]["help"].as_str().is_some());
    assert!(
        schema["nestedFields"][0]["example"]["code"]
            .as_str()
            .is_some()
    );
}
