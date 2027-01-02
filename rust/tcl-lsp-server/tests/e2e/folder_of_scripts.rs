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

//! A folder of separate scripts: what an unrelated script does with a name
//! doesn't stop a rename, and what a script of the same program does with it
//! still does.

use crate::common::helpers::rename_edits;
use crate::common::{Lsp, unique_uri};

/// The first file, with `@` before the name to rename.
const PROCEDURE: &str = "proc @work {} {puts a}\nwork\n";
const METHOD: &str = "oo::class create K {method @sum {} {puts s}}\n[K new] sum\n";

/// Opens the scripts, renames at the `@` of the first one and gives the files
/// with edits, or the message.
/// `FIRST` to `FOURTH` stand for the names of the files.
fn rename(scripts: &[&str]) -> Result<Vec<String>, String> {
    let mut lsp = Lsp::tcl();
    let marked = scripts[0];
    let at = marked.find('@').expect("a mark");
    let line = marked[..at].matches('\n').count();
    let column = at - marked[..at].rfind('\n').map_or(0, |end| end + 1);
    let uris: Vec<String> = scripts.iter().map(|_| unique_uri("tcl")).collect();
    let names = uris
        .iter()
        .map(|uri| uri.rsplit('/').next().expect("a file name"));
    let marks: Vec<(&str, &str)> = ["FIRST", "SECOND", "THIRD", "FOURTH"]
        .into_iter()
        .zip(names)
        .collect();
    for (uri, script) in uris.iter().zip(scripts) {
        let text = marks
            .iter()
            .fold(script.replace('@', ""), |text, (mark, name)| {
                text.replace(mark, name)
            });
        lsp.open_ready_lang(uri, &text, "tcl9.0");
    }
    for uri in &uris {
        lsp.await_diagnostics(uri);
    }
    let (line, column) = (line.try_into().unwrap(), column.try_into().unwrap());
    let error = lsp.rename_error(&uris[0], line, column, "fresh");
    if let Some(message) = error["message"].as_str() {
        return Err(message.to_owned());
    }
    let edits = rename_edits(&lsp.rename(&uris[0], line, column, "fresh"));
    assert!(edits[&uris[0]].len() >= 2, "{edits:?}");
    Ok(edits.into_keys().collect())
}

#[test]
fn an_unrelated_script_does_not_stop_a_rename() {
    for (first, other) in [
        // It redefines commands that the first script uses.
        (METHOD, "proc unknown {args} {}\nproc set {a b} {}\n"),
        (
            PROCEDURE,
            "proc unknown {args} {return work}\nproc set {a b} {}\n",
        ),
        // It has the name for itself, and computes names.
        (PROCEDURE, "proc work {} {puts b}\nset c work\n$c\n"),
        (PROCEDURE, "proc work {} {return b}\nrename work job\njob\n"),
        (PROCEDURE, "set c work\nforeach part {work more} {$part}\n"),
        (
            METHOD,
            "oo::class create K {method sum {} {puts t}}\nset m sum\n[K new] $m\n",
        ),
        (
            METHOD,
            "oo::class create L {method sum {} {puts t}}\nset m sum\n[L new] $m\n",
        ),
        (METHOD, "set text sum\neval $text\n"),
        (
            "namespace eval n {proc @work {} {puts a}}\nn::work\n",
            "namespace eval n {proc work {} {puts b}; foreach c {work} {$c}}\n",
        ),
        (
            "oo::class create K {}\nputs [@K new]\n",
            "oo::class create K {}\nset c K\nputs [$c new]\n",
        ),
    ] {
        let renamed = rename(&[first, other]);
        assert!(renamed.is_ok(), "{other}{renamed:?}");
    }
}

/// The other script runs the first one, or one needs the definition of the
/// other.
#[test]
fn a_script_of_the_same_program_still_stops_a_rename() {
    for (first, other) in [
        (PROCEDURE, "source FIRST\nset c work\n$c\n"),
        (
            PROCEDURE,
            "source FIRST\nproc work {} {puts b}\nforeach c {work} {$c}\n",
        ),
        (METHOD, "source FIRST\nset m sum\n[K new] $m\n"),
        // Its own definition only stands in when there is none.
        (
            PROCEDURE,
            "if {[info commands work] eq \"\"} {proc work {} {puts b}}\nforeach c {work} {$c}\n",
        ),
        (
            PROCEDURE,
            "if {![catch {info args work}]} {return}\nproc work {} {puts b}\nforeach c {work} {$c}\n",
        ),
        // It makes the class that the first one uses.
        (
            "oo::define K method more {} {}\nputs [@K new]\n",
            "oo::class create K {}\nforeach c {K} {puts [$c new]}\n",
        ),
        (
            "oo::class create K {}\nputs [@K new]\n",
            "if {![info object isa object K]} {oo::class create K {}}\n",
        ),
    ] {
        let message = rename(&[first, other]).expect_err(other);
        assert!(message.contains("cannot rename"), "{message}");
    }
}

#[test]
fn two_scripts_that_a_third_one_runs_are_one_program() {
    let mut lsp = Lsp::tcl();
    let uris: Vec<String> = (0..3).map(|_| unique_uri("tcl")).collect();
    let name = |uri: &String| uri.rsplit('/').next().expect("a file name").to_owned();
    let main = format!("source {}\nsource {}\n", name(&uris[0]), name(&uris[1]));
    let texts = ["proc work {} {puts a}\n", "set c work\n$c\n", &main];
    for (uri, text) in uris.iter().zip(texts) {
        lsp.open_ready_lang(uri, text, "tcl9.0");
    }
    for uri in &uris {
        lsp.await_diagnostics(uri);
    }
    let error = lsp.rename_error(&uris[0], 0, 6, "fresh");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.contains(&name(&uris[1])), "{message}");
}

/// `THIRD` is a helper file that the first two scripts load.
const HELPED: &str = "source THIRD\nproc @work {} {puts a}\nwork\n";
const HELPER: &str = "proc help {} {}\n";

#[test]
fn two_scripts_with_the_same_helper_are_two_programs() {
    for other in [
        "source THIRD\nproc work {} {puts b}\nforeach c {work} {$c}\n",
        "source THIRD\nproc more {} {}\nforeach c {work more} {$c}\n",
    ] {
        let renamed = rename(&[HELPED, other, HELPER]);
        assert!(renamed.is_ok(), "{other}{renamed:?}");
    }
}

#[test]
fn a_shared_helper_links_the_scripts_that_need_its_name() {
    let computed = "source THIRD\nforeach c {work} {$c}\n";
    let own = "source THIRD\nproc work {} {puts b}\nrun\n";
    let called = "source THIRD\n@work\n";
    let cases: [&[&str]; 6] = [
        // The helper defines the name, or loads what defines it.
        &[called, computed, "proc work {} {}\n"],
        &[called, computed, "source FOURTH\n", "proc work {} {}\n"],
        &[
            "proc @work {} {}\nwork\n",
            computed,
            "source FOURTH\nwork\n",
            "source FIRST\n",
        ],
        // The helper calls what each script defines.
        &[HELPED, own, "proc run {} {foreach c {work} {$c}}\n"],
        // Another file runs both scripts.
        &[HELPED, computed, HELPER, "source FIRST\nsource SECOND\n"],
        &[
            "proc @work {} {}\nwork\n",
            "foreach c {work} {$c}\n",
            "source FIRST\n",
            "source THIRD\nsource SECOND\n",
        ],
    ];
    for scripts in cases {
        let message = rename(scripts).expect_err(scripts[1]);
        assert!(message.contains("cannot rename"), "{message}");
    }
}

#[test]
fn a_computed_path_to_the_helper_links_it() {
    for path in [
        "[file dirname [info script]]/SECOND",
        "\"[file dirname [info script]]/SECOND\"",
        "[file dirname [file normalize $argv0]]/SECOND",
    ] {
        let script = format!("proc @work {{}} {{puts a}}\nsource {path}\nwork\n");
        let helper = "set c work\n$c\n";
        rename(&[&script, helper]).expect_err(path);
        rename(&[PROCEDURE, helper]).expect("nothing links the two");
    }
}

/// A library that is put together from parts holds their code a second time.
/// Whichever file is loaded last replaces every procedure with the variable.
#[test]
fn a_whole_copy_of_the_code_does_not_stop_a_rename() {
    let add = "proc n::add {} {variable @total; incr total}\n";
    let get = "proc n::get {} {variable total; return $total}\n";
    let library = format!("namespace eval n {{}}\n{add}{get}");
    let both = "source FIRST\nsource SECOND\n";
    let renamed = rename(&[&library, &library, both]).expect("the copy is whole");
    assert_eq!(renamed.len(), 1, "{renamed:?}");
    for part in [
        add.to_owned(),
        format!("namespace eval n {{variable total 1}}\n{add}{get}"),
        format!("{add}if {{$argc}} {{{get}}}\n"),
        format!("{add}{get}proc n::reset {{}} {{set n::total 0}}\n"),
    ] {
        rename(&[&library, &part, both]).expect_err(&part);
    }
}
