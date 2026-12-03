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

//! Moved from `tcl-compiler/src/value_provenance.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::value_provenance::*;
use tcl_lexer::Span;

#[test]
fn first_substitution_head_uses_pre_invocation_value_only() {
    crate::install_surfaces();
    for (middle, expected) in [
        ("set obj [$class new]", Some("Dog")),
        ("set obj [missing_command][$class new]", None),
    ] {
        let source = format!("oo::class create Dog {{}}\nset class Dog\n{middle}\nputs $class\n");
        let registry = tcl_registry::default_registry();
        let cu = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            &source,
            registry.facts(),
            false,
        );
        let fu = &cu.top_level;
        let offset = u32::try_from(source.find("$class new").unwrap()).unwrap();
        let got = const_contributors(fu, offset, "class", tcl_lexer::LexerConfig::default());
        assert_eq!(
            got.as_ref().map(|values| values[0].value.as_str()),
            expected,
            "{middle}"
        );
        let later = u32::try_from(source.rfind("$class").unwrap()).unwrap();
        assert!(
            const_contributors(fu, later, "class", tcl_lexer::LexerConfig::default()).is_none()
        );
    }
}

/// The list-construction result `cmd` holds when `$cmd` is read after
/// `source`, observed through the public `const_contributors`: the folded
/// value and the written span of its first element, or `None` when the
/// value is not proven from a written native list construction.
fn list_result(source: &str) -> Option<(String, Span)> {
    let registry = tcl_registry::CommandRegistry::build_default();
    let source = format!("{source}; puts $cmd");
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        &source,
        registry.facts(),
        false,
    );
    let offset = u32::try_from(source.rfind("$cmd").unwrap()).unwrap();
    let contributors = const_contributors(
        &unit.top_level,
        offset,
        "cmd",
        tcl_lexer::LexerConfig::default(),
    )?;
    let [contributor] = contributors.as_slice() else {
        return None;
    };
    Some((contributor.value.clone(), contributor.literal_span?))
}

#[test]
fn list_provenance_requires_the_actual_construction_handler() {
    crate::install_surfaces();
    let source = "set cmd [list helper baked]";
    let (value, span) = list_result(source).expect("native list result receipt");
    assert_eq!(value, "helper baked");
    assert_eq!(
        &source[span.start() as usize..span.end() as usize],
        "helper"
    );
    assert!(
        list_result("proc list {args} {return {helper baked}}; set cmd [list helper baked]")
            .is_none()
    );
    assert!(list_result("proc other {args} {return {helper baked}}; interp alias {} list {} other; set cmd [list helper baked]").is_none());
}

#[test]
fn list_provenance_retains_a_renamed_native_handler() {
    crate::install_surfaces();
    let source = "rename list nativeList; set cmd [nativeList helper baked]";
    let (value, span) = list_result(source).expect("retained native construction identity");
    assert_eq!(value, "helper baked");
    assert_eq!(
        &source[span.start() as usize..span.end() as usize],
        "helper"
    );
}

#[test]
fn materialised_list_results_do_not_supply_authored_edit_spans() {
    crate::install_surfaces();
    assert!(list_result("eval \"set cmd \\[list helper baked\\]\"").is_none());
}
