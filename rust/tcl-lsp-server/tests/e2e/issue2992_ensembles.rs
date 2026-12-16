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

//! Diagnostics for reconfigured ensemble dispatch (#2992).

use crate::common::{Lsp, unique_uri};

#[test]
fn dict_map_update_and_restore_c242() {
    let source = r"namespace eval ::probe {
    proc value {key} { return [list supplied $key] }
    namespace ensemble create -command ::probe::table -map {read ::probe::value}
}
namespace ensemble configure ::probe::table -map {renamed ::probe::value}
puts [list user [::probe::table renamed sample]]

puts [list builtin [namespace ensemble exists ::dict]]
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved audit_value ::probe::value]
puts [list added [dict audit_value sample] size [dict size {a 1}]]
namespace ensemble configure ::dict -map $saved
puts [list restored [catch {dict audit_value sample}]]
";
    let mut lsp = Lsp::tcl();
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, dialect);
        let unknown: Vec<_> = diag
            .iter()
            .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
            .map(|diagnostic| &diagnostic["range"]["start"])
            .collect();
        assert_eq!(
            unknown,
            [&serde_json::json!({"line": 12, "character": 33})],
            "{dialect}: the added subcommand must only warn after restoration"
        );
    }
}

#[test]
fn dict_map_query_keeps_installed_pairs_c242() {
    let source = r"proc ::value {tag key} { return [list $tag $key] }
set saved [namespace ensemble configure ::dict -map]
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::dict repla $saved alpha {::value A} beta {::value B}]
namespace ensemble configure ::dict -map
if {0} {namespace ensemble configure ::dict -map $saved}
puts [list [dict alpha sample] [dict beta sample]]
namespace ensemble configure ::dict -map $saved
puts [list [catch {dict alpha sample}] [catch {dict beta sample}]]
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [2, 8, 8], "{diag:?}");
}
