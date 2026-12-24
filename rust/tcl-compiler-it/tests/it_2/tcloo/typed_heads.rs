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

//! W307 on `TclOO` heads the analyser can type (#2609): `oo::copy` results,
//! `{*}`-expanded command prefixes and method calls that return instances.
//!
//! Every negative runs cleanly in tclsh 8.6.18 and 9.0.4 (the `callback`
//! case on 9.0 only); every W308 fails there with the quoted error.

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};

/// `(code, 1-based line, 1-based column)` for W307/W308, checked identical
/// between the whole-file and per-item paths.
fn w307_w308(src: &str, dialect: &str) -> Vec<(String, usize, usize)> {
    let collect = |result: AnalysisResult| {
        let mut out: Vec<(String, usize, usize)> = result
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "W307" | "W308"))
            .map(|d| {
                let off = d.span.start() as usize;
                let before = &src[..off];
                let line = before.matches('\n').count() + 1;
                let col = off - before.rfind('\n').map_or(0, |i| i + 1) + 1;
                (d.code.as_str().to_owned(), line, col)
            })
            .collect();
        out.sort();
        out
    };
    crate::install_surfaces();
    let whole = collect(Analyser::new().analyse(src, dialect));
    let per_item = collect(Analyser::new().analyse_per_item(src, dialect));
    assert_eq!(whole, per_item, "whole-file and per-item disagree on {src}");
    whole
}

fn assert_on(dialects: &[&str], src: &str, expected: &[(&str, usize, usize)]) {
    let expected: Vec<(String, usize, usize)> = expected
        .iter()
        .map(|(c, l, col)| ((*c).to_owned(), *l, *col))
        .collect();
    for dialect in dialects {
        assert_eq!(w307_w308(src, dialect), expected, "{dialect}\n{src}");
    }
}

const BOTH: [&str; 2] = ["tcl8.6", "tcl9.0"];

#[test]
fn copy_of_a_typed_instance_is_typed_like_its_source() {
    let src = "oo::class create C { method m {} { return m } }\n\
               set o [C new]\n\
               set o2 [oo::copy $o]\n\
               puts [$o2 m]\n";
    assert_on(&BOTH, src, &[]);
}

#[test]
fn copy_dispatch_of_an_unknown_method_is_w308() {
    // tclsh: unknown method "zz": must be destroy or m. Before #2609 the
    // second dispatch hid both W307 and W308.
    let src = "oo::class create C { method m {} { return m } }\n\
               set o [C new]\n\
               set o2 [oo::copy $o]\n\
               puts [$o2 m]\n\
               $o2 zz\n";
    assert_on(&BOTH, src, &[("W308", 5, 5)]);
}

#[test]
fn expanded_callback_prefix_is_not_a_computed_head() {
    let src = "oo::class create C {\n\
               \x20   method tick {args} { return t }\n\
               \x20   method go {} { return [{*}[callback tick] 1] }\n\
               }\n\
               puts [[C new] go]\n";
    assert_on(&["tcl9.0"], src, &[]);
}

#[test]
fn expanded_list_and_namespace_code_prefixes_are_not_computed_heads() {
    let src = "proc foo {a} { return $a }\n\
               oo::class create D { method m {a} { return $a } }\n\
               set o [D new]\n\
               puts [{*}[namespace code foo] 1]\n\
               puts [{*}[list $o m] 1]\n";
    assert_on(&BOTH, src, &[]);
}

#[test]
fn unexpanded_callback_prefix_still_draws_w307() {
    // tclsh 9.0: invalid command name "::oo::Obj22::my tick".
    let src = "oo::class create C {\n\
               \x20   method tick {args} { return t }\n\
               \x20   method go {} { return [[callback tick] 1] }\n\
               }\n";
    assert_on(&["tcl9.0"], src, &[("W307", 3, 28)]);
}

#[test]
fn class_method_returning_my_new_types_its_result() {
    // tclsh: unknown method "bogus": must be destroy or hi.
    let src = "oo::class create C {\n\
               \x20   self method create_default {} { return [my new] }\n\
               \x20   method hi {} { return hi }\n\
               }\n\
               puts [[C create_default] hi]\n\
               [C create_default] bogus\n";
    assert_on(&BOTH, src, &[("W308", 6, 20)]);
}

#[test]
fn method_returning_a_new_instance_types_its_result() {
    // tclsh: unknown method "nope": must be destroy, next_node or val.
    let src = "oo::class create Node {\n\
               \x20   method next_node {} { return [Node new] }\n\
               \x20   method val {} { return v }\n\
               }\n\
               set n [Node new]\n\
               puts [[$n next_node] val]\n\
               [$n next_node] nope\n";
    assert_on(&BOTH, src, &[("W308", 7, 16)]);
}

#[test]
fn method_with_an_unknown_result_is_not_reported() {
    // The method is known; only its result is not.
    let src = "oo::class create Node {\n\
               \x20   method pick {x} { return $x }\n\
               }\n\
               set n [Node new]\n\
               puts [[$n pick puts] hello]\n";
    assert_on(&BOTH, src, &[]);
}

#[test]
fn unknown_command_head_still_draws_w307() {
    let src = "catch {[string cat nosuch] bar}\n";
    assert_on(&BOTH, src, &[("W307", 1, 8)]);
}

#[test]
fn copy_of_an_objdefined_instance_keeps_its_per_object_methods() {
    // tclsh 8.6.18 / 9.0.4: prints x and y — a copy keeps the source's
    // per-object methods and mixins.
    let src = "oo::class create C { method mrun {} {} }\n\
               set a [C new]\n\
               oo::objdefine $a method extra {} { return x }\n\
               set b [oo::copy $a]\n\
               puts [$b extra]\n\
               oo::class create M { method mixed {} { return y } }\n\
               set c [C new]\n\
               oo::objdefine $c mixin M\n\
               set d [oo::copy $c]\n\
               set e [oo::copy $d]\n\
               puts [$e mixed]\n";
    assert_on(&BOTH, src, &[]);
}
