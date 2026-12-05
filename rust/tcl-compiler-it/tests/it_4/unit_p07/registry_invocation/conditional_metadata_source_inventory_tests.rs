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

//! Moved from `tcl-compiler/src/registry_invocation/conditional_metadata.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_lexer::SourceImage; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_registry::ArgRole; // p07-parent-use
// p07-parent-use
// p07-parent-use

#[test]
fn original_conditional_source_inventory_preserves_roles_and_current_owners() {
    crate::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    let source = "set first 1\nset second 2\n";
    let mut analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    analysis.command_invocations.clear();
    analysis.global_scope.variables.clear();
    let offset = u32::try_from(source.find("set second").unwrap()).unwrap();
    let metadata =
        tcl_binding::registry_invocation::original_conditional_registry_metadata_in_source(
            &analysis, &image, config, offset,
        )
        .unwrap();
    assert_eq!(metadata.original_words().len(), 3);
    assert!(metadata.roles_complete());
    assert!(metadata.roles().contains(&(0, ArgRole::VarWrite)));
    assert_eq!(metadata.original_words()[1].span().start(), offset + 4);
    let stale = SourceImage::document(&source.replace("second", "absent"));
    assert!(
        tcl_binding::registry_invocation::original_conditional_registry_metadata_in_source(
            &analysis, &stale, config, offset
        )
        .is_none()
    );
    assert!(
        tcl_binding::registry_invocation::original_conditional_registry_metadata_in_source(
            &analysis,
            &image,
            tcl_lexer::LexerConfig {
                expand_syntax: !config.expand_syntax,
                ..config
            },
            offset,
        )
        .is_none()
    );

    for source in [
        "proc set {args} {}\nset second 2\n",
        "rename set {}\nset second 2\n",
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.rfind("set second").unwrap()).unwrap();
        assert!(
            tcl_binding::registry_invocation::original_conditional_registry_metadata_in_source(
                &analysis,
                &SourceImage::document(source),
                analysis.body_lexer_config.unwrap(),
                offset,
            )
            .is_none()
        );
    }
}
