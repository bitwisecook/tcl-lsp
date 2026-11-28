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

//! Procedure and class renames: ensemble map targets, imports, namespace prefixes, cross-document edits and collisions.

use super::*;

/// The `-map` half. Renaming the target must rewrite the
/// declaration and the `-map` *value* and leave the subcommand word
/// alone.
///
/// Oracle (tclsh 8.6.14 / 9.0.4, identical): with `-map {show
/// ::app::widget::Show}`, `::app::widget show` runs the proc and
/// `::app::widget Show` is `unknown or ambiguous subcommand "Show": must
/// be show` — the key is arbitrary, so the applied edit set must keep
/// spelling it `show`.

/// With no dispatch, nothing proves which command the `-map` value names
/// when the ensemble runs, so the rename refuses rather than leave the
/// map naming the old command.

/// The `-subcommands` half, and the true negative for the gate above: the
/// gate must not over-correct into never rewriting an ensemble dispatch
/// word.
///
/// Oracle (tclsh 8.6.14 / 9.0.4, identical): a `-subcommands {alpha}`
/// ensemble whose proc has been renamed to `beta` answers
/// `invalid command name "alpha"` — the entry *is* the target's tail, so
/// it and the dispatch word must move with the declaration.

/// The gate is a *rename* gate, not a reference rule. Both
/// dispatch sites stay in find-references (they are genuine references
/// under either provenance); only the emitted edit sets differ. The two
/// share `invocation_references_proc`, so this is the assertion that
/// stops the hazard being "fixed" by weakening references.

/// A dynamically built `-map` records no mapping at all, so
/// the dispatch word is never attributed to the target and no rename can
/// rewrite it. The abstention is inherited from the recording site rather
/// than re-decided in rename.

/// The class-rename tier carries the same gate. A `-map`
/// target can name a class command just as easily as a proc
/// (`-map {make ::Widget}` dispatches `widget make` to `::Widget`), and
/// `rename_class` gathers call sites through the same invocation loop, so
/// leaving it ungated would move the corruption one tier over.

/// The cross-document half: the workspace edit path
/// ([`cross_document_symbol_edits`], which `workspace_symbol_rename_edits`
/// drives over *every* document) gathers the same invocation records, so
/// it needs the same provenance gate — otherwise the corruption simply
/// moves from the in-document tier to the workspace one.
///
/// The `-subcommands` half is the control: the identical shape, sharing
/// the identical path, does rewrite its dispatch word — so the `-map`
/// verdict below is the gate at work, not a path that never reaches the
/// site.

// namespace-aware proc renames

#[test]
fn namespace_prefix_of_qualified_names() {
    assert_eq!(namespace_prefix_of("::myns::greet"), "::myns");
    assert_eq!(namespace_prefix_of("::a::b::c"), "::a::b");
    assert_eq!(namespace_prefix_of("::greet"), "");
    assert_eq!(namespace_prefix_of("greet"), "");
}

// class rename

/// Oracle (tclsh 8.6, 9.0 and 9.1): renaming only the declaration and
/// the static call heads breaks each of these programs. A name reached
/// dynamically (`$c new`, `oo::define $c`) fails with `invalid command
/// name "MyClass"` or `MyClass does not refer to an object`; a
/// `superclass`, `mixin` or `forward` operand left unwritten fails the
/// same way; an `[info object class]` comparison prints `different`
/// instead of `same`; and a taken name fails with `can't create object
/// "Renamed": command already exists with that name`. A superclass the
/// document does not declare runs a constructor nobody has read. A
/// method comparing `[self class]` or `[info object class [self]]` with
/// `::MyClass` prints `0` instead of `1`. Each rename must refuse.

/// Oracle (tclsh 8.6, 9.0 and 9.1): renaming a subclass with its static
/// call heads, including one reached from `namespace eval`, keeps
/// `base ::Base` and the instance class follows the new name.

fn rename_at_8_6(
    source: &str,
    line: u32,
    character: u32,
    new_name: &str,
) -> Result<Vec<TextEdit>, crate::rename_safety::RenameRefusal> {
    rename_with_diagnosis(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        line,
        character,
        new_name,
        &analyse(source),
        None,
    )
}

/// Oracle (tclsh 8.6, 9.0, 9.1): a method or constructor body looks a
/// command up in the object's namespace, then `::oo::Helpers`, then
/// global. Renaming the global procedure and both member-body calls
/// keeps the program printing `h`.

/// Oracle (tclsh 8.6, 9.0, 9.1): a conditional body inside a method runs
/// in the method's frame and namespace, so its call follows the same
/// lookup (`if_*`: `h` before and after).

/// Oracle (tclsh 8.6, 9.0, 9.1): `::oo::Helpers::helper` shadows the
/// global `helper` inside a method (`helpers` before and after), so the
/// method's call is not a reference to the renamed global procedure.

/// Oracle (tclsh 8.6, 9.0, 9.1): the object namespace's `my` and
/// `::oo::Helpers` both precede global lookup in a method, so a member
/// call renamed to `my` or to a Helpers command would reach it
/// (`c_collide`: `helpers`, not `global`); a relative `proc` in a method
/// body publishes into the object namespace (`e_pub`: `local`).

/// Oracle (tclsh 8.6, 9.0, 9.1): renaming a class whose method calls a
/// global procedure keeps `hi h`.

/// The lenient `tcl` environment: lexical workspace rename advice is its
/// domain only.
fn analyse_tcl(source: &str) -> AnalysisResult {
    tcl_compiler::analyser::Analyser::new()
        .analyse(source, "tcl")
        .clone()
}
