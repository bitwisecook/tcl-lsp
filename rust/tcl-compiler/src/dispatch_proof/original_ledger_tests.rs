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

use super::*;
use crate::compilation_unit::{CompilationUnit, UnitBuildOptions};

#[test]
fn held_jim_entry_receives_no_authored_pristine_dispatch_proof() {
    // naming.compiler.original-dispatch-ledger-subjects
    // docs/design/analysis/name-resolution-proofs/compiler-original-dispatch-ledger-subjects.md
    // Genuine software VM entry; no external Jim execution or trace result.
    let profile = tcl_dialect::DialectProfile::find("jimtcl").unwrap();
    let context =
        tcl_registry::model::ingress::resolve_environment("jimtcl").default_context_registry();
    let registry = context.commands();
    let (_owner, captured) = crate::environment_ingress::captured_native_entry_with_owner(profile);
    assert!(captured.command_name_policy().is_none());
    let entry = crate::command_binding::SourceAnalysisEntry {
        native_entry: Some(std::sync::Arc::new(captured)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: crate::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let unit = CompilationUnit::build_with_context_registry(
        "llength {A B}",
        UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_dialect(profile.name),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(&context),
    );
    let metadata = crate::registry_invocation::InvocationMetadataContext::for_module(
        registry.facts(),
        &unit.ir_module,
    )
    .unwrap();
    assert!(metadata.permits_logical_source_names());
    assert_eq!(
        unit.ir_module
            .original_invocation_source_purpose(registry.facts(), metadata),
        Some(crate::command_binding::OriginalInvocationSourcePurpose::Execution)
    );
    let executable = unit
        .top_level
        .semantic_facts
        .executable()
        .function()
        .unwrap();
    let proofs = analyse_original_dispatch_stability(
        executable,
        DispatchEntryAssumption::PristineRegistryWorld,
        registry.facts(),
        Some(metadata),
    );
    assert!(proofs.sites.is_empty());
}
