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

//! Moved from `tcl-compiler/src/command_binding/own_object_configuration.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

#[test]
fn original_own_object_configuration_keeps_body_bom_and_parent_policy_separate() {
    crate::install_surfaces();
    // naming.tcloo.original-own-object-method-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-own-object-method-transfer.md
    // Original represented source transfer only, not a physical method-entry grant.
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    for bom in [tcl_lexer::LeadingBom::Skip, tcl_lexer::LeadingBom::Content] {
        let config = tcl_lexer::LexerConfig {
            leading_bom: bom,
            strict_quoting: true,
            braced_var: tcl_lexer::BracedVarStyle::FirstClose,
            ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
        };
        for (source, expected) in [
            (
                "oo::class create C {}; C create d; oo::objdefine d {method own {} {}}; d own",
                true,
            ),
            (
                "oo::class create C {}; C create d; oo::objdefine d {\u{feff}method own {} {}}; d own",
                false,
            ),
            (
                "\u{feff}oo::class create C {}; C create d; oo::objdefine d {method own {} {}}; d own",
                bom == tcl_lexer::LeadingBom::Skip,
            ),
        ] {
            let bindings = SourceCommandBindings::analyse_with_options(
                source,
                config,
                registry.facts(),
                tcl_compiler::command_binding::SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        profile,
                    )),
                    native_compilation:
                        tcl_registry::native_compilation::NativeCompilationContext {
                            mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                            ..Default::default()
                        },
                    ..Default::default()
                },
            );
            let offset = u32::try_from(source.rfind("d own").unwrap()).unwrap();
            let binding = bindings.invocation_at_source("d", offset);
            assert_eq!(
                binding.own_object_method_entries_at_dispatch().is_some(),
                expected,
                "{bom:?}: {source:?}"
            );
            assert!(
                bindings.matches_original_source_image(
                    &tcl_lexer::SourceImage::document(source),
                    config
                )
            );
            assert!(!bindings.matches_original_source_image(
                &tcl_lexer::SourceImage::document(&format!("{source} ")),
                config
            ));
            assert_eq!(config.braced_var, tcl_lexer::BracedVarStyle::FirstClose);
            assert!(config.strict_quoting);
        }
    }
}
