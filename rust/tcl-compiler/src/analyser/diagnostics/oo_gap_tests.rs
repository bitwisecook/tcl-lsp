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

//! `TclOO` calls that Tcl refuses for one word, a misspelt operation or an
//! unknown method, and the ones beside them that run (#3619).
//!
//! Every program reported here fails in the tclsh of each release it names;
//! every silent one runs.

use crate::analyser::Analyser;

const CODES: [&str; 5] = ["E002", "E003", "W001", "W308", "W315"];
const BOTH: &[&str] = &["tcl8.6", "tcl9.0", "tcl9.1"];
const NINE: &[&str] = &["tcl9.0", "tcl9.1"];

/// Each report with the text it marks, identical on the whole-file and
/// per-item paths.
fn marks(source: &str, dialect: &str) -> Vec<(String, String)> {
    let collect = |result: crate::analyser::AnalysisResult| {
        let mut out: Vec<(String, String)> = result
            .diagnostics
            .iter()
            .filter(|d| CODES.contains(&d.code.as_str()))
            .map(|d| {
                let text = &source[d.span.start() as usize..d.span.end() as usize];
                (d.code.as_str().to_owned(), text.to_owned())
            })
            .collect();
        out.sort();
        out
    };
    let whole = collect(Analyser::new().analyse(source, dialect));
    let per_item = collect(Analyser::new().analyse_per_item(source, dialect));
    assert_eq!(whole, per_item, "whole-file and per-item: {source}");
    whole
}

fn reports(source: &str, dialects: &[&str], code: &str, text: &str) {
    for dialect in dialects {
        let expected = [(code.to_owned(), text.to_owned())];
        assert_eq!(marks(source, dialect), expected, "{dialect}\n{source}");
    }
}

fn silent(source: &str, dialects: &[&str]) {
    for dialect in dialects {
        assert_eq!(marks(source, dialect), [], "{dialect}\n{source}");
    }
}

#[test]
fn a_misspelt_info_operation() {
    let class = "oo::class create A {method m {} {}}\nset a [A new]\n";
    for (call, word) in [
        ("info class methds A", "methds"),
        ("info object clss $a", "clss"),
        ("puts [info object bogus $a]", "bogus"),
    ] {
        reports(&format!("{class}{call}\n"), BOTH, "W001", word);
    }
    for call in [
        "info class methods A",
        "info class meth A",
        "set op methods; info class $op A",
        "info class {*}{methods A}",
    ] {
        silent(&format!("{class}{call}\n"), BOTH);
    }
    silent(
        "proc ::oo::InfoClass::extra c {}\nnamespace ensemble configure ::oo::InfoClass -map [dict merge [namespace ensemble configure ::oo::InfoClass -map] {extra ::oo::InfoClass::extra}]\ninfo class extra A\n",
        BOTH,
    );
    for extension in [
        "set m [namespace ensemble configure info -map]\ndict set m class list\nnamespace ensemble configure info -map $m",
        "namespace ensemble configure [dict get [namespace ensemble configure info -map] class] -unknown {apply {args {return list}}}",
    ] {
        silent(&format!("{extension}\n{class}info class extra A\n"), BOTH);
    }
}

#[test]
fn an_unknown_slot_operation() {
    let class = "oo::class create M {}\n";
    for word in ["mixin", "superclass", "filter", "variable"] {
        let source = format!("{class}oo::class create A {{{word} -bogus M}}\n");
        reports(&source, BOTH, "W315", "-bogus");
    }
    reports(
        "oo::class create M {}\noo::class create A {}\noo::define A mixin -bogus M\n",
        BOTH,
        "W315",
        "-bogus",
    );
    silent(
        &format!(
            "{class}oo::class create A {{}}\nif {{[package vsatisfies [package provide Tcl] 9.0]}} {{oo::define A mixin -prepend M}}\n"
        ),
        BOTH,
    );
    silent(
        &format!(
            "{class}namespace eval my {{proc mixin args {{}}\nnamespace path ::oo::define}}\noo::class create Meta {{superclass oo::class; definitionnamespace -class ::my}}\nMeta create A {{mixin -twice M}}\n"
        ),
        NINE,
    );
    silent(
        "oo::class create A {}\noo::define A mixin -remove A\n",
        NINE,
    );
    for word in ["-append", "-set"] {
        silent(
            &format!("{class}oo::class create A {{mixin {word} M}}\n"),
            BOTH,
        );
    }
    let twice = "{method -twice args {tailcall my -append {*}$args}\nexport -twice}";
    for extension in [
        format!("oo::define ::oo::Slot {twice}"),
        format!("namespace eval oo {{define Slot {twice}}}"),
        format!("oo::objdefine ::oo::define::mixin {twice}"),
        "rename ::oo::define::mixin ::mixin0\nproc ::oo::define::mixin args {}".to_owned(),
        "namespace eval ::oo::define {proc mixin args {}}".to_owned(),
        "namespace eval oo {namespace eval define {proc mixin args {}}}".to_owned(),
        "set n ::oo::define\nproc ${n}::mixin args {}".to_owned(),
        "rename oo::define od\nproc oo::define args {}\nrename oo::class oc\nproc oo::class args {}".to_owned(),
        format!("set s ::oo::S\nappend s lot\noo::define $s {twice}"),
        "source slots.tcl".to_owned(),
    ] {
        silent(
            &format!("{extension}\n{class}oo::class create A {{mixin -twice M}}\n"),
            BOTH,
        );
    }
}

#[test]
fn a_method_that_self_forward_gives_the_class() {
    for definition in [
        "oo::class create C {self forward f list a}",
        "oo::class create C {self {forward f list a}}",
        "oo::class create C {}\noo::define C self forward f list a",
        "oo::class create C {self forward f list a\nself method g {} {my f; [self] f}}\nC g",
        "oo::class create C {self forward F list a\nself {export F; forward f list}}\nC F",
        "oo::class create B {self method f {x} {}}\noo::class create C {superclass B; self forward f list a}",
    ] {
        silent(&format!("{definition}\nC f 1 2 3\n"), BOTH);
    }
    silent(
        "oo::class create C {self forward f list a\nself renamemethod f Q}\nC Q\n",
        BOTH,
    );
    for source in [
        "oo::class create C {forward f list a}\nC f 1\n",
        "oo::class create C {self forward f list; self deletemethod f}\nC f 1\n",
        "oo::class create C {self forward f list}\noo::define C self deletemethod f\nC f 1\n",
        "oo::class create C {self forward f list; self renamemethod f q}\nC f 1\n",
        "oo::class create B {self forward f list a}\noo::class create C {superclass B}\nC f 1\n",
        "oo::class create C {self forward f list a}\n[C new] f\n",
        "oo::class create C {self forward f list a}\nset o [C new]\n$o f\n",
        "oo::class create C {self forward f list a\nmethod m {} {my f}}\n[C new] m\n",
    ] {
        reports(source, BOTH, "W308", "f");
    }
    for hidden in [
        "oo::class create C {self forward F list 1\nself renamemethod F q}\nputs [C q]\n",
        "oo::class create C {self forward q list 1\nself unexport q}\nputs [C q]\n",
    ] {
        reports(hidden, BOTH, "W308", "q");
    }
    reports(
        "oo::class create C {self forward F list a}\nC F 1\n",
        BOTH,
        "W308",
        "F",
    );
}
