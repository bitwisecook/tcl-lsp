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

//! Moved from `tcl-compiler/src/signature_scan/factory.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn selected_source_factory_uses_registry_definer_and_inner_procedure_layouts() {
    crate::install_surfaces();
    // Source-only selected form and body geometry; no procedure execution.
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let registry = input.borrowed_context_registry().commands();
    let config = input.lexer_config();
    let source =
        "# λ\nproc factory {name args body} {proc $name $args $body}\nfactory generated {} {}";
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions::for_logical_source(&input).unwrap(),
    );
    let scan = tcl_compiler::signature_scan::extract_signatures_with_original_bindings(
        source,
        config,
        registry.facts(),
        &bindings,
    );
    assert!(scan.procs.contains_key("::generated"));
}

#[test]
fn selected_factory_requires_exact_scalar_formal_roots() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let registry = context.commands();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let analyse = |source: &str| {
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            context.clone(),
            config,
        );
        let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
            source,
            config,
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions::for_logical_source(&input)
                .unwrap(),
        );
        tcl_compiler::signature_scan::extract_signatures_with_original_bindings(
            source,
            config,
            registry.facts(),
            &bindings,
        )
    };
    let positive =
        analyse("proc factory {name args body} {proc $name $args $body}\nfactory generated {} {}");
    assert!(positive.procs.contains_key("::generated"));
    let punctuation = analyse(
        "proc factory {name-tail args body} {proc $name-tail $args $body}\nfactory generated {} {}",
    );
    assert!(!punctuation.procs.contains_key("::generated"));
}

#[test]
fn original_factory_scans_keep_body_bom_distinct_from_definer_and_call_heads() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Conditional wrapper/header shape only; no entered procedure or manufactured command.
    let mut prepared = tcl_compiler::analyser::Analyser::new();
    let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
    let context = input.context_registry();
    let registry = context.commands();
    let source = "proc factory {name args body} {proc $name $args $body}\nproc badFactory {name args body} {\u{feff}proc $name $args $body}\nproc init {} {\u{feff}factory hidden {} {}; factory shown {} {}; badFactory falseHit {} {}}";
    for bom in [tcl_lexer::LeadingBom::Skip, tcl_lexer::LeadingBom::Content] {
        let mut config = input.lexer_config();
        config.leading_bom = bom;
        config.braced_var = tcl_lexer::BracedVarStyle::FirstClose;
        let result = tcl_compiler::signature_scan::extract_signatures_with_config(
            source,
            config,
            registry.facts(),
        );
        assert!(result.procs.contains_key("::factory"));
        let shown = result.procs.get("::shown").unwrap();
        assert_eq!(source.get(shown.name_range.as_range()), Some("shown"));
        assert!(!result.procs.contains_key("::hidden"));
        assert!(!result.procs.contains_key("::falseHit"));
    }
}
