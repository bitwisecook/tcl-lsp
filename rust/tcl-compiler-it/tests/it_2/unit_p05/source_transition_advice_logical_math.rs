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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/logical_math.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::ByteNamespacePath;

use tcl_lexer::SourceImage;

use tcl_compiler::analyser::state::Analyser;

#[test]
fn logical_math_candidates_keep_original_tree_scope_and_distinct_headers() {
    crate::install_surfaces();
    let source = "namespace eval ::tcl::mathfunc {proc local {root} {return $root}}; namespace eval N {namespace eval tcl::mathfunc {proc local {first} {return $first}; proc local {second} {return $second}}; proc caller {x} {expr {local(local($x))}}}";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    let outer = u32::try_from(source.rfind("local(local").unwrap()).unwrap();
    let occurrence =
        tcl_compiler::command_binding::logical_math_function_at(&analysis, source, outer)
            .expect("actual original expression function");
    assert_eq!(occurrence.ordinal(), 0);
    assert_eq!(occurrence.argument_count(), 1);
    assert_eq!(occurrence.function(), "local");
    assert_eq!(
        occurrence.namespace(),
        &ByteNamespacePath::from_segments([b"N".as_slice()])
    );
    assert!(occurrence.has_opaque_or_substitution_operands());
    assert_ne!(occurrence.parent().obligations(), []);
    let declarations = occurrence
        .source_declarations(&analysis)
        .expect("genuine retained header catalogue");
    assert_eq!(
        declarations
            .iter()
            .map(|row| row.metadata().params[0].name.as_str())
            .collect::<Vec<_>>(),
        ["first", "second", "root"]
    );
    assert_ne!(
        declarations[0].metadata().name_span,
        declarations[1].metadata().name_span
    );
    let nested =
        tcl_compiler::command_binding::logical_math_function_at(&analysis, source, outer + 6)
            .unwrap();
    assert_eq!(nested.ordinal(), 1);
    assert_eq!(nested.function(), "local");
    assert_eq!(nested.span().start(), outer + 6);
    // Report strings/maps cannot select or replace an original allocation.
    analysis.all_procs.clear();
    assert_eq!(occurrence.source_declarations(&analysis).unwrap().len(), 3);
}

#[test]
fn logical_math_candidates_keep_alias_prefix_unknown_effects_and_currentness() {
    crate::install_surfaces();
    let source = "interp alias {} compute {} expr; unknown_prefix; compute {max(abs($x), 2)}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let offset = u32::try_from(source.find("max(").unwrap()).unwrap();
    let occurrence =
        tcl_compiler::command_binding::logical_math_function_at(&analysis, source, offset)
            .expect("selected original alias expression");
    assert_eq!(occurrence.parent().original_words().len(), 2);
    assert_ne!(occurrence.parent().lineage(), []);
    assert!(occurrence.has_earlier_unknown_mutations());
    assert!(occurrence.has_opaque_or_substitution_operands());
    assert!(occurrence.builtin_metadata(&analysis).is_some());
    assert!(
        tcl_compiler::command_binding::logical_math_function_at(
            &analysis,
            &format!("{source} "),
            offset
        )
        .is_none()
    );
    let input = analysis.resolved_input.as_ref().unwrap();
    let foreign = SourceImage::from_bytes(source.as_bytes(), tcl_lexer::SourceChannel::NativeValue);
    assert!(!occurrence.matches_source(&foreign, input));
    let mut changed = analysis.clone();
    let mut config = changed.body_lexer_config.unwrap();
    config.strict_quoting = !config.strict_quoting;
    changed.body_lexer_config = Some(config);
    assert!(
        tcl_compiler::command_binding::logical_math_function_at(&changed, source, offset).is_none()
    );
    assert!(occurrence.source_declarations(&changed).is_none());
}

#[test]
fn logical_math_candidates_keep_selected_namespace_path_order() {
    crate::install_surfaces();
    let source = "namespace eval B {namespace eval tcl::mathfunc {proc through_path {value} {return $value}}}; namespace eval A {namespace path ::B; proc caller {} {expr {through_path(1)}}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let offset = u32::try_from(source.rfind("through_path(").unwrap()).unwrap();
    let occurrence =
        tcl_compiler::command_binding::logical_math_function_at(&analysis, source, offset)
            .expect("original path-scoped expression");
    let coordinates = occurrence.coordinates().unwrap();
    assert_eq!(coordinates.len(), 3);
    assert_eq!(
        coordinates[0].namespace,
        ByteNamespacePath::from_segments([
            b"A".as_slice(),
            b"tcl".as_slice(),
            b"mathfunc".as_slice()
        ])
    );
    assert_eq!(
        coordinates[1].namespace,
        ByteNamespacePath::from_segments([
            b"B".as_slice(),
            b"tcl".as_slice(),
            b"mathfunc".as_slice()
        ])
    );
    let declarations = occurrence.source_declarations(&analysis).unwrap();
    assert_eq!(declarations.len(), 1);
    assert_eq!(declarations[0].metadata().params[0].name, "value");
}

#[test]
fn logical_math_candidates_refuse_unowned_cooked_and_native_expressions() {
    crate::install_surfaces();
    for source in [
        "expr $code",
        "expr {max(1,}",
        "set code {max(1,2)}; expr $code",
        "expr \"max(1,\\\n2)\"",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        for offset in 0..u32::try_from(source.len()).unwrap() {
            assert!(
                tcl_compiler::command_binding::logical_math_function_at(&analysis, source, offset)
                    .is_none(),
                "{source}"
            );
        }
    }
    let source = "expr {abs(1)}";
    for profile in ["tcl8.4", "tcl8.6", "jim"] {
        let analysis = Analyser::new().analyse(source, profile);
        assert!(
            tcl_compiler::command_binding::logical_math_function_at(&analysis, source, 6).is_none(),
            "{profile}"
        );
    }
}
