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

//! The catalogues name every variant of the registry's vocabularies once, and
//! describe each.

use tcl_spectcl::catalogue::*;

#[test]
fn catalogue_keys_are_unique() {
    crate::install_surfaces();
    for cat in [
        ARG_ROLES,
        TCL_TYPES,
        BODY_KINDS,
        SCRIPT_TIMINGS,
        SCRIPT_LOOKUP_SCOPES,
        IRULES_SOURCE_FLOWS,
        VARIABLE_SCOPES,
        ARG_PRESENTATIONS,
        STORAGE_TYPES,
        BYTE_ARRAY_EFFECTS,
        SOURCE_DEPRECATION_ADVICE,
        SOURCE_PATH_OPERATIONS,
        SOURCE_INDEX_BOUNDS,
        CHANNEL_CONFIGURATIONS,
        SOURCE_CONFIGURATION_REFERENCES,
        COMMAND_TABLE_EFFECTS,
        PATTERN_TYPES,
        TAINT_TRANSFORM_CONDITIONS,
        TAINT_NUMERIC_COERCIONS,
        FORMAT_TYPES,
        FORM_KINDS,
        DEFINED_SYMBOL_KINDS,
        SIDE_EFFECT_TARGETS.as_slice(),
        CONNECTION_SIDES,
        LOWERING_HOOKS,
        CODEGEN_HOOKS,
        INLINE_CODEGEN_HOOKS,
        ANALYSER_HOOKS,
        arg_role_resolver_native(),
        command_prefix_resolver_native(),
        script_timing_resolver_native(),
        const_fold_native(),
        const_fold_versioned_native(),
        taint_sink_gate_native(),
        context_gate_native(),
        literal_argument_validator_native(),
        clause_shape_check_native(),
        option_arity_native(),
        constraints_native(),
        semantics_native(),
        evaluate_native(),
        facts_native(),
        NATIVE_EVAL_IDS,
        LANGUAGE_PROFILES,
        HOST_KINDS,
        EXACTNESS,
        CONTEXT_DEPENDENCIES,
        OUTCOME_KINDS,
        DECLARED_EFFECTS,
        EVALUATE_REASONS,
        &TRAITS,
        TAINT_COLOURS.as_slice(),
        DIALECTS.as_slice(),
    ] {
        let mut seen: Vec<&str> = Vec::new();
        for entry in cat {
            assert!(
                !seen.contains(&entry.key),
                "duplicate catalogue key {}",
                entry.key
            );
            assert!(!entry.doc.is_empty(), "{} has no description", entry.key);
            seen.push(entry.key);
        }
    }
}
