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
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::ir::CommandTokens;
use tcl_compiler::registry_invocation::*;

#[test]
fn authored_declaration_coverage_keeps_completed_static_original_name() {
    crate::install_surfaces();
    for (source, expected) in [
        (r"proc p\uD800 {} {return VALUE}", true),
        ("proc helper {} {return VALUE}", true),
        ("proc $name {} {return VALUE}", false),
        ("proc [unknown] {} {return VALUE}", false),
        ("proc {*}$names {} {return VALUE}", false),
    ] {
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.4");
        let input = analysis.resolved_input.as_ref().unwrap();
        let registry = input.borrowed_context_registry().commands();
        let config = input.lexer_config();
        let context = InvocationMetadataContext::for_source_input(
            registry,
            input,
            config,
            Some(input.unit_profile()),
        )
        .unwrap();
        let command =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .remove(0);
        let mut tokens =
            CommandTokens::from_segmented(&tcl_lexer::SourceMap::new(source), config, &command);
        analysis
            .retained_command_realm()
            .unwrap()
            .stamp_original_tokens(&mut tokens);
        assert_eq!(
            original_authored_procedure_declaration_for_source_coverage(registry, context, &tokens)
                .is_some(),
            expected,
            "{source}"
        );
        if expected {
            let mut changed = tokens.clone();
            changed.argv_texts[1] = "other".to_owned();
            assert!(
                original_authored_procedure_declaration_for_source_coverage(
                    registry, context, &changed
                )
                .is_none()
            );
        }
    }
}
