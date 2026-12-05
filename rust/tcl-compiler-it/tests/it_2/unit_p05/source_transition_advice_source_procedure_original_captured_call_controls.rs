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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_procedure.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::registry_invocation::source_structure::source_original_procedure_call_at;
use tcl_diagnostics::analyser::state::Analyser;

#[test]
fn same_original_native_source_call_retains_actual_alias_prefix_count() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0", "jimtcl"] {
        let source = "proc target {a b c} {}; interp alias {} one {} target X; interp alias {} two {} one Y; two Z";
        let analysis = Analyser::new().analyse(source, dialect);
        let offset = u32::try_from(source.rfind("two Z").unwrap()).unwrap();
        let call = source_original_procedure_call_at(source, &analysis, offset).unwrap();
        assert_eq!(call.captured_argument_count(), 2);
        assert_eq!(call.original_words().len(), 2);
        assert_eq!(call.original_words()[0].span().start(), offset);
        assert_eq!(
            call.declaration(&analysis).unwrap().name_input().bytes(),
            b"target"
        );
        assert_ne!(call.lineage(), []);
    }
    let source = "proc target {a b} {}; interp alias {} one {} target X; interp alias {} two {} one; rename one {}; two Z";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.rfind("two Z").unwrap()).unwrap();
    assert!(source_original_procedure_call_at(source, &analysis, offset).is_none());
}
