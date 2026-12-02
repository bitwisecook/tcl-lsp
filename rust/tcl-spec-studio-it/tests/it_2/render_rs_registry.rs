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

//! The Rust renderer against the live registry: namespaced commands keep
//! their separator in the suggested file, the draft of a shipped command
//! renders its descriptors, and hooks round-trip.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use tcl_spec_studio::draft::{self, Draft};
use tcl_spec_studio::render_rs::{render, suggested_path};

fn as_str(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// The convention is not a table written here: it is what the registry's
/// thousand-odd command files already do, so the claim is checked against
/// every shipped command.
#[test]
fn every_shipped_namespaced_command_keeps_its_separator() {
    crate::install_surfaces();
    let mut checked = 0_usize;
    for pack in tcl_registry::installed().surfaces() {
        for spec in pack.specs() {
            if !tcl_syntax::naming::unroot_rooted_key(spec.name)
                .unwrap_or(spec.name)
                .contains("::")
            {
                continue;
            }
            let path = suggested_path(spec.name, pack.id);
            let stem = path.rsplit('/').next().unwrap();
            assert!(
                stem.contains('_'),
                "{} lost its namespace separator: {path}",
                spec.name
            );
            assert_eq!(
                stem.contains("__"),
                !pack.id.starts_with("tcllib:"),
                "{path}"
            );
            checked += 1;
        }
    }
    assert!(checked > 500, "only {checked} namespaced commands checked");
}

#[test]
fn invalid_taint_link_is_not_rendered_without_var_write_role() {
    crate::install_surfaces();
    let out = render(&invalid_non_write_taint_draft());
    assert!(!out.contains("taints_var_write: true"), "{out}");
}

/// `irules` ships four pairs that met at one path under the old rule —
/// `IP::addr`/`ip_addr`, `IP::protocol`/`ip_protocol`, `IP::tos`/`ip_tos`,
/// `IP::ttl`/`ip_ttl` — and the registry files each pair in two modules.
/// An export of that pack wrote one of each pair over the other, and the
/// `mod.rs` declared the module once.
///
/// The pack as a whole is the assertion, not the four pairs: no two of its
/// commands may propose one file. (`tcl` and `tcllib` cannot make the same
/// claim — they ship the operator commands, whose names are punctuation
/// and carry no identifier to be distinct in. That residual is what
/// `pack_export` reports.)
#[test]
fn no_two_shipped_irules_commands_propose_the_same_file() {
    crate::install_surfaces();
    let pack = tcl_registry::installed()
        .surface("irules")
        .expect("the irules pack");
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for spec in pack.specs() {
        // One command may ship under both its bare and its fully-qualified
        // spelling, and the registry files those in one module.
        let command = tcl_syntax::naming::unroot_rooted_key(spec.name)
            .unwrap_or(spec.name)
            .to_owned();
        let path = suggested_path(spec.name, pack.id);
        if let Some(other) = seen.insert(path.clone(), command.clone())
            && other != command
        {
            panic!("{other} and {command} both render to {path}");
        }
    }
    assert_eq!(
        suggested_path("IP::ttl", "irules"),
        "rust/tcl-lib-irules/src/ip__ttl.rs"
    );
    assert_eq!(
        suggested_path("ip_ttl", "irules"),
        "rust/tcl-lib-irules/src/ip_ttl.rs"
    );
}

/// `return`'s `-errorstack` is the registry's real `OptionArity::Hook`.
///
/// Seeding cannot recover `errorstack_value` from a function pointer, so
/// the arity seeds with an empty `hook` slot, the note names that one
/// option rather than the whole `options` field, and supplying the
/// expression both renders it and clears the note.
#[test]
fn option_arity_hook_round_trips_once_supplied() {
    crate::install_surfaces();
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    let spec = reg.get("return").expect("return is a core command");
    let mut d = draft::from_command_spec(spec);

    // Seeded: the hook slot exists and is empty.
    let opts = d["options"].as_array().expect("options array").clone();
    let hooked: Vec<&str> = opts
        .iter()
        .filter(|o| as_str(&o["value"]["arity"]["kind"]) == "Hook")
        .map(|o| as_str(&o["name"]))
        .collect();
    assert_eq!(
        hooked,
        vec!["-errorstack"],
        "one option consumes via a hook"
    );

    // Unfilled: the TODO names the option, not the whole field.
    let out = render(&d);
    assert!(
        out.contains("`-errorstack` consumes a computed number of words"),
        "note must name the option, got:\n{out}"
    );
    assert!(
        !out.contains("`options` is set on the source command"),
        "the whole options field must not be reported unreadable:\n{out}"
    );

    // Supplied: it renders as a real arity and the note is gone.
    let mut filled = opts;
    for opt in &mut filled {
        if as_str(&opt["value"]["arity"]["kind"]) == "Hook" {
            opt["value"]["arity"]["hook"] = json!("crate::hooks::errorstack_value");
        }
    }
    d.insert("options".into(), Value::Array(filled));
    let out = render(&d);
    assert!(
        out.contains("arity: OptionArity::Hook(crate::hooks::errorstack_value),"),
        "supplied hook must render:\n{out}"
    );
    assert!(
        !out.contains("consumes a computed number of words"),
        "note must clear once supplied:\n{out}"
    );
}

#[test]
fn original_abstract_grammar_rust_render_keeps_the_shared_named_descriptor() {
    crate::install_surfaces();
    // naming.tcloo.original-abstract-manufacturer-public-visibility
    // docs/design/analysis/name-resolution-proofs/tcloo-original-abstract-manufacturer-public-visibility.md
    let registry = tcl_registry::CommandRegistry::build_default();
    let seeded = draft::from_command_spec(registry.get("oo::abstract").unwrap());
    let rendered = render(&seeded);
    assert!(
        rendered
            .contains("definition_body: tcl_registry::definer::named_grammar(\"tcloo-abstract\")")
    );
    assert!(rendered.contains("manufacturer_methods:"));
}

fn invalid_non_write_taint_draft() -> Draft {
    let registry = tcl_registry::CommandRegistry::build_default();
    let entry = registry.get("entry").expect("Tk entry spec");
    let seeded = draft::from_command_spec(entry);
    let mut option = seeded["options"]
        .as_array()
        .expect("entry options")
        .iter()
        .find(|option| as_str(&option["name"]) == "-textvariable")
        .expect("entry -textvariable")
        .clone();
    option["value"]["role"] = json!("Value");
    option["value"]["also_role"] = Value::Null;
    option["value"]["taints_var_write"] = json!(true);
    let mut draft = draft::default_command_draft();
    draft.insert("name".into(), json!("probe"));
    draft.insert("options".into(), Value::Array(vec![option]));
    draft
}
