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

#[test]
fn native_jim_alias_metadata_cannot_use_raw_logical_name_eligibility() {
    // naming.analysis.selected-scope-alias-role-metadata
    // docs/design/analysis/name-resolution-proofs/selected-scope-alias-role-metadata.md
    // Real software entry and original source only; no external Jim execution.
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
    let unit = crate::compilation_unit::CompilationUnit::build_with_context_registry(
        "global imported",
        crate::compilation_unit::UnitBuildOptions {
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
    let statement = unit.ir_module.top_level.statements.first().unwrap();
    let tokens = statement.tokens().unwrap();
    assert_eq!(
        tokens
            .source_binding
            .as_ref()
            .unwrap()
            .original_invocation_source_purpose(tokens, metadata, registry.facts(),),
        Some(crate::command_binding::OriginalInvocationSourcePurpose::Execution)
    );
    assert!(
        super::original_scope_alias_call(registry.facts(), Some(metadata), statement).is_none()
    );
}
