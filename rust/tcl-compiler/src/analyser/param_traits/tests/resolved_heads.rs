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

//! Traits through declared stubs and resolved heads: document declarations, aliases, renames, shadowed built-ins and positioned bodies.

use super::*;

#[test]
fn declaration_retains_symbolic_caller_name_without_caller_identity() {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let declaration = "proc p {v} {upvar 1 $v alias; set alias 1}";
    for (called, source) in [
        (false, declaration.to_owned()),
        (true, format!("{declaration}; p target")),
    ] {
        let identities = crate::realm::document_realm_bindings(
            &source,
            tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
            registry,
        );
        let commands = segment_commands_with_offset_and_config(&source, 0, LexerConfig::default());
        let script = identities
            .executed_script_for_word(commands[0].argv.last().unwrap().span)
            .unwrap();
        let env = TraitScanEnv {
            surface: DocumentCommandSurface::new(registry, None),
            config: LexerConfig::default(),
            identities: &identities,
            executed_source: Some(script),
            original_logical_body: None,
        };
        assert!(caller_frame_upvar_params(&["v"], script.try_text().unwrap(), env).contains("v"));
        assert_eq!(env.has_actual_procedure_entry(), called);
        assert!(caller_frame_literal_targets(script.try_text().unwrap(), env).is_empty());
    }
}
