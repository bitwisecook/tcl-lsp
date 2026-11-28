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

//! Moved from `tcl-compiler/src/analyser/logical_variable_alpha.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::analyser::logical_variable_alpha::*;
use tcl_compiler::registry_invocation::source_structure::OriginalRegistrySource;
use tcl_compiler::registry_invocation::source_structure::source_registry_words;
use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
use tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSlot;
use tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSymbol;
use tcl_lexer::ExecutablePart;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;
use tcl_registry::resolved_invocation::SourceCallbackRetention;
use tcl_registry::resolved_invocation::SourceExecutableValueCapability;

use tcl_compiler::analyser::{Analyser, ResolvedAnalysisInput};

fn analyse(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let input = ResolvedAnalysisInput::new(profile, profile, context, config);
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn conditional_alpha_maps_exact_written_occurrences_and_uncertainty() {
    crate::install_surfaces();
    for name in ["x", "scalar(open", "café🙂"] {
        let before = format!("set {{{name}}} 1\nputs ${{{name}}}\n");
        let after = "set {new} 1\nputs ${new}\n";
        let old = analyse(&before);
        let new = analyse(after);
        let old_symbol = old
            .original_variable_symbols
            .iter()
            .find(|row| row.is_declaration())
            .unwrap()
            .symbol();
        let new_symbol = new
            .original_variable_symbols
            .iter()
            .find(|row| row.is_declaration())
            .unwrap()
            .symbol();
        let length = u32::try_from(name.len()).unwrap();
        let edits = [
            ConditionalNameEdit {
                span: Span::new(5, 5 + length),
                replacement: b"new",
            },
            ConditionalNameEdit {
                span: Span::new(16 + length, 16 + 2 * length),
                replacement: b"new",
            },
        ];
        let certificate = conditional_source_plan_correspondence(ConditionalSourcePlanRequest {
            before_source: &before,
            before_analysis: &old,
            before_symbol: old_symbol,
            after_source: after,
            after_analysis: &new,
            after_symbol: new_symbol,
            edits: &edits,
        })
        .expect("conditional source alpha");
        assert!(certificate.matches(
            &before,
            after,
            old.resolved_input.as_ref().unwrap(),
            old_symbol,
            new_symbol,
            &edits
        ));
        assert!(!certificate.matches(
            &(before.clone() + " "),
            after,
            old.resolved_input.as_ref().unwrap(),
            old_symbol,
            new_symbol,
            &edits
        ));
        assert!(!old.original_variable_rename_is_complete(old_symbol));
    }
}

#[cfg(any())] // P04-TODO
#[test]
fn logical_c91_unicode_literal_barrier_uses_unicode_projection() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let source = "set {café🙂} 1; puts ${café🙂}; list {café🙂}";
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    let symbol = analysis
        .original_variable_symbols
        .iter()
        .find(|row| row.is_declaration())
        .expect("actual selected variable")
        .symbol();
    assert!(inspect_conditional_variable_source(source, &analysis, symbol, b"new").is_none());
}

#[cfg(any())] // P04-TODO
#[test]
fn conditional_alpha_declines_unaccounted_source_and_prior_operations() {
    crate::install_surfaces();
    for source in [
        "$cmd x\nset x 1\nputs $x\n",
        "mystery\nset x 1\nputs $x\n",
        "puts hello\nset x 1\nputs $x\n",
        "namespace eval N {set x 1}\nset x 1\nputs $x\n",
        "proc p {} {set x 2}\nset x 1\nputs $x\n",
        "trace add variable x write callback\nset x 1\nputs $x\n",
        "set x 1\nputs $x\neval {set x 2}\n",
        "set x 1\nputs $x\nexpr {$x + 1}\n",
        "set x 1\nputs $x\nlist x\n",
        "set x 1\nputs $x\nlist {extra x}\n",
        r"set x 1; puts $x; list {\x78}",
        "set x 1\nputs $x\nputs [command]\n",
    ] {
        let analysis = analyse(source);
        let allowed = analysis
            .original_variable_symbols
            .iter()
            .find(|row| row.original_name_input().bytes() == b"x" && row.is_declaration())
            .and_then(|row| {
                inspect_conditional_variable_source(source, &analysis, row.symbol(), b"new")
            });
        assert!(allowed.is_none(), "{source}");
    }
}
