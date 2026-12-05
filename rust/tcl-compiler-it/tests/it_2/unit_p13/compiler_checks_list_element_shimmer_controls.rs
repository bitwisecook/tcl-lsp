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

//! Moved from `tcl-compiler/src/compiler_checks.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_core_types::DiagCode;
use tcl_diagnostics::compiler_checks::run_all_checks;
use tcl_registry::CommandRegistry;

fn shimmer_variables(src: &str, function: &str) -> Vec<(DiagCode, String)> {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry: &CommandRegistry = context.commands();
    let cu = CompilationUnit::build_for_profile(src, registry.facts(), false, profile);
    assert!(cu.function(function).is_some(), "function unit {function}");
    // The shimmer family as `tcl diag` reports it; each source holds one proc.
    run_all_checks(&cu, registry.facts(), Some(profile))
        .into_iter()
        .filter(|d| d.code.as_str().starts_with('S'))
        .filter_map(|d| {
            let start = usize::try_from(d.span.start()).ok()?;
            let end = usize::try_from(d.span.end()).ok()?;
            Some((d.code, src.get(start..end)?.to_owned()))
        })
        .collect()
}

#[test]
fn list_elements_and_infinite_literals_are_not_shimmers_2498_2500_2504() {
    crate::install_surfaces();
    let positive = shimmer_variables(
        "proc f {} {\n set s hello\n return [expr {$s + 1}]\n}",
        "::f",
    );
    assert!(
        positive.iter().any(|(_, text)| text == "$s"),
        "control: {positive:?}"
    );
    for (src, function) in [
        (
            "proc f {} {\n set steps {0.001 0.5 1 2 86400}\n set hi [lindex $steps end]\n \
             set pow [expr {pow(10, floor(log10(5)))}]\n return [expr {2 * $pow * $hi}]\n}",
            "::f",
        ),
        (
            "proc rgbToLab {{r 255} {g 255} {b 255}} {\n foreach c [list $r $g $b] {\n \
             set cs [expr {$c / 255.0}]\n }\n}",
            "::rgbToLab",
        ),
        (
            "proc f {} {\n set x0 Inf\n set x1 -Inf\n foreach child {1 2 3 4} {\n \
             lassign {10 20 30 40} x y w h\n set x0 [expr {min($x0, $x)}]\n \
             set x1 [expr {max($x1, $x + $w)}]\n }\n return [list $x0 $x1]\n}",
            "::f",
        ),
    ] {
        let found = shimmer_variables(src, function);
        assert!(found.is_empty(), "{src}: {found:?}");
    }
}
