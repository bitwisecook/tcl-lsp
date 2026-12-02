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
use tcl_registry::CommandRegistry;

/// Whether `proc`'s return value carries the taint of its tainted
/// argument to an `eval` sink, through the interprocedural summary.
fn returns_taint(proc: &str) -> bool {
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let source = format!("{proc}\nset x [p [gets stdin]]\neval $x");
    let unit = CompilationUnit::build_for(&source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    tcl_compiler::taint::find_taint_warnings_for_cu(&unit, registry.facts(), None)
        .iter()
        .any(|warning| warning.sink_command == "eval")
}

#[test]
fn return_dependencies_keep_original_template_reads_and_inert_text() {
    crate::install_surfaces();
    assert!(returns_taint(
        "proc p {value} {return \"#prefix:\\$inert/$value\"}"
    ));
    assert!(!returns_taint(
        "proc p {value} {return \"#prefix:\\$value\"}"
    ));
}

#[test]
fn return_dependencies_keep_literal_names_index_children_and_unknown_versions() {
    crate::install_surfaces();
    assert!(
        returns_taint("proc p {index} {set array(key) VALUE; return $array($index)}"),
        "the substituted index is a dependency of the element read"
    );
    assert!(
        returns_taint("proc p {value} {set {$literal} $value; return ${$literal}}"),
        "a literal-sigil name is its own cell"
    );
    assert!(
        !returns_taint("proc p {index} {set array(key) VALUE; return {$array($index)}}"),
        "a braced return word is inert text"
    );
}
