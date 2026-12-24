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

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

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

const MYMETHOD_SYNOPSIS: &[&str] = &["mymethod methodName ?arg ...?"];

/// Traits shared by every spelling and every dialect entry below.
///
/// See the module docs for the tclsh evidence behind each one.
const TRAITS: Traits = Traits::LANGUAGE_KEYWORD
    .union(Traits::TCLOO_METHOD_CONTEXT)
    .union(Traits::TCLOO_REQUIRES_METHOD_FRAME)
    .union(Traits::BUILDS_SELF_METHOD_PREFIX);

/// The Tcllib `ooutil` package's own `::oo::Helpers::mymethod`, the only way
/// to get this spelling under Tcl 8.6/8.7 (core `TclOO` gained it with the
/// 8.7-line work that shipped as 9.0 — see the module doc).
#[must_use]
pub fn mymethod_spec_ooutil_86() -> CommandSpec {
    CommandSpec {
        name: "mymethod",
        traits: TRAITS,
        surface: Some(SpecSurface::TCL86),
        arity: Arity::at_least(1),
        return_type: Some(TclType::List),
        hover: Some(hover(MYMETHOD_SYNOPSIS)),
        forms: MYMETHOD_FORMS,
        tcllib_package: Some("oo::util"),
        required_package: Some("oo::util"),
        ..CommandSpec::DEFAULT
    }
}
