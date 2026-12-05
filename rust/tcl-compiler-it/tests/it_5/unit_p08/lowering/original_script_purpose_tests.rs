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

//! Moved from `rust/tcl-compiler/src/lowering/original_script_purpose_tests.rs` (item 264a, package P08).

use super::*;

fn first_invocation(script: &Script) -> &CommandTokens {
    script
        .statements
        .iter()
        .find_map(Statement::tokens)
        .expect("retained original invocation")
}

#[test]
fn original_whole_and_zero_base_body_parsers_keep_distinct_bom_purposes() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Parser purpose and retained source ancestry; no Native entry or Normal store.
    let mut prepared = tcl_diagnostics::analyser::Analyser::new();
    let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
    let context = input.context_registry();
    let registry = context.commands();
    let source = "\u{feff}unknown argument";
    for bom in [tcl_lexer::LeadingBom::Skip, tcl_lexer::LeadingBom::Content] {
        let mut config = input.lexer_config();
        config.leading_bom = bom;
        config.braced_var = tcl_lexer::BracedVarStyle::FirstClose;
        let supplied = tcl_model::input::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            input.context_registry(),
            config,
        );
        let config = supplied.lexer_config();
        let mut whole = Lowerer::with_config(registry.facts(), config)
            .with_resolved_analysis_input(supplied.clone());
        let module = whole.lower(source);
        let command = first_invocation(&module.top_level);
        assert_eq!(
            command.argv_texts[0],
            if bom == tcl_lexer::LeadingBom::Skip {
                "unknown"
            } else {
                "\u{feff}unknown"
            }
        );
        assert_eq!(
            command.argv[0].start(),
            if bom == tcl_lexer::LeadingBom::Skip {
                3
            } else {
                0
            }
        );
        assert_eq!(module.lexer_config, config);
        assert_eq!(module.source_metadata_input.as_ref(), Some(&supplied));

        let mut body = Lowerer::with_config(registry.facts(), config)
            .with_resolved_analysis_input(supplied.clone());
        let script = body.lower_into_script(source, "::");
        let command = first_invocation(&script);
        assert_eq!(command.argv_texts[0], "\u{feff}unknown");
        assert_eq!(command.argv[0].start(), 0);
        assert!(
            tcl_binding::registry_invocation::proved_native_inline_operation(command).is_none()
        );

        // An explicit non-BOM grammar override is retained for body parsing.
        let script = body.lower_into_script("puts \"${a{}\"", "::");
        let command = first_invocation(&script);
        assert_eq!(command.argv_texts, ["puts", "${a{}"]);
    }
}
#[test]
fn original_definer_targets_keep_literal_data_distinct_from_scalar_references() {
    crate::install_surfaces();
    for (target, expected) in [
        ("{$obj}", "::@objdefine@::$obj"),
        ("$obj", "::@objdefine@::obj"),
        ("${two words}", "::@objdefine@::two words"),
        ("{two words}", "::@objdefine@::two words"),
        ("{}", "::@objdefine@::"),
        ("{[obj]}", "::@objdefine@::[obj]"),
    ] {
        let source = format!("oo::objdefine {target} {{method m {{}} {{return VALUE}}}}");
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(&source, "tcl");
        let input = analysis.resolved_input.as_ref().unwrap();
        let module = lower_to_ir_with(
            Lowerer::with_config(
                input.borrowed_context_registry().commands().facts(),
                input.lexer_config(),
            )
            .with_resolved_analysis_input(input.clone()),
            &source,
        );
        let method = module
            .methods
            .values()
            .find(|method| method.method_name == "m")
            .expect("actual conditional original definition body");
        assert_eq!(method.class_name, expected);
        assert!(method.definition_scope.is_some());
    }
    for target in [
        "$obj(key)",
        "${obj(key)}",
        "[pick]",
        "x$obj",
        "{nul\0receiver}",
    ] {
        let source = format!("oo::objdefine {target} {{method m {{}} {{return VALUE}}}}");
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(&source, "tcl");
        let input = analysis.resolved_input.as_ref().unwrap();
        let module = lower_to_ir_with(
            Lowerer::with_config(
                input.borrowed_context_registry().commands().facts(),
                input.lexer_config(),
            )
            .with_resolved_analysis_input(input.clone()),
            &source,
        );
        assert!(module.methods.is_empty());
        assert!(module.oo_evidence.unretained_executable_roots);
    }
}
