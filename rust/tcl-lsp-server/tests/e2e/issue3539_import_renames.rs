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

//! #3539 and #3649: Rename follows a command through `namespace export` and
//! `namespace import`, a braced name word, a script of one word, and a
//! namespace variable into every `namespace eval` of its namespace. tclsh
//! 8.6.18 and 9.0.5 run every program here, and print the same after the
//! rename.

use serde_json::Value;

use crate::common::helpers::rename_edits;
use crate::common::{Lsp, unique_uri};
use crate::issue2992_ensembles::reference_sites;

/// `@` stands before each place that a rename to `hush` changes.
const RENAMED: &[&str] = &[
    // An exact import, also in braces, and a call through it.
    "namespace eval a {namespace export @helper; proc @helper {} {return a}}\nnamespace eval c {namespace import @::a::helper; proc u {} {@helper}}\nputs [c::u][@c::helper]\n",
    "namespace eval a {namespace export {@helper}; proc @helper {} {return a}}\nnamespace eval c {namespace import {@::a::helper} ; proc u {} {{@helper}}}\nputs [c::u]\n",
    // Patterns that match the new name too.
    "namespace eval a {namespace export h*; proc @helper {} {return a}}\nnamespace eval c {namespace import ::a::*; proc u {} {@helper}}\nputs [c::u][@c::helper]\n",
    // An import that is exported and imported again, and taken away by name.
    "namespace eval a {namespace export @helper; proc @helper {} {return a}}\nnamespace eval b {namespace import ::a::*; namespace export @helper}\nnamespace eval c {namespace import @::b::helper}\nputs [@c::helper][@b::helper]\nnamespace eval c {namespace forget @::b::helper}\nputs [info commands ::c::*]\n",
    // A class.
    "namespace eval a {namespace export @helper; oo::class create @helper {method m {} {return m}}}\nnamespace eval c {namespace import @::a::helper; proc u {} {[@helper new] m}}\nputs [c::u]\n",
    // An alias of the import keeps its own name.
    "namespace eval a {namespace export @helper; proc @helper {} {return a}}\nnamespace import @::a::helper\ninterp alias {} ::b::helper {} @::helper\nputs [@helper][b::helper]\n",
    // Names and scripts of one word.
    "proc {@helper} {args} {return q}\nputs [@helper]\n",
    "proc @helper {args} {return q$args}\nputs [eval @helper]\nputs [eval [list @helper 3]][eval @helper 1 2]\nset x 1\nputs [eval @helper $x]\neval @helper $x\nputs [catch @helper e]\ncatch @helper e\nnamespace eval :: @helper\nputs [if 1 @helper]\nputs [eval \"@helper\"]\n",
    // A variable in every body of its namespace.
    "namespace eval pkg {variable @helper 1}\nnamespace eval pkg {puts @$helper}\nputs @$pkg::helper\n",
    "namespace eval pkg {variable @helper 1; puts @$helper}\nnamespace eval pkg {set @helper 2; puts @$helper}\nnamespace eval pkg {proc v {} {variable @helper; return @$helper}}\nputs [pkg::v]\n",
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

/// The program with the name at each mark renamed to `hush`.
fn renamed(marked: &str) -> String {
    let mut parts = marked.split('@');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str(&part.replacen("helper", "hush", 1));
    }
    out
}

fn applied(source: &str, edits: &[Value]) -> String {
    let index = tcl_lexer::LineIndex::new(source);
    let offset = |position: &Value| {
        let part = |name: &str| u32::try_from(position[name].as_u64().unwrap()).unwrap();
        let column = tcl_lexer::Utf16Col::new(part("character"));
        index.offset_at_utf16(part("line"), column, source) as usize
    };
    let mut edits: Vec<_> = edits
        .iter()
        .map(|edit| {
            let (start, end) = (&edit["range"]["start"], &edit["range"]["end"]);
            let text = edit["newText"].as_str().unwrap();
            (offset(start)..offset(end), text)
        })
        .collect();
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut text = source.to_owned();
    for (range, new_text) in edits {
        text.replace_range(range, new_text);
    }
    text
}

#[test]
fn a_rename_follows_the_command_or_variable_everywhere() {
    for marked in RENAMED {
        let mut lsp = Lsp::tcl();
        let (source, sites) = unmarked(marked);
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, &source);
        for &(line, column) in &sites {
            // From the last letter: a mark may stand before a qualifier.
            let text = source.lines().nth(line as usize).unwrap();
            let name = text[column as usize..].find("helper").unwrap();
            let at = column + u32::try_from(name).unwrap() + 5;
            let edits = lsp.rename(&uri, line, at, "hush");
            let edits = rename_edits(&edits).remove(&uri).unwrap_or_default();
            assert_eq!(applied(&source, &edits), renamed(marked), "{line}:{at}");
        }
    }
}

/// The library and the program that sources it, as `(library, program)`.
const TWO_FILES: &[(&str, &str)] = &[
    (
        "namespace eval a {namespace export @helper; proc @helper {} {return a}}\n",
        "namespace eval c {namespace import @::a::helper; proc u {} {@helper}}\nputs [c::u][@c::helper]\n",
    ),
    (
        "namespace eval a {namespace export h*; proc {@helper} {} {return a}}\n",
        "namespace eval c {namespace import ::a::*; proc u {} {@helper}}\nputs [c::u][@c::helper]\n",
    ),
    (
        "namespace eval a {proc @helper {} {return a}}\nnamespace eval a {namespace export @helper}\nnamespace eval b {namespace import @::a::helper; namespace export @helper}\n",
        "namespace eval c {namespace import ::b::*; proc u {} {@helper}}\n",
    ),
];

#[test]
fn a_rename_follows_imports_into_other_files() {
    for (library, program) in TWO_FILES {
        let mut lsp = Lsp::tcl();
        let files = [library, program].map(|marked| {
            let (source, sites) = unmarked(marked);
            (unique_uri("tcl"), source, sites, renamed(marked))
        });
        for (uri, source, ..) in &files {
            lsp.open_ready(uri, source);
        }
        let declaration = files[0].1.find("proc").unwrap();
        let name = declaration + files[0].1[declaration..].find("helper").unwrap();
        let call = files[1].1.lines().next().unwrap().rfind("helper").unwrap();
        for (uri, at) in [(&files[0].0, name), (&files[1].0, call)] {
            let edits = lsp.rename(uri, 0, u32::try_from(at).unwrap(), "hush");
            let mut edits = rename_edits(&edits);
            for (uri, source, _, want) in &files {
                let edits = edits.remove(uri).unwrap_or_default();
                assert_eq!(applied(source, &edits), *want, "{library}{program}");
            }
        }
    }
}

/// A rename to `fresh` that would break the program, and why.
const REFUSED: &[(&str, &str, &str)] = &[
    (
        "namespace eval a {namespace export h*; proc helper {} {return a}}\n",
        "namespace eval c {namespace import ::a::*; proc u {} {helper}}\n",
        "`namespace export h*`, which does not match `fresh`",
    ),
    (
        "namespace eval a {namespace export *; proc helper {} {return a}}\n",
        "namespace eval c {namespace import ::a::h*; proc u {} {helper}}\n",
        "does not match `fresh`",
    ),
    (
        "namespace eval a {namespace export *; proc helper {} {return a}}\n",
        "namespace eval c {namespace import ::a::helper; proc fresh {} {}}\n",
        "would then meet the command",
    ),
    (
        "namespace eval a {namespace export *; proc helper {} {return a}}\n",
        "namespace eval c {namespace import ::a::*; proc u {} {helper}}\nputs [c::u]\nnamespace eval c {namespace forget ::a::helper}\n",
        "`namespace forget`",
    ),
];

#[test]
fn a_rename_that_an_import_cannot_follow_is_refused() {
    for (library, program, reason) in REFUSED {
        let at = u32::try_from(library.find("helper").unwrap()).unwrap();
        let mut lsp = Lsp::tcl();
        let one = unique_uri("tcl");
        lsp.open_ready(&one, &format!("{library}{program}"));
        let refused = lsp.rename_error(&one, 0, at, "fresh").to_string();
        assert!(refused.contains(reason), "{program}: {refused}");

        let mut lsp = Lsp::tcl();
        let (first, second) = (unique_uri("tcl"), unique_uri("tcl"));
        lsp.open_ready(&first, library);
        lsp.open_ready(&second, program);
        let refused = lsp.rename_error(&first, 0, at, "fresh").to_string();
        assert!(refused.contains(reason), "{program}: {refused}");
    }
}

/// #3649: an import made before a `rename` freed the name keeps the first
/// procedure. tclsh 8.6.18 prints OLD, OLD, NEW, NEW.
#[test]
fn an_import_keeps_the_procedure_it_was_made_from() {
    for pattern in ["p", "*"] {
        let source = format!(
            "namespace eval n {{proc p {{}} {{return OLD}}; namespace export p}}\nnamespace import ::n::{pattern}\nputs [p]\nrename n::p n::old\nnamespace eval n {{proc p {{}} {{return NEW}}}}\nputs [p]\nputs [n::p]\nnamespace eval q {{namespace import ::n::{pattern}; puts [p]}}\n"
        );
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, &source);
        let exact = |line, column| (pattern == "p").then_some((line, column));
        let first = [
            Some((0, 23)),
            exact(1, 17),
            Some((2, 6)),
            Some((3, 7)),
            Some((5, 6)),
        ];
        let second = [Some((4, 23)), Some((6, 6)), exact(7, 35), Some((7, 49))];
        for (line, want) in [(0, &first[..]), (4, &second[..])] {
            let want: Vec<_> = want
                .iter()
                .flatten()
                .map(|&(line, column)| (uri.clone(), line, column))
                .collect();
            let found = lsp.references(&uri, line, 23, true);
            assert_eq!(reference_sites(&found), want, "{pattern}");
        }
        let target = lsp.definition(&uri, 5, 6).to_string();
        assert!(target.contains("\"line\":0"), "{pattern}: {target}");
    }
}
