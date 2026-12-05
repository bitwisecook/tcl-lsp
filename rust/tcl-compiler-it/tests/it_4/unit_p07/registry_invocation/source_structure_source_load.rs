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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/source_load.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::*;
use tcl_diagnostics::analyser::state::Analyser;

#[test]
fn project_source_paths_keep_original_grammar_and_decline_reporting_values() {
    crate::install_surfaces();
    for (source, dialect, literal) in [
        ("source {a $b [c].tcl}", "tcl8.6", Some("a $b [c].tcl")),
        ("source {lib dir/a.tcl}", "tcl8.6", Some("lib dir/a.tcl")),
        ("source \"lib.tcl\"", "tcl8.6", Some("lib.tcl")),
        ("source -encoding utf-8 lib.tcl", "tcl8.6", Some("lib.tcl")),
        ("source -nopkg lib.tcl", "tcl9.0", Some("lib.tcl")),
        ("source $path", "tcl8.6", None),
    ] {
        let mut analysis = Analyser::new().analyse(source, dialect);
        let load = original_project_source_load_at(source, &analysis, 0).expect(source);
        assert_eq!(load.literal_path().as_deref(), literal, "{source}");
        let input = analysis.resolved_input.as_ref().unwrap();
        assert!(load.matches_source(&tcl_lexer::SourceImage::document(source), input));
        assert!(!load.matches_source(
            &tcl_lexer::SourceImage::document(&format!("{source} ")),
            input
        ));
        for target in &mut analysis.source_targets {
            target.raw_path = "forged.tcl".to_owned();
            target.is_literal = true;
        }
        assert_eq!(
            original_project_source_load_at(source, &analysis, 0)
                .unwrap()
                .literal_path()
                .as_deref(),
            literal
        );
        analysis.resolved_input = None;
        assert!(original_project_source_load_at(source, &analysis, 0).is_none());
    }
    let child_source = "interp create child; child eval {source library.tcl}";
    let child = Analyser::new().analyse(child_source, "tcl8.6");
    assert!(
        original_project_source_load_at(
            child_source,
            &child,
            u32::try_from(child_source.find("source").unwrap()).unwrap()
        )
        .is_none()
    );
    for source in ["source {*}$args", "proc source {x} {}; source lib.tcl"] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.rfind("source").unwrap()).unwrap();
        assert!(
            original_project_source_load_at(source, &analysis, offset).is_none(),
            "{source}"
        );
    }
}
