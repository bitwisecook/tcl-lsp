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
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::UnitBuildOptions;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::value_transfer::*;
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;

fn supplied(
    source: &str,
) -> (
    std::sync::Arc<tcl_registry::model::ContextRegistry>,
    CompilationUnit,
) {
    let (context, seed) = crate::unit_support::builders::logical_completion_unit("", "tcl9.1");
    let original = seed.ir_module.source_metadata_input.as_ref().unwrap();
    let config = LexerConfig {
        leading_bom: tcl_lexer::LeadingBom::Skip,
        braced_var: tcl_lexer::BracedVarStyle::FirstClose,
        strict_quoting: true,
        ..original.lexer_config()
    };
    let input = ResolvedAnalysisInput::new(
        original.analyser_profile(),
        original.unit_profile(),
        std::sync::Arc::clone(&context),
        config,
    );
    assert!(input.has_logical_source_name_context());
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    (context, unit)
}

#[test]
fn original_return_region_keeps_bom_alias_first_close_and_whole_word_config() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Actual reached CFG return source geometry; Native value/read/observer gates remain independent.
    // `${a{b}}` reads `a{b` under the first-close rule, so the formal binds it
    // and the return is reached: tclsh 8.4.20 to 8.6.18 print `7}` for
    // `proc p {a\{b} {return ${a{b}}}; p 7`.
    for argument in ["VALUE", "${a{b}}"] {
        let source = format!(
            "\u{feff}rename return {{\u{feff}back}}\nproc p {{a\\{{b}} {{\u{feff}back {argument}}}"
        );
        let (context, unit) = supplied(&source);
        let function = unit
            .procedures
            .get(&fixture_id(&unit.procedures, "::p"))
            .expect("authored fixture body");
        let config = function.source_lexer_config();
        let (&block, _) = function
            .cfg
            .blocks
            .iter()
            .find(|(_, block)| {
                matches!(
                    &block.terminator,
                    Some(tcl_compiler::command_binding::cfg::Terminator::Return {
                        span: Some(_),
                        ..
                    })
                )
            })
            .expect("original return terminator");
        let tokens = return_command_tokens(function, block, &source, config).unwrap();
        assert_eq!(tokens.argv_texts, ["\u{feff}back", argument]);
        assert_eq!(&source[tokens.argv[0].as_range()], "\u{feff}back");
        assert_eq!(
            &source[tokens.words()[1].source().span.as_range()],
            argument
        );
        assert_eq!(
            function.source_metadata_input().unwrap().lexer_config(),
            config
        );
        assert!(
            function
                .invocation_metadata_context_for_module(context.commands().facts(), &unit.ir_module)
                .is_some()
        );
        let mut unreached = function.clone();
        unreached.sccp.executable_blocks.remove(&block);
        assert!(return_command_tokens(&unreached, block, &source, config).is_none());
    }
}
