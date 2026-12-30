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

//! `myclass` — call a method of the current object's class (Tcl 9.0).
//!
//! Like `my`, it is a command in each object's own namespace
//! (`::oo::Obj22::myclass`), so it works wherever that namespace is current
//! and nowhere else (tclsh 9.0.4: `invalid command name "myclass"` at the
//! top level).
use crate::prelude::*;
use tcl_dialect::model::SpecSurface;

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "myclass methodName ?arg ...?",
    ..FormSpec::DEFAULT
}];

const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    reads: true,
    writes: true,
    ..SideEffect::DEFAULT
}];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "myclass",
        runtime_backing: RuntimeBacking::shipped("myclass"),
        traits: Traits::LANGUAGE_KEYWORD | Traits::TCLOO_METHOD_CONTEXT,
        surface: Some(SpecSurface::TCL90_PLUS),
        arity: Arity::at_least(1),
        return_type: Some(TclType::String),
        side_effects: SIDE_EFFECTS,
        oo_context_facts: &[("", OoContextFact::ClassOfObject)],
        hover: Some(HoverSnippet {
            summary: "invoke any method, including non-exported ones, of the current object's class",
            synopsis: &["myclass methodName ?arg ...?"],
            snippet: "The myclass command is used within the body of a method, constructor, or destructor to call a method of the class of the current object, such as one that `classmethod` defines, or `new`. It reaches methods that are not exported. The class is the one the object was made from, which can be a subclass of the class that defines the method.",
            source: "Tcl man page my.n",
            examples: "oo::class create Shape {\n    classmethod kinds {} {return {circle square}}\n    method valid {kind} {expr {$kind in [myclass kinds]}}\n}\nputs [[Shape new] valid circle]    ;# -> 1",
            return_value: "The result of the invoked method.",
        }),
        forms: FORMS,
        ..CommandSpec::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use crate::model::ingress::static_context_for;

    #[test]
    fn it_calls_a_method_of_the_class_from_tcl_9() {
        let nine = static_context_for("tcl9.0").commands();
        assert!(nine.dispatches_on_class_of_object("myclass"));
        assert!(!nine.dispatches_on_class_of_object("my"));
        assert!(!nine.dispatches_on_class_of_object("self"));
        assert_eq!(nine.method_dispatch_keyword("myclass"), None);
        let eight = static_context_for("tcl8.6").commands();
        assert!(!eight.dispatches_on_class_of_object("myclass"));
    }
}
