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

//! Materialized footprints and installer projections: aliases, availability and stale owners.

use super::*;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_model::input::ResolvedAnalysisInput;

#[test]
fn materialized_bodies_keep_the_original_entry_availability_phase() {
    // naming.diagnostic.original-materialized-write-footprint
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-materialized-write-footprint.md
    // Exact source/API phase selection only. The explicit entry has no
    // native interpreter, body-entry, worker or successful store receipt.
    use tcl_dialect::model::InvocationRealm;
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry();
    let registry = context.commands();
    let profile = tcl_dialect::DialectProfile::find("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let input = ResolvedAnalysisInput::new(profile, profile, Arc::clone(&context), config);
    assert!(
        context
            .context()
            .resolve_spec(registry.facts(), "time")
            .is_none()
    );
    assert!(
        context
            .context()
            .resolve_spec_in_realm(
                registry.facts(),
                "time",
                InvocationRealm::InterpreterRuntime,
            )
            .is_some()
    );
    let source = "eval time {set output VALUE}";
    for (realm, _expected) in [
        (InvocationRealm::RuleLoader, false),
        (InvocationRealm::InterpreterRuntime, true),
    ] {
        let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
            invocation_realm: realm,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            ..Default::default()
        };
        let unit = CompilationUnit::build_with_analysis_input(
            source,
            UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config,
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            Some(&entry),
            &input,
        );
        assert!(entry.native_entry.is_none());
        let script = &unit.ir_module.top_level;
        let tokens = script
            .retained_source_tokens_for_statement(script.statements.last().unwrap())
            .unwrap();
        let binding = tokens.source_binding().unwrap();
        assert_eq!(binding.invocation_realm(), Some(realm));
    }
}
