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

//! The command-registry spec studio.
//!
//! Everything behind the studio's web UI, with no browser or WASM in the
//! picture: browse the live command registry, edit every field of a
//! `CommandSpec`, and render the result as a registry `.rs` source file or as
//! a Tcl dialect stub. The `tcl-spec-studio-wasm` crate is a thin
//! `wasm-bindgen` facade over the functions here, so the same code backs the
//! browser app and any native caller.
//!
//! The pieces:
//!
//! - [`schema`] — one entry per `CommandSpec` / `SubCommand` field, driving
//!   the form, the draft model, and the renderer from a single table.
//! - [`catalogue`] — the registry's enum and bitflag vocabularies, with
//!   compile-time witnesses that they stay complete.
//! - [`help`] — the long-form, Tcl-developer-facing help behind the form's
//!   **?** buttons and the Reference tab, with tests that keep it covering
//!   every field, group, and catalogue.
//! - [`coverage`] — the same idea one level down: exhaustive *destructurings*
//!   of the `CommandSpec` family, so a new registry **field** breaks the build
//!   until it is surfaced in the studio (or explicitly excluded).
//! - [`relations`] — which settings are read together, so a help surface
//!   can link a field to the rest of its cluster rather than describing it
//!   as though it stood alone.
//! - [`draft`] — the JSON draft model, and seeding a draft from a live spec.
//! - [`render_rs`] — draft → registry `.rs` source, copyright banner included.
//! - [`render_stub`] — draft → `# tcl-lsp: stub` block or `.tcl.stubs` file.
//! - [`render_spectcl`] — draft → `.tclspec` spec pack, the loader's inverse.
//! - [`format_pack`] — `.tclspec` source → the shared Tcl formatter under the
//!   Tcl 9 + `SpecTcl` profile used by the studio's code editors.
//! - [`infer`] — Tcl package sources → draft specs, via the real analyser.
//! - [`versions`] — the same, over several *releases* of one package, so the
//!   lifecycle fields carry a range the releases actually witness rather than
//!   whatever version the newest snapshot happens to declare.
//! - [`corpus`] — the shape heuristics the importer layers on top: option
//!   tables, mode-word subcommands, closed value sets and callback arity, read
//!   deterministically out of a proc's body with an evidence line each.
//! - [`sample`] — the Test tab's engine: a sample of Tcl analysed with the pack
//!   installed, plus a per-word explanation of which spec field produced it.
//! - [`store`] — the studio's **models**, kept away from every UI: the
//!   immutable built-ins, the DSL-text-backed pack store, and the one
//!   resolution facade that merges them under the shipped collision policy.
//! - [`spectcl`] — `.tclspec` spec packs → live `CommandSpec`s, read from the
//!   CST and never executed.
//!
//! Two of those are re-exports rather than modules of this crate. [`spectcl`]
//! and [`catalogue`] were written here, where the DSL was designed, and now
//! live in `tcl-spectcl` — the LSP server loads packs at workspace init and
//! cannot reasonably depend on a draft model, a `.rs` renderer, and a schema
//! coverage gate to do it. The studio's surface is unchanged: same paths, same
//! types, and the equivalence gate in `tests/spectcl_ports.rs` still tests the
//! very loader the server runs.

pub mod corpus;
pub mod coverage;
pub mod draft;
pub mod environment;
pub mod examples;
pub mod help;
pub mod infer;
pub mod reference;
pub mod relations;
pub mod render_rs;
pub mod render_spectcl;
pub mod render_stub;
pub mod sample;
pub mod schema;
pub mod store;
pub mod versions;

pub use tcl_spectcl::catalogue;
pub use tcl_spectcl::loader as spectcl;

use serde_json::{Value, json};
use tcl_dialect::DialectProfile;
use tcl_dialect::model::EnvironmentRegistry;
use tcl_lsp_core::formatting::{FormatterConfig, format_tcl};

/// Dialects the studio offers, as `(registry name, label)`, in picker order:
/// the selectable environments, `Language` before `Packages`, then by name.
///
/// Only an environment with a catalogue profile is listed, because the studio
/// resolves a name through [`environment::catalogue_dialect_or_default`], which
/// sends an environment with none to the default. `jim` and `tk` are therefore
/// not here: `tk` is a library pin rather than a profile, and the Tk commands
/// are already browsable under every Tcl-version profile.
pub fn browsable_dialects() -> impl Iterator<Item = (&'static str, &'static str)> {
    EnvironmentRegistry::compiled_selectable()
        .iter()
        .filter_map(|environment| {
            let profile = DialectProfile::find(environment.id.as_str())?;
            Some((profile.name, &*environment.display_name))
        })
}

/// Format a `SpecTcl` pack with the same Tcl formatter used by the LSP and CLI.
///
/// A `.tclspec` file is Tcl 9 source extended by the `SpecTcl` command layer,
/// so the formatter grammar and registry come from that resolved profile.
#[must_use]
pub fn format_pack(source: &str) -> String {
    let config = FormatterConfig::for_dialect("spectcl");
    format_tcl(source, &config, environment::store_for_dialect("spectcl"))
}

/// The command names available in `dialect`, sorted.
#[must_use]
pub fn command_names(dialect: &str) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = environment::store_for_dialect(dialect)
        .command_names()
        .collect();
    names.sort_unstable();
    names
}

/// An index of `dialect`'s commands for the studio's browser: the name, a
/// short summary, and whether the spec declares subcommands or options.
#[must_use]
pub fn command_index(dialect: &str) -> Value {
    let registry = environment::store_for_dialect(dialect);
    let mut names: Vec<&str> = registry.command_names().collect();
    names.sort_unstable();
    let entries: Vec<Value> = names
        .into_iter()
        .filter_map(|name| {
            let spec = registry.get(name)?;
            Some(json!({
                "name": name,
                "summary": spec.hover.map_or("", |h| h.summary),
                // A catalogue listing shows what the spec declares, unfiltered:
                // there is no document, and so no resolved package-version floor.
                "synopsis": spec.primary_synopsis(None).unwrap_or(""),
                "subcommands": spec.subcommands.len(),
                "options": spec.options.len(),
                "deprecated": spec.deprecated_replacement.is_some(),
                // Provenance: the `commands/<pack>/` module this very spec is
                // declared in. Asked with the resolved spec, not the name, so
                // a dialect that re-declares a core command is filed under the
                // declaration it actually registered.
                "pack": tcl_registry::registry::spec_pack_of(spec),
                // The other packs that declare the same name, when there are
                // any — `close` is authored in `tcl`, `expect` and `irules`.
                "also_in": tcl_registry::registry::spec_packs_of(name)
                    .iter()
                    .filter(|id| Some(**id) != tcl_registry::registry::spec_pack_of(spec))
                    .collect::<Vec<_>>(),
            }))
        })
        .collect();
    json!({ "dialect": dialect, "commands": entries })
}

/// Seed a draft from the live registry's spec for `name` under `dialect`.
///
/// Returns `None` when the dialect does not have that command.
#[must_use]
pub fn load_command(name: &str, dialect: &str) -> Option<Value> {
    let spec = environment::store_for_dialect(dialect).get(name)?;
    let mut d = draft::from_command_spec(spec);
    d.insert(draft::SOURCE_DIALECT_KEY.to_owned(), json!(dialect));
    Some(Value::Object(d))
}

/// The authoring packs `dialect` actually browses, with the commands each
/// contributes — the studio's top-level navigation.
///
/// Only packs that reach this dialect are listed, so the Tcl 8.4 picker does
/// not offer an empty **F5 iRules** heading. Ordering is
/// the installed surfaces': core language, then
/// the libraries that layer on it, then the vendor and authoring surfaces.
#[must_use]
pub fn pack_catalogue(dialect: &str) -> Value {
    let registry = environment::store_for_dialect(dialect);
    let mut counts: std::collections::HashMap<&'static str, usize> =
        std::collections::HashMap::new();
    for name in registry.command_names() {
        if let Some(spec) = registry.get(name)
            && let Some(pack) = tcl_registry::registry::spec_pack_of(spec)
        {
            *counts.entry(pack).or_default() += 1;
        }
    }
    let packs: Vec<Value> = tcl_registry::installed()
        .surfaces()
        .iter()
        .filter_map(|pack| {
            let commands = counts.get(pack.id).copied()?;
            Some(json!({
                "id": pack.id,
                "label": pack.label,
                "blurb": pack.blurb,
                "commands": commands,
                "path": pack.source_dir,
            }))
        })
        .collect();
    json!({ "dialect": dialect, "packs": packs })
}

/// Every artefact a finished pack produces, in one call.
///
/// The studio's outputs were per-command: one rendered `.rs` for whichever
/// draft the form happened to hold, one stub for the same. But the unit of
/// work is the **pack** — an author builds a library command by command and
/// then ships the set, and assembling that set by opening each command and
/// pressing Download is exactly the mechanical transcription the studio
/// exists to remove.
///
/// So the export is the pack: its `.tclspec` source, one `.rs` per command
/// under `commands/<pack>/`, the `mod.rs` that declares and collects them
/// (which a contributor otherwise writes by hand — see
/// [`command-registry.md`](../../../docs/design/compiler/command-registry.md),
/// "to add a command"), and the dialect stub in both spellings.
///
/// The reply names the document's `speclib` and the dialect, lists the
/// commands, and carries every file with the `kind` that says which surface
/// reads it. `pack` is the registry directory, not the pack's name: it
/// decides where the `.rs` files land and what the collector is called.
///
/// It also carries `collisions`: the paths two commands were both rendered to.
/// [`render_rs::suggested_path`] keeps the registry's own spelling, so
/// `IP::ttl` and `ip_ttl` no longer meet — but `a-b` and `a_b` still do, and
/// an export that quietly filed one over the other is exactly the failure this
/// reports.
#[must_use]
pub fn pack_export(source: &str, pack: &str, dialect: &str) -> Value {
    pack_export_from(&store::PackStore::from_source(source), pack, dialect)
}

/// [`pack_export`] against a store that is already loaded.
///
/// The store, not the source, is the studio's state: a form edit against a
/// **programmed** document leaves the text alone and stands as a patch pack
/// over it (E-R12), so re-parsing the source here would render the pack as it
/// was before the edit. Every other wasm entry point runs against the cached
/// store; this is how the export joins them.
#[must_use]
pub fn pack_export_from(store: &store::PackStore, pack: &str, dialect: &str) -> Value {
    let commands = live_commands(store);
    let mut files = vec![json!({
        "kind": "spectcl",
        "path": format!("{}.tclspec", store.name()),
        "source": store.canonical(),
    })];
    // A standing patch is the document's other half, not a rewrite of it: the
    // author's program is never edited, so the export ships both packs the way
    // the studio holds them.
    if let Some(patch) = store.patch_source() {
        files.push(json!({
            "kind": "spectcl",
            "path": format!("{}.tclspec", store.patch_name()),
            "source": patch,
        }));
    }

    for (name, draft) in &commands {
        files.push(json!({
            "kind": "rs",
            "path": render_rs::suggested_path(name, pack),
            "source": render_rs::render(draft),
            "command": name,
        }));
    }

    if !commands.is_empty() {
        // Naming a shipped directory is the ordinary case — a contribution to
        // `tcl` is a handful of commands added to hundreds — and a whole-file
        // `mod.rs` offered for it is a drop-in that deletes the rest of the
        // pack. Rendered as an addition, it cannot be applied that way.
        let shipped = tcl_registry::installed()
            .surface(pack)
            .filter(|surface| surface.is_built());
        let form = if shipped.is_some() {
            render_rs::ModuleForm::Addition
        } else {
            render_rs::ModuleForm::Whole
        };
        let dir = shipped.map_or_else(
            || format!("rust/tcl-registry/src/commands/{pack}"),
            |surface| surface.source_dir.to_owned(),
        );
        let dir = format!("{dir}/mod.rs");
        files.push(json!({
            "kind": if shipped.is_some() { "rs-mod-add" } else { "rs-mod" },
            "path": if shipped.is_some() { format!("{dir}.additions") } else { dir },
            "source": render_rs::render_pack_module(&commands, pack, form),
        }));
    }

    let drafts: Vec<draft::Draft> = commands.iter().map(|(_, d)| d.clone()).collect();
    files.push(json!({
        "kind": "stub-file",
        "path": format!("{dialect}.tcl.stubs"),
        "source": render_stub::render(&drafts, render_stub::Mode::File, dialect),
    }));
    files.push(json!({
        "kind": "stub-inline",
        "path": "stubs.tcl",
        "source": render_stub::render(&drafts, render_stub::Mode::Inline, dialect),
    }));

    json!({
        "pack": store.name(),
        "dialect": dialect,
        "commands": commands.len(),
        "collisions": path_collisions(&commands, pack),
        "files": files,
    })
}

/// The commands the export renders: the document's, each at the definition
/// that is actually **live**.
///
/// A patch pack (E-R12) stands over the document's own declaration, and may
/// also declare a command the document never did — a form edit that renamed
/// one, or added one to a program. Both belong in the export, because both are
/// what the registry answers with.
fn live_commands(store: &store::PackStore) -> Vec<(String, draft::Draft)> {
    let mut out: Vec<(String, draft::Draft)> = store
        .commands()
        .iter()
        .map(|(name, draft)| {
            let live = store.effective_draft(name).unwrap_or(draft);
            (name.clone(), live.clone())
        })
        .collect();
    for standing in store.standing_overrides() {
        if out.iter().any(|(name, _)| *name == standing.command) {
            continue;
        }
        if let Some(draft) = store.patch_draft(&standing.command) {
            out.push((standing.command.clone(), draft.clone()));
        }
    }
    out
}

/// Every path more than one command renders to, with the commands that met
/// there — `[]` for a pack whose stems are all distinct.
///
/// The `mod.rs` can only declare such a module once, so a collision is a
/// command the contribution would lose. Reporting it is the whole of the
/// answer here: which of two names to change is the author's call, not one a
/// renderer can make for them.
fn path_collisions(commands: &[(String, draft::Draft)], pack: &str) -> Value {
    let mut at: Vec<(String, Vec<String>)> = Vec::new();
    for (name, _) in commands {
        let path = render_rs::suggested_path(name, pack);
        match at.iter_mut().find(|(known, _)| *known == path) {
            Some((_, names)) => names.push(name.clone()),
            None => at.push((path, vec![name.clone()])),
        }
    }
    Value::Array(
        at.into_iter()
            .filter(|(_, names)| names.len() > 1)
            .map(|(path, commands)| json!({ "path": path, "commands": commands }))
            .collect(),
    )
}

/// The dialect list the studio's picker shows.
#[must_use]
pub fn dialects() -> Value {
    Value::Array(
        browsable_dialects()
            .map(|(name, label)| json!({ "name": name, "label": label }))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_pack_exports_no_module_to_collect_nothing() {
        let store = store::PackStore::empty("demo");
        let export = pack_export(store.source(), "demo", "tcl9.0");
        let kinds: Vec<&str> = export["files"]
            .as_array()
            .expect("files")
            .iter()
            .filter_map(|f| f["kind"].as_str())
            .collect();
        assert!(!kinds.contains(&"rs-mod"), "{kinds:?}");
    }

    /// The picker lists the selectable environments that have a catalogue
    /// profile, each under a name the studio resolves back to itself, and
    /// leaves out the ones it would sink to the default.
    #[test]
    fn the_picker_lists_the_selectable_environments_with_a_catalogue_profile() {
        let offered: Vec<&str> = browsable_dialects().map(|(name, _)| name).collect();
        let expected: Vec<&str> = EnvironmentRegistry::compiled_selectable()
            .iter()
            .map(|environment| environment.id.as_str())
            .filter(|id| !matches!(*id, "jim" | "tk"))
            .collect();
        assert_eq!(offered, expected);
        assert!(
            !offered.contains(&"tcl"),
            "the lenient sink is not a choice"
        );
        for (name, label) in browsable_dialects() {
            assert_eq!(environment::catalogue_dialect_or_default(name), name);
            assert!(!label.is_empty(), "{name}");
        }
        assert!(offered.contains(&environment::DEFAULT_DIALECT));
        assert_eq!(dialects().as_array().map(Vec::len), Some(offered.len()));
    }
}
