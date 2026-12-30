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

//! #3606 and #3630: Find References, Rename and the hover count find every place
//! that names a variable, the command word, an array index, `unset` and a `subst`
//! template included. tclsh 8.6.18 and 9.0.4 run every program here, and print
//! the same after the rename.

use crate::common::{Lsp, unique_uri};
use crate::issue2992_ensembles::{edit_sites, reference_sites};

/// `@` stands before each occurrence of the variable, its declaration first.
const PROGRAMS: &[&str] = &[
    // The report: an object in a procedure.
    "oo::class create C {method m {{a 1}} {return $a}}\nproc p {@object} {\n    @$object m\n    puts @$object\n    set r [@$object m 2]\n    [@$object m puts] $r\n    @$object m @$object\n    return [@$object m [@$object m 3]]\n}\nputs [p [C new]]\n",
    "set @c lindex\nputs [@$c {a b} 0]\nputs [@${c} {a b} 1]\n@$c {a b} 1\nputs @$c\n",
    "proc w.b {a} {puts $a}\nset @w w\n@$w.b 1\n@${w}.b 2\n\"@$w.b\" 3\n",
    "proc p {@o} {\n    if {[@$o a] eq {a}} {@$o b}\n    foreach i {1 2} {@$o $i}\n    catch {@$o c} e\n    set l [list [expr {[string length [@$o d]] + 1}] $e]\n    return $l\n}\nputs [p list]\n",
    // An array index.
    "array set a {k 1 k,k 2 1,2 3}\nset @i k\nputs $a(@$i)\nputs $a(@$i,@${i})\nputs \"<$a(@$i)>\"\nputs [set a(@$i)]\nputs [expr {$a(@$i) + 1}]\nputs $a([string trim @$i])\nset @i 0\nputs $a([set b [incr @i]],[incr @i])\n",
    "array set a {1 2 2 3 3 4}\nset @i 1\nputs $a($a($a(@$i)))\nset c(1) puts\n$c(@$i) x\n",
    // #3630: `unset`, in a script, a substitution and beside other names.
    "proc p {} {\n    set @v 1\n    puts @$v\n    unset @v\n    catch {unset @v}\n    set w [catch {unset -nocomplain -- @v w}]\n    return [info exists @v]\n}\nputs [p]\n",
    "set @a(x) 1\nunset @a(x)\nputs [array size @a][unset @a]\nset b 1\n",
    // Reads above the first command that binds the name.
    "proc p {l} {\n    foreach x $l {\n        if {[info exists @v]} {puts @$v}\n        set @v $x\n    }\n    unset -nocomplain @v\n}\np {1 2 3}\n",
    "proc p {s} {\n    switch -regexp -matchvar @m -indexvar i -- $s {\n        a(.) {puts @$m$i}\n    }\n    return @$m\n}\nputs [p abc]\n",
    // A `subst` template.
    "set @x 5\nset a(5) y\nputs [subst {@$x [incr @x] \\$x $a(5) @${x}}]\nputs [subst -nocommands {[f @$x]}]\nputs [subst -novariables {$x [set @x]}]\nputs {$x}\n",
];

/// The program without its marks, and where each mark stood.
fn unmarked(marked: &str) -> (String, Vec<(u32, u32)>) {
    let (mut sites, mut line, mut column) = (Vec::new(), 0, 0);
    for c in marked.chars() {
        match c {
            '@' => sites.push((line, column)),
            '\n' => (line, column) = (line + 1, 0),
            _ => column += 1,
        }
    }
    (marked.replace('@', ""), sites)
}

#[test]
fn every_read_of_a_variable_is_found() {
    for marked in PROGRAMS {
        // A global name in another open document is the same variable.
        let mut lsp = Lsp::tcl();
        let (source, sites) = unmarked(marked);
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, &source);
        let want: Vec<_> = sites
            .iter()
            .map(|&(line, column)| (uri.clone(), line.into(), column.into()))
            .collect();
        let (line, column) = sites[0];
        let references = lsp.references(&uri, line, column, true);
        assert_eq!(reference_sites(&references), want, "{source}");
        let edits = lsp.rename(&uri, line, column, "fresh");
        assert_eq!(edit_sites(&edits), want, "{source}");
        let hover = lsp.hover(&uri, line, column).to_string();
        let count = format!("{} reference(s)", sites.len() - 1);
        assert!(hover.contains(&count), "{count}: {hover}\n{source}");
    }
}
