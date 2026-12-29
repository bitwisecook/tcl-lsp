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

//! `callback` / `mymethod` — build a command prefix that re-enters a method
//! of the current object.
//!
//! One man page (`callback.n`, "callback, mymethod — Generate callbacks to
//! methods") documents both spellings, so both live here and share its hover
//! text: `mymethod` exists purely "for compatibility with the ooutil and snit
//! packages of Tcllib".
//!
//! **Version gating.** Both are genuine core `::oo::Helpers` members from the
//! 8.7-line `TclOO` onwards, which shipped as Tcl **9.0** (the 8.7 branch was
//! never cut as a stable release, so this registry's dialect axis reaches them
//! first at 9.0 — the same reasoning [`super::oo_classvariable`] records).
//! tclsh 9.0.4 vs tclsh 8.6.14, verbatim:
//!
//! ```text
//! 9.0.4: info commands ::oo::Helpers::*
//!        -> ::oo::Helpers::callback ::oo::Helpers::classvariable
//!           ::oo::Helpers::link ::oo::Helpers::mymethod ::oo::Helpers::next
//!           ::oo::Helpers::nextto ::oo::Helpers::self
//! 8.6.14: info commands ::oo::Helpers::*
//!        -> ::oo::Helpers::next ::oo::Helpers::nextto ::oo::Helpers::self
//!           ;# and a bare `callback Foo` in a method body is
//!           ;# `invalid command name "callback"`
//! ```
//!
//! `mymethod` therefore gets the **two** entries `link` gets: a 9.0+ core one
//! and an 8.6/8.7 one gated on Tcllib's `ooutil`, which installs a real
//! `proc ::oo::Helpers::mymethod` (tcllib-2-0 `modules/ooutil/ooutil.tcl:18`).
//! `callback` gets only the core entry — `ooutil` does not provide that
//! spelling, and under 8.6 the name reaches only a hand-rolled "`TclOO` Tricks"
//! wiki helper, i.e. an ordinary user `proc` the workspace index resolves on
//! its own (`ticklecharts` idx 51).
//!
//! **Scope.** Both are [`Traits::TCLOO_METHOD_CONTEXT`] *and*
//! [`Traits::TCLOO_REQUIRES_METHOD_FRAME`], on the same evidence as `link` /
//! `self` / `classvariable` — tclsh 9.0.4:
//!
//! ```text
//! top level:                  invalid command name "callback"
//! ::oo::Helpers::callback Foo: ::oo::Helpers::callback may only be called
//!                              from inside a method
//! class `initialise` body:    namespace which -command callback
//!                               -> ::oo::Helpers::callback   (resolves)
//!                             callback Foo
//!                               -> callback may only be called from inside
//!                                  a method                  (but cannot run)
//! method body:                callback Foo 1 2
//!                               -> ::oo::Obj22::my Foo 1 2
//! ```
//!
//! Neither carries a dispatch trait. `callback`/`mymethod` **build** a command
//! prefix and return it; nothing is invoked at the call site, and the method
//! named may well run in a completely different frame later (that is the whole
//! point of the command). Claiming [`Traits::TCLOO_SELF_DISPATCH`] would make
//! every consumer that walks dispatch sites treat the word as a call — see
//! that trait's docs for why `link`, which likewise only *prepares* a call,
//! is kept out of the family too. [`Traits::BUILDS_SELF_METHOD_PREFIX`] says
//! what the word names instead: a method of the current object.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const CALLBACK_FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "callback methodName ?arg ...?",
    ..FormSpec::DEFAULT
}];

const MYMETHOD_FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "mymethod methodName ?arg ...?",
    ..FormSpec::DEFAULT
}];

const SNIPPET: &str = "Used within the body of a method, constructor, or destructor to generate a script fragment (a proper list) that will invoke methodName on the current object — as reported by self — when it is later executed. Any additional arguments are supplied as leading arguments to that callback. mymethod is an alias of callback, named for compatibility with Tcllib's ooutil and snit packages. The generated prefix keeps working from outside any method (that is its purpose: file events, traces, after scripts), and it keeps naming the right object even if the object is renamed. methodName may be any exported or unexported method, but not a private one; if no such method exists when the callback fires, the object's unknown method handler is called.";

const EXAMPLES: &str = "oo::class create Echo {\n    variable chan\n    constructor {c} {\n        set chan $c\n        fileevent $chan readable [callback Readable]\n    }\n    method Readable {} {\n        if {[gets $chan line] >= 0} {\n            puts $chan $line\n        }\n    }\n}";

/// Hover for one spelling — same page, same prose, only the synopsis line
/// differs, so the two cannot drift apart.
const fn hover(synopsis: &'static [&'static str]) -> HoverSnippet {
    HoverSnippet {
        summary: "build a command prefix that invokes a method of the current object",
        synopsis,
        snippet: SNIPPET,
        source: "Tcl callback(n)",
        examples: EXAMPLES,
        return_value: "A command prefix (a proper list) that invokes methodName on the current object.",
    }
}

const CALLBACK_SYNOPSIS: &[&str] = &["callback methodName ?arg ...?"];
const MYMETHOD_SYNOPSIS: &[&str] = &["mymethod methodName ?arg ...?"];

/// Traits shared by every spelling and every dialect entry below.
///
/// See the module docs for the tclsh evidence behind each one.
const TRAITS: Traits = Traits::LANGUAGE_KEYWORD
    .union(Traits::TCLOO_METHOD_CONTEXT)
    .union(Traits::TCLOO_REQUIRES_METHOD_FRAME)
    .union(Traits::BUILDS_SELF_METHOD_PREFIX);

/// The core Tcl 9.0+ `oo::Helpers::callback`.
#[must_use]
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "callback",
        runtime_backing: RuntimeBacking::shipped("::oo::Helpers::callback"),
        traits: TRAITS,
        surface: Some(SpecSurface::TCL90_PLUS),
        arity: Arity::at_least(1),
        return_type: Some(TclType::List),
        hover: Some(hover(CALLBACK_SYNOPSIS)),
        forms: CALLBACK_FORMS,
        ..CommandSpec::DEFAULT
    }
}

/// The core Tcl 9.0+ `oo::Helpers::mymethod` — `callback` under its
/// Tcllib-compatibility name.
#[must_use]
pub fn mymethod_spec() -> CommandSpec {
    CommandSpec {
        name: "mymethod",
        runtime_backing: RuntimeBacking::shipped("::oo::Helpers::mymethod"),
        traits: TRAITS,
        surface: Some(SpecSurface::TCL90_PLUS),
        arity: Arity::at_least(1),
        return_type: Some(TclType::List),
        hover: Some(hover(MYMETHOD_SYNOPSIS)),
        forms: MYMETHOD_FORMS,
        ..CommandSpec::DEFAULT
    }
}
