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

//! Moved from `tcl-compiler/src/command_binding/origin_inventory.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::SourceCommandBindings;

#[test]
fn original_math_body_inventory_keeps_extracted_bom_and_parent_origin() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Original conditional expression topology only; no native function registration.
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    for bom in [tcl_lexer::LeadingBom::Skip, tcl_lexer::LeadingBom::Content] {
        let config = tcl_lexer::LexerConfig {
            leading_bom: bom,
            braced_var: tcl_lexer::BracedVarStyle::FirstClose,
            ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
        };
        for (source, expected) in [
            ("eval {expr {abs(-3)}}", true),
            ("eval {\u{feff}expr {abs(-3)}}", false),
        ] {
            let bindings = SourceCommandBindings::analyse_with_options(
                source,
                config,
                registry.facts(),
                tcl_compiler::command_binding::SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        profile,
                    )),
                    ..Default::default()
                },
            );
            let parent = tcl_names::command::CommandAllocationSite {
                source: Arc::clone(bindings.source_origin().unwrap()),
                offset: 0,
            };
            let body = bindings
                .executed_script_at(&parent, 0)
                .expect("genuine original eval operand");
            assert!(matches!(
                body.mapping,
                tcl_names::origin::ExecutedScriptMapping::Contiguous { .. }
            ));
            let calls = bindings.math_invocations_for_script(registry.facts(), body);
            assert_eq!(
                calls.iter().any(|call| call.function == "abs"),
                expected,
                "{bom:?}: {source:?}"
            );
            assert_eq!(body.origin, parent.source);
            assert!(
                bindings.matches_original_source_image(
                    &tcl_lexer::SourceImage::document(source),
                    config
                )
            );
            assert!(
                tcl_names::origin::ExecutedScriptSource::contiguous(
                    Arc::clone(&body.origin),
                    "expr {abs(-4)}",
                    body.base()
                )
                .is_none()
            );
        }
    }
}
