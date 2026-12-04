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

//! The field-coverage tables stay true against the live registry: the draft a
//! shipped command seeds carries every key the tables claim, and a registry
//! binding survives a render.

use serde_json::Value;
use tcl_spec_studio::coverage::{
    CLAUSE_GRAMMAR_SPEC, CLAUSE_ROW, CLAUSE_SLOT, DEFAULT_CLAUSE, Field, Surface,
};
use tcl_spec_studio::{draft, render_rs};

/// The draft keys a coverage entry claims; empty for an exclusion.
fn claimed(surface: Surface) -> Vec<&'static str> {
    match surface {
        Surface::Key(k) | Surface::Expression(k) => vec![k],
        Surface::Keys(ks) => ks.to_vec(),
        Surface::Excluded(_) => Vec::new(),
    }
}

/// The keys of a JSON object, or a panic naming `what` when it is not one.
fn object_keys<'a>(what: &str, value: &'a Value) -> Vec<&'a str> {
    value
        .as_object()
        .unwrap_or_else(|| panic!("{what} seeds a JSON object"))
        .keys()
        .map(String::as_str)
        .collect()
}

/// Every `Key` / `Keys` entry names a key the seeded draft really holds.
fn assert_carried(what: &str, table: &[Field], keys: &[&str]) {
    for field in table {
        if matches!(field.surface, Surface::Excluded(_) | Surface::Expression(_)) {
            continue;
        }
        for key in claimed(field.surface) {
            assert!(
                keys.contains(&key),
                "{what}::{} claims draft key `{key}`, which the seeder never writes",
                field.name
            );
        }
    }
}

/// The clause-grammar types are nested: the grammar, its head row, each slot and
/// the default clause each carry a key per field. `if`'s grammar exercises every
/// one — a head, a keyword row, a tail, and a default clause.
#[test]
fn the_clause_grammar_types_are_fully_surfaced() {
    crate::install_surfaces();
    let registry = tcl_registry::default_registry();
    let spec = registry.get("if").expect("`if` is a core command");
    assert!(
        spec.clause_grammar.is_some(),
        "`if` declares a clause grammar"
    );
    let drafted = draft::from_command_spec(spec)["clause_grammar"].clone();
    assert_carried(
        "ClauseGrammarSpec",
        CLAUSE_GRAMMAR_SPEC,
        &object_keys("ClauseGrammarSpec", &drafted),
    );
    assert_carried(
        "ClauseRow",
        CLAUSE_ROW,
        &object_keys("ClauseRow", &drafted["head"]),
    );
    assert_carried(
        "ClauseSlot",
        CLAUSE_SLOT,
        &object_keys("ClauseSlot", &drafted["head"]["slots"][0]),
    );
    assert_carried(
        "DefaultClause",
        DEFAULT_CLAUSE,
        &object_keys("DefaultClause", &drafted["default_clause"]),
    );
}

/// A descriptor the registry really declares survives the round trip —
/// `set`'s handle binding, seeded from the live registry.
#[test]
fn a_live_registry_binding_round_trips() {
    crate::install_surfaces();
    let registry = tcl_registry::registry::CommandRegistry::build_default();
    let spec = registry.get("set").expect("set is a core command");
    assert!(
        spec.binds_handle.is_some(),
        "`set` declares the handle binding this test exists to round-trip"
    );
    let source = render_rs::render(&draft::from_command_spec(spec));
    assert!(
        source.contains("binds_handle: Some(&HandleBindingSpec { name_from: HandleName::Word(0), "),
        "the live binding must render as a literal:\n{source}"
    );
}
