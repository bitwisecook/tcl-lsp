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

//! Moved from `tcl-compiler/src/interprocedural/completion.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p10-parent-use
// p10-parent-use
use std::sync::Arc;
use tcl_compiler::command_binding::ModuleInvocationSource;
use tcl_compiler::command_binding::OriginalInvocationSourcePurpose;
use tcl_compiler::command_binding::SourceAnalysisEntry;
use tcl_compiler::registry_invocation::InvocationMetadataContext;
use tcl_compiler::registry_invocation::OwnedInvocationMetadataContext;
use tcl_model::input::ResolvedAnalysisInput;
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use

#[test]
fn original_module_completion_uses_actual_native_or_logical_entry_purpose() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // A real source-only completion model cannot borrow a held Native Jim entry.
    let source = "if {1} {set value VALUE}";
    for native in [true, false] {
        let environment = tcl_registry::model::ingress::resolve_known_environment(if native {
            "jimtcl"
        } else {
            "tcl9.1"
        })
        .unwrap();
        let profile = if native {
            environment.unit_profile()
        } else {
            tcl_dialect::DialectProfile::plain_tcl()
        };
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            environment.default_context_registry(),
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let (_owner, entry) = if native {
            let (owner, held) =
                crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
            (
                Some(owner),
                SourceAnalysisEntry {
                    metadata_context: OwnedInvocationMetadataContext::for_source_input(Some(
                        &input,
                    )),
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        profile,
                    )),
                    native_compilation:
                        tcl_compiler::environment_ingress::authoring_native_compilation(),
                    native_entry: Some(Arc::new(held)),
                    ..Default::default()
                },
            )
        } else {
            (
                None,
                SourceAnalysisEntry::for_logical_source(&input).unwrap(),
            )
        };
        let registry = input.borrowed_context_registry().commands();
        let mut lowerer =
            tcl_compiler::lowering::Lowerer::with_config(registry.facts(), input.lexer_config())
                .with_dialect(Some(input.unit_profile()))
                .with_resolved_analysis_input(input.clone());
        lowerer.set_source_analysis_options(entry.options());
        lowerer.lower(source);
        let module = lowerer.finish_module(source);
        let metadata = InvocationMetadataContext::for_module(registry.facts(), &module).unwrap();
        assert!(metadata.permits_logical_source_names());
        assert_eq!(
            module.original_invocation_source_purpose(registry.facts(), metadata),
            Some(if native {
                OriginalInvocationSourcePurpose::Execution
            } else {
                OriginalInvocationSourcePurpose::Logical
            })
        );
    }
}
