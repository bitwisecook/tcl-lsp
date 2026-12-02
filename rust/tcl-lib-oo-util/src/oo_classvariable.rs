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

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "classvariable variableName ?...?",
    ..FormSpec::DEFAULT
}];

const HOVER: HoverSnippet = HoverSnippet {
    summary: "Link local variables to variables shared by every instance of a class.",
    synopsis: &["classvariable variableName ?...?"],
    snippet: "Valid only inside a method, constructor, or destructor body. Each variableName must be an unqualified scalar name — no :: namespace separator and no array-element syntax — and classvariable links it, in the calling scope, to the like-named variable in the namespace of the class that defined the running method, so its value is shared by every instance of that class. This is the class-level counterpart to the variable command, and is equivalent to the typevariable command that the snit package (tcllib) provides for approximately the same purpose. In a method defined directly on an object (e.g. through oo::objdefine), linking a name this way behaves like namespace upvar [namespace current] $var $var for each name listed.",
    source: "Tcl classvariable(n)",
    examples: "oo::class create Counted {\n    initialise {\n        variable count 0\n    }\n    variable number\n    constructor {} {\n        classvariable count\n        set number [incr count]\n    }\n    method report {} {\n        classvariable count\n        puts \"This is instance $number of $count\"\n    }\n}\nset a [Counted new]\nset b [Counted new]\n$a report                 ;# This is instance 1 of 2\nset c [Counted new]\n$b report                 ;# This is instance 2 of 3\n$c report                 ;# This is instance 3 of 3",
    return_value: "The empty string.",
};

/// Traits shared by both the core and `ooutil` entries.

///

/// `CREATES_SCOPE_ALIAS` marks that, like

/// `variable`, `global`, and `namespace upvar`, `classvariable` binds a

/// local name to a cell that lives in **another frame** — here the defining

/// class's namespace, shared by every instance. Consumers key off that one

/// trait (`var_scoping::scope_alias_local_indices`, which feeds the W211

/// unused-variable exemption, the optimiser's dead-store elimination, SCCP,

/// and shimmer thunking), so the fact belongs on the spec rather than in

/// any one of them.

const TRAITS: Traits = Traits::LANGUAGE_KEYWORD
    .union(Traits::TCLOO_METHOD_CONTEXT)
    .union(Traits::TCLOO_REQUIRES_METHOD_FRAME)
    .union(Traits::CREATES_SCOPE_ALIAS);

const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::Variable,
    writes: true,
    ..SideEffect::DEFAULT
}];

/// `classvariable name ?name ...?` — **every** word is a name, with no

/// interleaved values (`variable`'s layout strides by two; this one by one).

///

/// Without this, only the first word carried a `VarWrite` role, so

/// `classvariable a b` bound `a` and left `b` looking unbound — a false

/// W210 on the second and later names.

static REPEATED: &[RepeatedArgLayout] = &[RepeatedArgLayout::strided(ArgRole::VarWrite, 0, 1)];

/// The Tcllib `ooutil` package's own `::oo::Helpers::classvariable`, the

/// only way to get this spelling under Tcl 8.6/8.7 (core `TclOO` gained it

/// only in 9.0 — see the module doc).

#[must_use]
pub fn spec_ooutil_86() -> CommandSpec {
    CommandSpec {
        name: "classvariable",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            roles: &[tcl_registry::evaluation_context::RoleEvaluationContext {
                roles: &[
                    ArgRole::Body,
                    ArgRole::VarWrite,
                    ArgRole::VarRead,
                    ArgRole::VarCell,
                ],
                context: tcl_registry::evaluation_context::EvaluationContext {
                    frame: tcl_registry::evaluation_context::EvaluationFrame::ObjectReceiver,
                    ..tcl_registry::evaluation_context::EvaluationContext::INVOKING
                },
            }],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::CALLER
        }),
        traits: TRAITS,
        surface: Some(SpecSurface::TCL86),
        arity: Arity::at_least(1),
        return_type: Some(TclType::String),
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        repeated_args: REPEATED,
        hover: Some(HOVER),
        forms: FORMS,
        tcllib_package: Some("oo::util"),
        required_package: Some("oo::util"),
        ..CommandSpec::DEFAULT
    }
}
