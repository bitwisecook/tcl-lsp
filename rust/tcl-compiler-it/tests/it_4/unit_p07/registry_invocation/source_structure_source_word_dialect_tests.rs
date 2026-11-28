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
#[test]
fn original_package_source_point_keeps_whole_image_context_and_alias_grammar() {
    crate::install_surfaces();
    // naming.diagnostic.original-package-source-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-package-source-advice.md
    let source = "interp alias {} need {} package require -exact csv\nneed 1";
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("need 1").unwrap()).unwrap();
    let words = tcl_compiler::registry_invocation::source_structure::source_registry_words_at(
        source, &analysis, offset,
    )
    .unwrap();
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    let reference = words.package_reference(&context).unwrap();
    assert_eq!(
        reference.kind(),
        tcl_registry::source_navigation::SourcePackageReferenceKind::Require
    );
    assert!(reference.matches_ascii("csv"));
    assert!(!reference.matches_ascii("other"));
    assert!(
        tcl_compiler::registry_invocation::source_structure::source_registry_words_at(
            &source.replace("need 1", "need 2"),
            &analysis,
            offset
        )
        .is_none()
    );
    let foreign = tcl_registry::model::ingress::static_context_for("tcl8.5");
    assert!(words.package_reference(foreign).is_none());
    let mut stale = analysis.clone();
    let original = stale.resolved_input.as_ref().unwrap();
    let mut config = original.lexer_config();
    config.leading_bom = match config.leading_bom {
        tcl_lexer::LeadingBom::Skip => tcl_lexer::LeadingBom::Content,
        tcl_lexer::LeadingBom::Content => tcl_lexer::LeadingBom::Skip,
    };
    stale.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
        original.analyser_profile(),
        original.unit_profile(),
        original.context_registry(),
        config,
    ));
    assert!(
        tcl_compiler::registry_invocation::source_structure::source_registry_words_at(
            source, &stale, offset
        )
        .is_none()
    );
}
#[test]
fn original_package_insertion_uses_root_commands_split_lines_and_full_input() {
    crate::install_surfaces();
    // naming.core.original-package-source-action-context
    // docs/design/analysis/name-resolution-proofs/core-original-package-source-action-context.md
    let sources = [
        (
            r"#!/usr/bin/env tclsh
package \
 require \
 csv
set x 1
",
            0usize,
        ),
        ("proc later {} {\n package require csv\n}\n", 0usize),
        ("set text {package require csv}\n", 0usize),
        ("package provide csv\n", 0usize),
        ("package require csv", "package require csv".len()),
    ];
    for (index, (source, fallback)) in sources.into_iter().enumerate() {
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
        let expected = if index == 0 {
            source.find("set x").unwrap()
        } else {
            fallback
        };
        assert_eq!(
            tcl_compiler::registry_invocation::source_structure::original_package_require_insert_offset(source, &analysis),
            Some(u32::try_from(expected).unwrap()),
            "{source:?}"
        );
        assert!(
            tcl_compiler::registry_invocation::source_structure::original_package_require_insert_offset(
                &format!("# foreign\n{source}"),
                &analysis
            )
            .is_none()
        );
    }
}

#[test]
fn original_package_insertion_includes_actual_command_terminator() {
    crate::install_surfaces();
    let source = "package require bar; http::get /resource\n";
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let after_semicolon = source.find(';').unwrap() + 1;
    assert_eq!(
        tcl_compiler::registry_invocation::source_structure::original_package_require_insert_offset(
            source, &analysis
        ),
        Some(u32::try_from(after_semicolon).unwrap())
    );
}
