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

//! A factory prefix calls only commands that exist by then (#3202).

use super::*;

/// Factory prefixes for #3202, each `(before, body, after)`, that stop before
/// the factory runs or that the walk cannot follow. tclsh 8.5.19 to 9.1.0: a
/// command runs only once a statement that has already run defines it, a
/// rename leaves the old name undefined, and a `{*}` argument that expands to
/// nothing leaves a required formal unbound.
const STOPPED_PREFIXES: &[(&str, &str, &str)] = &[
    (
        "proc ::helper {} {return done}\n\
         oo::class create ::T::Other {\n\
             foreach x {} {error stop}\n\
             proc ::T::helper {} {error stop}\n\
         }",
        "helper",
        "proc ::T::helper {} {error stop}",
    ),
    (
        "proc ::helper {} {return done}\n\
         proc ::T::up {} {uplevel 1 {foreach x {} {error stop}; proc ::T::helper {} {error stop}}}\n\
         ::T::up",
        "helper",
        "",
    ),
    (
        "proc ::helper {} {return done}\n\
         catch {foreach x {} {error stop}; proc ::T::helper {} {error stop}}",
        "helper",
        "",
    ),
    (
        "proc ::T::helper {} {return done}",
        "catch {rename ::T::helper {}; error caught}; eval {helper}",
        "",
    ),
    ("", "interp alias {} ::return {} error; ::return stop", ""),
    (
        "namespace eval ::X {proc helper {} {return done}}
         namespace eval ::T {namespace path ::X}",
        "eval {helper}",
        "proc ::T::helper {} {return done}",
    ),
    (
        "proc ::helper {} {return done}
         namespace eval ::X {proc helper {} {error stop}}
         namespace eval ::T {namespace path ::X}",
        "eval {helper}",
        "",
    ),
    ("", "apply {{required} {return done}} {*}{}", ""),
    ("proc ::T::needs {a} {return}", "::T::needs {*}{}", ""),
    (
        "proc ::T::pre {} {proc ::T::helper3 {} {}}",
        "foreach x {1} {helper3}",
        "",
    ),
    (
        "",
        "foreach x {1} {late}",
        "proc ::T::late {} {return done}",
    ),
    ("", "eval {late}", "proc ::T::late {} {return done}"),
    ("", "late", "proc ::T::late {} {return done}"),
    ("foreach x {} {proc ::T::cond {} {}}", "cond", ""),
    (
        "proc ::T::orig {} {return done}\nrename ::T::orig ::T::moved",
        "foreach x {1} {orig}",
        "",
    ),
    (
        "proc ::T::orig {} {return done}\nrename ::T::orig ::T::moved",
        "foreach x {1} {moved}",
        "",
    ),
    (
        "proc ::T::helper {} {return done}\n\
         interp alias {} ::T::helper {} list",
        "foreach x {1} {helper}",
        "",
    ),
    (
        "proc ::T::helper {} {return done}\n\
         proc ::T::up {} {uplevel 1 {rename helper moved}}\n\
         namespace eval ::X {proc helper {} {}; ::T::up}",
        "foreach x {1} {::T::helper}",
        "",
    ),
    (
        "proc ::helper {} {return done}\n\
         foreach x {1} {proc ::T::helper {} {error stop}}",
        "helper",
        "",
    ),
    (
        "proc ::T::helper {} {return done}\n\
         foreach x {1} {rename ::T::helper {}}",
        "foreach y {1} {::T::helper}",
        "",
    ),
];

#[test]
fn a_factory_prefix_that_cannot_complete_publishes_nothing_issue_3202() {
    crate::install_surfaces();
    let published: Vec<_> = STOPPED_PREFIXES
        .iter()
        .filter(|(before, body, after)| {
            let prefix = format!(
                "{before}\nproc ::T::prefix {{}} {{{body}}}\n::T::prefix\n{after}\n::T::mkdialect ::T::D\n"
            );
            let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", &prefix);
            analysis(&source, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class")
        })
        .collect();
    assert!(published.is_empty(), "{published:#?}");
}
