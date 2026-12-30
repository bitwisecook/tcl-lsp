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

//! What a call reaches once an import, a namespace or a command has gone:
//! hover, definition and diagnostics follow the command table Tcl keeps.

use crate::common::helpers::{hover_text, locations};
use crate::common::{Lsp, unique_uri};
use serde_json::Value;

const DIRECTIVES: [&str; 2] = ["", "# tcl-dialect: tcl8.6\n"];

/// The hover text and the definition lines at a place in `source`.
fn answers(source: &str, directive: &str, line: u32, column: u32) -> (String, Vec<u64>) {
    let shift = u32::from(!directive.is_empty());
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, &format!("{directive}{source}"));
    let hover = hover_text(&lsp.hover(&uri, line + shift, column));
    let lines = locations(&lsp.definition(&uri, line + shift, column))
        .iter()
        .filter_map(|found| found.range["start"]["line"].as_u64())
        .map(|line| line - u64::from(shift))
        .collect();
    (hover, lines)
}

fn diagnostic_lines(source: &str, code: &str) -> Vec<u64> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source)
        .iter()
        .filter(|found| found["code"].as_str() == Some(code))
        .filter_map(|found: &Value| found["range"]["start"]["line"].as_u64())
        .collect()
}

/// tclsh 8.4 to 9.1 run the builtin `format` in each of these.
#[test]
fn a_call_after_its_import_ended_reaches_the_builtin_3116() {
    for ended in [
        "namespace delete lib",
        "namespace eval n {namespace forget ::lib::format}",
    ] {
        let source = format!(
            "namespace eval lib {{proc format args {{return U}}; namespace export format}}\n\
             namespace eval n {{namespace import ::lib::format}}\n{ended}\n\
             namespace eval n {{format x}}\n"
        );
        for directive in DIRECTIVES {
            let (hover, lines) = answers(&source, directive, 3, 19);
            assert!(hover.contains("built-in command"), "{ended}: {hover}");
            assert!(lines.is_empty(), "{ended}: {lines:?}");
        }
    }
}

/// tclsh 8.4 to 9.1 answer `invalid command name` to each last line.
#[test]
fn an_old_name_after_a_qualified_rename_names_nothing_3116() {
    for (source, column) in [
        (
            "namespace eval n {proc foo {} {}}\nnamespace eval m {}; rename ::n::foo ::m::foo\nnamespace eval n {foo}\n",
            19,
        ),
        (
            "namespace eval n {proc foo {} {}}\nnamespace eval m {}; rename ::n::foo ::m::foo\nn::foo\n",
            4,
        ),
        (
            "namespace eval n {proc foo {} {}}\nrename n::foo n::bar\nn::foo\n",
            4,
        ),
    ] {
        for directive in DIRECTIVES {
            let answers = answers(source, directive, 2, column);
            assert_eq!(answers, (String::new(), Vec::new()), "{source}");
        }
    }
}

/// `rename` in `namespace eval n` looks its old name up in `n` first and makes
/// the new one there. tclsh 8.4 to 9.1 keep `::moved` and make `::n::y`.
#[test]
fn an_unqualified_rename_works_in_its_namespace_3097() {
    let source = "proc moved {} {return global}\n\
                  namespace eval n {proc moved {} {return local}; rename moved {}}\nmoved\n\
                  namespace eval n {moved}\nnamespace eval n {proc x {} {}; rename x y}\n\
                  n::y\nn::x\n";
    for directive in DIRECTIVES {
        for (line, column, found) in [
            (2, 1, Some(0)),
            (3, 19, Some(0)),
            (5, 4, Some(4)),
            (6, 4, None),
        ] {
            let (_, lines) = answers(source, directive, line, column);
            assert_eq!(lines, Vec::from_iter(found), "line {line}");
        }
    }
}

/// tclsh 8.5.19 runs the builtin, which has no `%b`: `bad field specifier`.
#[test]
fn an_import_that_ends_inside_a_body_uncovers_the_builtin_3114() {
    for ended in [
        "catch {namespace delete ::lib}",
        "if {1} {rename ::lib::format {}}",
        "foreach x 1 {namespace eval n {namespace forget ::lib::format}}",
    ] {
        let source = format!(
            "# tcl-dialect: tcl8.5\n\
             namespace eval lib {{proc format args {{return U}}; namespace export format}}\n\
             namespace eval n {{namespace import ::lib::format}}\n{ended}\n\
             namespace eval n {{format %b 5}}\n"
        );
        assert_eq!(diagnostic_lines(&source, "W138"), [4], "{ended}");
    }
}

/// `package require TclOO` does not load Clay: tclsh 8.6.18 answers `invalid
/// command name "clay::define"`.
#[test]
fn clay_needs_its_own_package_beside_tcloo_3178() {
    let source = "# tcl-dialect: tcl8.6\npackage require TclOO\nclay::define Foo {\n    method m {} {return 1}\n}\n";
    assert_eq!(diagnostic_lines(source, "W120"), [2]);
}

/// tclsh 8.4 to 9.1 print `local` for lines 2, 5 and 6, and answer `invalid
/// command name` to line 8.
#[test]
fn a_renamed_procedure_is_shown_under_its_new_name_3070() {
    let source = "namespace eval n {}\n\
                  proc ::n::format args {return local}\n\
                  namespace eval n {puts [format %b 5]}\n\
                  rename ::n::format ::n::fmt2\n\
                  namespace eval n {puts [catch {format %b 5}]}\n\
                  namespace eval n {puts [fmt2 %b 5]}\n\
                  puts [n::fmt2 %b 6]\n\
                  rename ::n::fmt2 {}\n\
                  namespace eval n {puts [catch {fmt2 %b 7}]}\n";
    for directive in DIRECTIVES {
        for (line, column, shown) in [
            (2, 25, "proc ::n::format {args}"),
            (5, 25, "proc ::n::fmt2 {args}"),
            (6, 9, "proc ::n::fmt2 {args}"),
        ] {
            let (hover, lines) = answers(source, directive, line, column);
            assert!(hover.contains(shown), "{directive}{line}: {hover}");
            assert_eq!(lines, [1], "{directive}{line}");
        }
        assert_eq!(
            answers(source, directive, 8, 32),
            (String::new(), Vec::new())
        );
    }
}

/// What the script puts at the new name, or Tcl finds before it, is the
/// command that runs. tclsh 8.6.18 and 9.0.5 agree on each.
#[test]
fn a_command_found_before_a_renamed_one_wins_3070() {
    for (source, line, column, found) in [
        (
            "proc original {old} {}\nrename original moved\nproc moved {new extra} {}\nmoved 1 2\n",
            3,
            1,
            2,
        ),
        (
            "proc original {old} {}\nrename original moved\n\
             namespace eval lib {proc moved {new extra} {}; namespace export moved}\n\
             namespace eval n {\n    namespace import ::lib::*\n    moved 1 2\n}\n",
            5,
            5,
            2,
        ),
    ] {
        for directive in DIRECTIVES {
            let (hover, lines) = answers(source, directive, line, column);
            assert!(
                hover.contains("{new extra}"),
                "{directive}{source}: {hover}"
            );
            assert_eq!(lines, [found], "{directive}{source}");
        }
    }
}

/// tclsh 8.4 and 8.5 run the builtin, which has no `%b`, on the last line only.
#[test]
fn an_import_or_a_deleted_namespace_decides_which_format_runs_3070() {
    for (source, line) in [
        (
            "# tcl-dialect: tcl8.4\n\
             namespace eval lib {proc format args {return U}; namespace export format}\n\
             namespace eval n {namespace import ::lib::format; puts [format %b 5]}\n\
             puts [catch {format %b 5} e]\n",
            3,
        ),
        (
            "# tcl-dialect: tcl8.4\nnamespace eval n {}\nproc ::n::format args {return local}\n\
             namespace eval n {puts [format %b 5]}\nnamespace delete n\n\
             namespace eval n {puts [catch {format %b 5} e]}\n",
            5,
        ),
    ] {
        assert_eq!(diagnostic_lines(source, "W138"), [line], "{source}");
    }
}

/// None of these is a command in a new tclsh 8.4 to 9.1, so the rename works.
#[test]
fn a_rename_onto_a_name_tclsh_does_not_hold_moves_the_procedure_3199() {
    for name in [
        "memory",
        "registry",
        "re_quote",
        "regex_quote",
        "filename",
        "http",
    ] {
        let called = format!("proc myx {{}} {{return ok}}\nrename myx {name}\nputs [{name}]\n");
        for code in ["E001", "E002"] {
            assert!(diagnostic_lines(&called, code).is_empty(), "{name} {code}");
        }
        let gone = format!("proc src {{}} {{}}\nrename src {name}\nsrc\n");
        assert_eq!(diagnostic_lines(&gone, "W123"), [2], "{name}");
    }
}

/// tclsh 8.4 to 9.1 run each call. The calls before a command goes away, in
/// another file or in a procedure that makes the command again, still count.
#[test]
fn calls_made_while_a_command_existed_keep_their_target_3100() {
    let mut lsp = Lsp::tcl();
    let (target, alias) = (unique_uri("tcl"), unique_uri("tcl"));
    lsp.open_ready(&target, "proc target_3100 {} {return T}\n");
    lsp.open_ready(
        &alias,
        "interp alias {} a {} target_3100\nputs [a]\nrename a {}\n",
    );
    let uses = locations(&lsp.references(&target, 0, 6, false));
    assert!(
        uses.iter()
            .any(|found| found.uri == alias && found.range["start"]["line"] == 1),
        "{uses:?}"
    );

    let again = "proc target {} {puts T}\n\
                 proc caller {} {interp alias {} a {} target; a}\n\
                 caller\nrename a {}\ncaller\n";
    let conditional = "proc target {} {puts T}\ninterp alias {} a {} target\n\
                       if {0} {interp alias {} a {}}\n::a\n";
    for directive in DIRECTIVES {
        assert_eq!(answers(again, directive, 1, 45).1, [0]);
        assert_eq!(
            diagnostic_lines(&format!("{directive}{conditional}"), "W123"),
            [] as [u64; 0]
        );
    }
}

/// tclsh 8.4 to 9.1 answer `invalid command name "saved"`: the import went
/// with its new name.
#[test]
fn a_renamed_import_ends_with_its_namespace_forget_3100() {
    let source = "namespace eval ::src {proc helper {} {}; namespace export helper}\n\
                  namespace eval ::dst {namespace import ::src::helper; rename helper saved; \
                  namespace forget ::src::helper; saved}\n";
    let saved = u32::try_from(source.lines().nth(1).unwrap().rfind("saved").unwrap()).unwrap();
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);
    let uses = locations(&lsp.references(&uri, 0, 29, false));
    assert!(
        uses.iter()
            .all(|found| found.range["start"]["character"] != saved),
        "{uses:?}"
    );
}

/// tclsh 8.4 and 8.5 print `lib` and `local`: neither call reaches the builtin
/// `format`, which knows no `%b` there.
#[test]
fn a_command_that_still_answers_is_not_checked_as_the_builtin_3101() {
    for source in [
        "namespace eval lib {proc format args {return lib}; namespace export *}\n\
         namespace eval n {proc format args {}; namespace import -force ::lib::format; \
         namespace forget ::lib::format; namespace import ::lib::format; puts [format %b 5]}\n",
        "namespace eval n {proc format args {return local}; namespace delete ::n; \
         puts [format %b 5]}\n",
    ] {
        let source = format!("# tcl-dialect: tcl8.4\n{source}");
        assert!(diagnostic_lines(&source, "W138").is_empty(), "{source}");
    }
}

/// `moved destroy` runs the object `::n::moved`, not the renamed procedure.
#[test]
fn an_object_answers_before_a_renamed_procedure_of_the_global_namespace_3101() {
    let source = "proc original {old} {}\nrename original moved\n\
                  namespace eval n {oo::object create moved; moved destroy}\n";
    for directive in DIRECTIVES {
        let (hover, lines) = answers(source, directive, 2, 45);
        assert!(!hover.contains("{old}"), "{hover}");
        assert!(lines.is_empty(), "{lines:?}");
    }
}
