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

use super::*;

// Source test: rename::tests::original_prepare_variable_rename_selects_the_tail_and_preserves_index_geometry
#[test]
fn rename_085_original_prepare_variable_rename_selects_the_tail_and_preserves_index_geometry() {
    crate::install_surfaces();
    let source = "namespace eval N {}\nset ::N::a(k) 1\nlist $::N::a(k) ${::N::a(k)}\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let analysis = Analyser::new().analyse(source, dialect);
        for prefix in ["set ::N::", "list $::N::", "${::N::"] {
            let offset = source.find(prefix).unwrap() + prefix.len();
            let position =
                LineIndex::new(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
            let prepared =
                prepare_rename(source, position.line, position.character.get(), &analysis)
                    .unwrap_or_else(|| panic!("{dialect}: {prefix}"));
            assert_eq!(prepared.placeholder, "a");
            assert_eq!(prepared.range.start_line, prepared.range.end_line);
            assert_eq!(
                prepared.range.end_character - prepared.range.start_character,
                1
            );
        }
        assert!(prepare_rename("# changed\n", 0, 2, &analysis).is_none());
    }
}

// Source test: rename::tests::prepare_rename_returns_none_for_unknown_word
#[test]
fn rename_086_prepare_rename_returns_none_for_unknown_word() {
    crate::install_surfaces();
    let src = "puts hello\n";
    let analysis = analyse(src);
    // `hello` isn't a proc or var declaration.
    assert!(prepare_rename(src, 0, 6, &analysis).is_none());
}

// Source test: rename::tests::prepare_rename_returns_range_for_proc
#[test]
fn rename_087_prepare_rename_returns_range_for_proc() {
    crate::install_surfaces();
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    let p = prepare_rename(src, 0, 6, &analysis).expect("expected prepare_rename on proc name");
    assert_eq!(p.placeholder, "greet");
    // Anchored at the proc name span.
    assert_eq!(p.range.start_line, 0);
    assert_eq!(p.range.start_character, 5);
}

// Source test: rename::tests::prepare_rename_returns_range_for_var
#[test]
fn rename_088_prepare_rename_returns_range_for_var() {
    crate::install_surfaces();
    let src = "set x 1\nputs $x\n";
    let analysis = analyse(src);
    let p = prepare_rename(src, 1, 7, &analysis).expect("expected prepare_rename on var");
    assert_eq!(p.placeholder, "x");
}

// Source test: rename::tests::rename_proc_to_builtin_command_name_blocked
#[test]
fn rename_089_rename_proc_to_builtin_command_name_blocked() {
    crate::install_surfaces();
    // Renaming `greet` to `puts` would shadow the built-in
    // `puts` command — the safety gate must reject the
    // rename when a registry is provided.
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    let registry = CommandRegistry::build_default();
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        "puts",
        crate::rename_host::rename_analysis(&analysis),
        Some(registry.facts()),
    );
    assert!(
        edits.is_empty(),
        "rename to built-in `puts` must produce no edits, got {edits:?}",
    );
}

// Source test: rename::tests::rename_proc_to_non_builtin_succeeds_with_registry
#[test]
fn rename_090_rename_proc_to_non_builtin_succeeds_with_registry() {
    crate::install_surfaces();
    // Renaming `greet` to a non-built-in name should still
    // succeed when the registry is provided.
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    let registry = CommandRegistry::build_default();
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        "salut",
        crate::rename_host::rename_analysis(&analysis),
        Some(registry.facts()),
    );
    assert!(
        !edits.is_empty(),
        "rename to non-built-in `salut` should produce edits",
    );
    assert!(edits.iter().all(|e| e.new_text == "salut"));
}

// Source test: rename::tests::rename_returns_empty_for_unsafe_new_name
#[test]
fn rename_091_rename_returns_empty_for_unsafe_new_name() {
    crate::install_surfaces();
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    // Whitespace in the new name fails the shape gate.
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            "bad name",
            crate::rename_host::rename_analysis(&analysis),
            None
        ),
        [] as [tcl_ide_edit::rename::TextEdit; 0]
    );
    // Leading digit fails.
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            "1lead",
            crate::rename_host::rename_analysis(&analysis),
            None
        ),
        [] as [tcl_ide_edit::rename::TextEdit; 0]
    );
    // Dash fails.
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            "with-dash",
            crate::rename_host::rename_analysis(&analysis),
            None
        ),
        [] as [tcl_ide_edit::rename::TextEdit; 0]
    );
}

// Source test: rename::tests::rename_var_also_rejects_unsafe_new_name
#[test]
fn rename_092_rename_var_also_rejects_unsafe_new_name() {
    crate::install_surfaces();
    // The shape gate applies to variable renames too.
    let src = "set x 1\nputs $x\n";
    let analysis = analyse(src);
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            7,
            "bad name",
            crate::rename_host::rename_analysis(&analysis),
            None
        ),
        [] as [tcl_ide_edit::rename::TextEdit; 0]
    );
}

// Source test: rename::tests::rename_var_to_builtin_name_allowed
#[test]
fn rename_093_rename_var_to_builtin_name_allowed() {
    crate::install_surfaces();
    // The built-in-shadow gate is proc-only.  Variable
    // names live in a separate namespace and can use any
    // shape-valid identifier — including `puts`.
    let src = "set x 1\nputs $x\n";
    let analysis = analyse(src);
    let registry = CommandRegistry::build_default();
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        "puts",
        crate::rename_host::rename_analysis(&analysis),
        Some(registry.facts()),
    );
    assert!(
        !edits.is_empty(),
        "variable rename to `puts` should succeed (different namespace)",
    );
}
