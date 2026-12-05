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

//! Moved from `tcl-compiler/src/registry_invocation/declaration_assistance.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
#[test]
fn original_alias_source_schema_keeps_counted_controls_and_written_operands() {
    crate::install_surfaces();
    // naming.compiler.original-variable-alias-source-schema
    // docs/design/analysis/name-resolution-proofs/original-variable-alias-source-schema.md
    let source =
        "set shared 1\nproc first {argument} {global shared; upvar #0 shared link; puts $link}\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let image = tcl_lexer::SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let advice = analysis
        .original_variable_alias_advice_in_source(&image, config)
        .unwrap();
    let aliases = advice
        .iter()
        .map(|alias| alias.local_name().as_bytes())
        .collect::<Vec<_>>();
    assert!(aliases.contains(&b"shared".as_slice()), "{aliases:?}");
    assert!(aliases.contains(&b"link".as_slice()), "{aliases:?}");
    assert!(analysis.original_variable_symbols.iter().any(|occurrence| {
        occurrence
            .original_local_alias()
            .is_some_and(|(_, name)| name.as_bytes() == b"link")
    }));
    assert!(
        analysis
            .original_variable_alias_advice_in_source(
                &tcl_lexer::SourceImage::document(&format!("{source} ")),
                config
            )
            .is_none()
    );
    for source in [
        "proc global args {}; proc first {} {global shared}",
        "proc upvar args {}; proc first {} {upvar #0 shared link}",
        "proc first {level} {upvar $level shared link}",
        "proc first {names} {global {*}$names}",
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        assert!(
            analysis
                .original_variable_alias_advice_in_source(
                    &tcl_lexer::SourceImage::document(source),
                    analysis.body_lexer_config.unwrap()
                )
                .unwrap()
                .is_empty(),
            "{source}"
        );
    }
}
