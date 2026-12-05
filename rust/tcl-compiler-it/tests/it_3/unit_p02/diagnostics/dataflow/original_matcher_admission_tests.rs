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

//! Moved from `tcl-compiler/src/analyser/diagnostics/dataflow/original_matcher_admission_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
/// Whether `name` is an output the last command of `source` leaves unset on
/// its no-match branch: a read of it there is reported as read-before-set.
fn unset_on_no_match(source: &str, dialect: &str, name: &str) -> bool {
    let (prefix, call) = source
        .rsplit_once("; ")
        .map_or((String::new(), source), |(prefix, call)| {
            (format!("{prefix}; "), call)
        });
    let read = if name.contains('$') {
        format!("${{{name}}}")
    } else {
        format!("${name}")
    };
    let source = format!("{prefix}proc f {{}} {{if {{![{call}]}} {{puts {read}}}}}");
    crate::unit_support::builders::analyse(&source, dialect)
        .diagnostics
        .iter()
        .any(|diagnostic| {
            diagnostic.code == DiagCode::W210
                && read.starts_with(&source[diagnostic.span.as_range()])
        })
}

#[test]
fn selected_original_matcher_advice_keeps_alias_arguments_and_known_provider_barriers() {
    crate::install_surfaces();
    // naming.diagnostics.original-matcher-output-retention
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-matcher-output-retention.md
    // Selected conditional source protocol and decoded original argv only;
    // none of these Native analyses grants current output cells or reads.
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        for source in [
            "regexp x y v",
            "regexp x y {$v}",
            "interp alias {} matcher {} regexp x y; matcher v",
            "interp alias {} matcher {} regexp -nocase x; matcher Y v",
            "rename regexp matcher; matcher x y v",
            "interp alias {} matcher {} regexp x y; rename matcher moved; moved v",
        ] {
            let name = if source.contains("{$v}") { "$v" } else { "v" };
            // Jim has no `interp alias` (jimsh 0.84: wrong # args: should be
            // "interp"), so no alias is made and nothing is written.
            let unset = !(dialect == "jim" && source.starts_with("interp alias"));
            assert_eq!(
                unset_on_no_match(source, dialect, name),
                unset,
                "{dialect}: {source}"
            );
        }
        // These calls cannot fail to match (or are not admitted selections),
        // so no output is left unset by a no-match. (Jim reports its `scan`
        // and `regexp` forms through its own surface, so only the Tcl
        // dialects are observed here.)
        for source in [
            "regexp -nocase x X v",
            "regexp -expanded {a b} ab v",
            "regexp -start end x y v",
            "regexp {$p} y v",
            "scan abc {%d %d} v",
            "scan abc %2d v",
            "scan abc %n v",
            "regexp é y v",
        ] {
            if dialect == "jim" {
                continue;
            }
            assert!(
                !unset_on_no_match(source, dialect, "v"),
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn logical_no_match_diagnostics_keep_prior_and_intervening_values_and_literal_names() {
    crate::install_surfaces();
    // naming.diagnostics.original-matcher-output-retention
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-matcher-output-retention.md
    // Emitted conditional Logical diagnostics, not Native current contents.
    for (source, expected) in [
        ("proc f {} {regexp x y v; puts $v}", Some("$v")),
        ("proc f {} {scan abc %d v; puts $v}", Some("$v")),
        ("proc f {} {if {![regexp x y v]} {puts $v}}", Some("$v")),
        ("proc f {} {regexp x y {$v}; puts ${$v}}", Some("${$v}")),
        ("proc f {} {set v OLD; regexp x y v; puts $v}", None),
        ("proc f {v} {regexp x y v; puts $v}", None),
        ("proc f {} {regexp x y v; set v NEW; puts $v}", None),
        (
            "proc f {} {if {![regexp x y v]} {set v NEW; puts $v}}",
            None,
        ),
        (
            "namespace eval app {proc regexp {pattern input name} {upvar 1 $name output; set output CUSTOM; return 0}}; proc f {} {if {![::app::regexp x y v]} {puts $v}}",
            None,
        ),
        (
            "set marker PRELUDE\nproc f {} {if {![regexp x y v]} {puts $v}}",
            Some("$v"),
        ),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        assert!(analysis.allows_retained_logical_declaration_advice());
        let spans = analysis
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == DiagCode::W210)
            .map(|diagnostic| &source[diagnostic.span.as_range()])
            .collect::<Vec<_>>();
        assert_eq!(spans, expected.into_iter().collect::<Vec<_>>(), "{source}");
    }
}
