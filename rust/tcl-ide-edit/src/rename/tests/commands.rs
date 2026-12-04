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

// namespace-aware proc renames

#[test]
fn namespace_prefix_of_qualified_names() {
    assert_eq!(namespace_prefix_of("::myns::greet"), "::myns");
    assert_eq!(namespace_prefix_of("::a::b::c"), "::a::b");
    assert_eq!(namespace_prefix_of("::greet"), "");
    assert_eq!(namespace_prefix_of("greet"), "");
}

// class rename

// Oracle (tclsh 8.6, 9.0 and 9.1): renaming only the declaration and
// the static call heads breaks each of these programs. A name reached
// dynamically (`$c new`, `oo::define $c`) fails with `invalid command
// name "MyClass"` or `MyClass does not refer to an object`; a
// `superclass`, `mixin` or `forward` operand left unwritten fails the
// same way; an `[info object class]` comparison prints `different`
// instead of `same`; and a taken name fails with `can't create object
// "Renamed": command already exists with that name`. A superclass the
// document does not declare runs a constructor nobody has read. A
// method comparing `[self class]` or `[info object class [self]]` with
// `::MyClass` prints `0` instead of `1`. Each rename must refuse.

// Oracle (tclsh 8.6, 9.0 and 9.1): renaming a subclass with its static
// call heads, including one reached from `namespace eval`, keeps
// `base ::Base` and the instance class follows the new name.

// Oracle (tclsh 8.6, 9.0, 9.1): a method or constructor body looks a
// command up in the object's namespace, then `::oo::Helpers`, then
// global. Renaming the global procedure and both member-body calls
// keeps the program printing `h`.

// Oracle (tclsh 8.6, 9.0, 9.1): a conditional body inside a method runs
// in the method's frame and namespace, so its call follows the same
// lookup (`if_*`: `h` before and after).

// Oracle (tclsh 8.6, 9.0, 9.1): `::oo::Helpers::helper` shadows the
// global `helper` inside a method (`helpers` before and after), so the
// method's call is not a reference to the renamed global procedure.

// Oracle (tclsh 8.6, 9.0, 9.1): the object namespace's `my` and
// `::oo::Helpers` both precede global lookup in a method, so a member
// call renamed to `my` or to a Helpers command would reach it
// (`c_collide`: `helpers`, not `global`); a relative `proc` in a method
// body publishes into the object namespace (`e_pub`: `local`).

// Oracle (tclsh 8.6, 9.0, 9.1): renaming a class whose method calls a
// global procedure keeps `hi h`.
