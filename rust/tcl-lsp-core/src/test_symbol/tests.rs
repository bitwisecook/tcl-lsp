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

use super::{hover_text, test_name_at};
use crate::definition::CallResolution;
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_registry::CommandRegistry;

fn registry() -> &'static CommandRegistry {
    crate::registry_for_dialect_profile(crate::profile_for_dialect("tcl9.0"))
}

fn analyse(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl9.0").clone()
}

const SUITE: &str = "package require tcltest
namespace import ::tcltest::*
testConstraint net [expr {1}]
testConstraint slow 0
customMatch near nearly
test io-1.1 {reads a line} -constraints {net && !slow} -match near -body {
    if {[testConstraint net]} {set x 1}
} -result 1
test io-1.2 d {-constraints net -match glob -body {set x} -result *}
::tcltest::test io-1.3 d {net unix} {set x} 1
";

/// Line and column of the `nth` `word` in `source`, one character in.
fn at(source: &str, word: &str, nth: usize) -> (u32, u32) {
    let offset = source.match_indices(word).nth(nth).expect("the word").0;
    let before = &source[..offset];
    let line = before.matches('\n').count();
    let column = offset - before.rfind('\n').map_or(0, |at| at + 1);
    (
        u32::try_from(line).unwrap(),
        u32::try_from(column).unwrap() + 1,
    )
}

fn rename(source: &str, word: &str, nth: usize, new_name: &str) -> Result<String, String> {
    let (line, character) = at(source, word, nth);
    let analysis = analyse(source);
    let mut edits = crate::rename::rename_in_program(
        source,
        crate::profile_for_dialect("tcl9.0"),
        line,
        character,
        new_name,
        &analysis,
        CallResolution {
            registry: Some(registry()),
            program: None,
        },
    )
    .map_err(|refusal| refusal.reason)?;
    edits
        .sort_by_key(|edit| std::cmp::Reverse((edit.range.start_line, edit.range.start_character)));
    let mut lines: Vec<String> = source.split('\n').map(str::to_owned).collect();
    for edit in edits {
        let range = edit.range.start_character as usize..edit.range.end_character as usize;
        lines[edit.range.start_line as usize].replace_range(range, &edit.new_text);
    }
    Ok(lines.join("\n"))
}

#[test]
fn definition_and_references_find_every_form() {
    let analysis = analyse(SUITE);
    let profile = crate::profile_for_dialect("tcl9.0");
    for nth in 0..5 {
        let (line, character) = at(SUITE, "net", nth);
        let found = crate::definition::definition(SUITE, line, character, &analysis);
        assert_eq!(found.len(), 1, "{nth}");
        assert_eq!((found[0].start_line, found[0].start_character), (2, 15));
        let all = crate::references::references(SUITE, profile, line, character, &analysis, true);
        assert_eq!(all.len(), 5, "{nth}");
        let uses = crate::references::references(SUITE, profile, line, character, &analysis, false);
        assert_eq!(uses.len(), 4, "{nth}");
    }
    let (line, character) = at(SUITE, "near -body", 0);
    let found = crate::definition::definition(SUITE, line, character, &analysis);
    assert_eq!((found[0].start_line, found[0].start_character), (4, 12));
}

#[test]
fn a_rename_changes_every_form_and_nothing_else() {
    for nth in 0..5 {
        assert_eq!(
            rename(SUITE, "net", nth, "network.up"),
            Ok(SUITE
                .replace("net ", "network.up ")
                .replace("net]", "network.up]"))
        );
    }
    assert_eq!(
        rename(SUITE, "near", 0, "close-to"),
        Ok(SUITE.replace("near ", "close-to "))
    );
}

#[test]
fn a_test_is_renamed_alone() {
    let twice = "tcltest::test a-1.1 d {} {} {}\ntcltest::test a-1.1 d {} {} {}\n";
    assert_eq!(
        rename(twice, "a-1.1", 1, "a-1.2"),
        Ok("tcltest::test a-1.1 d {} {} {}\ntcltest::test a-1.2 d {} {} {}\n".to_owned())
    );
    let refused = rename(SUITE, "io-1.1", 0, "io-1.2").unwrap_err();
    assert!(refused.contains("a test `io-1.2` already"), "{refused}");
}

#[test]
fn a_rename_that_would_change_the_suite_is_refused() {
    for (word, nth, new_name, why) in [
        ("net", 0, "slow", "already"),
        ("net", 0, "unix", "already"),
        ("net", 0, "a-b", "can only have"),
        ("unix", 0, "posix", "the test package itself"),
        ("glob", 0, "shape", "the test package itself"),
        ("io-1.1", 0, "io 1", "need quoting"),
    ] {
        let refused = rename(SUITE, word, nth, new_name).unwrap_err();
        assert!(refused.contains(why), "{word} to {new_name}: {refused}");
    }
    let computed = "set c net\ntcltest::testConstraint $c 1\n\
                    tcltest::test a d -constraints net -body {}\n";
    let refused = rename(computed, "net", 1, "web").unwrap_err();
    assert!(refused.contains("does not spell it"), "{refused}");
    let undefined = "tcltest::test a d -constraints web -body {}\n";
    let refused = rename(undefined, "web", 0, "net").unwrap_err();
    assert!(refused.contains("is known to define"), "{refused}");
}

#[test]
fn a_rename_that_would_leave_a_place_behind_is_refused() {
    for place in [
        "variable testConstraints; set testConstraints(net) 1",
        "array set ::tcltest::testConstraints {net 1 web 0}",
        "tcltest::configure -verbose p -constraints {web net}",
        "exec tclsh all.tcl -constraints net",
        "foreach c {web net} {testConstraint $c 1}",
        "foreach c {web net} {test x$c d -constraints $c -body {}}",
        "foreach c {web net} {test x$c d $c {set x 1} 1}",
        "puts [catch {tcltest::test x-1.5 {old} net {work 5} w5} r]:$r",
        "puts [test x-[incr n] [join {a b}] {unix && !net} \\\"work 5\\\" {}]",
    ] {
        let source = format!("{SUITE}{place}\n");
        let refused = rename(&source, "net", 0, "network").unwrap_err();
        assert!(refused.contains("line 11 may name"), "{place}: {refused}");
        assert!(refused.contains(place), "{place}: {refused}");
    }
    for place in [
        "tcltest::configure -skip {chan-* io-1.1}",
        "tcltest::configure -match io-1.*",
        "::tcltest::skip io-1.1",
    ] {
        let source = format!("{SUITE}{place}\n");
        let refused = rename(&source, "io-1.1", 0, "io-2.1").unwrap_err();
        assert!(refused.contains("line 11 may name"), "{place}: {refused}");
    }
    let held = format!("{SUITE}set no io-1.1\nconfigure -skip $no\n");
    let refused = rename(&held, "io-1.1", 0, "io-2.1").unwrap_err();
    assert!(refused.contains("line 11 may name"), "{refused}");
    let other = format!("{SUITE}set no io-3*\nconfigure -skip $no\n");
    assert!(rename(&other, "io-1.1", 0, "io-2.1").is_ok());
    let wrapped = format!("{SUITE}proc t {{n m}} {{test $n d -match $m -body {{}}}}\nt a near\n");
    let refused = rename(&wrapped, "near", 0, "close").unwrap_err();
    assert!(refused.contains("line 12 may name"), "{refused}");
}

#[test]
fn an_element_of_the_constraint_array_is_the_constraint() {
    let source = "package require tcltest
namespace import ::tcltest::*
set ::tcltest::testConstraints(net) 1
if {[info exists ::tcltest::testConstraints(net)]} {puts $::tcltest::testConstraints(net)}
test a d -constraints net -body {set tcltest::testConstraints(net)}
namespace eval tcltest {puts net}
";
    let expected = source
        .replace("(net)", "(lan)")
        .replace("constraints net", "constraints lan");
    for nth in 0..5 {
        assert_eq!(rename(source, "net", nth, "lan").as_deref(), Ok(&*expected));
    }
    let analysis = analyse(source);
    let defined: Vec<bool> = analysis.test_names.iter().map(|n| n.defines).collect();
    assert_eq!(defined, [true, false, false, true, false, false]);
    // The array itself has to keep its name, and another one is no such array.
    let refused = rename(source, "testConstraints", 0, "mine").unwrap_err();
    assert!(
        refused.contains("reads the constraints from it"),
        "{refused}"
    );
    let other = "set ::mine::testConstraints(net) 1";
    assert!(analyse(other).test_names.is_empty());
}

#[test]
fn a_place_that_names_something_else_stops_no_rename() {
    for place in [
        "# set ::tcltest::testConstraints(net) 1",
        "set ::tcltest::testConstraints(network) 1",
        "tcltest::configure -constraints {web net.up}",
        "puts net",
        "foreach c {web} {testConstraint $c 1}",
        "tcltest::configure -skip net",
        "puts [test x-1 net {puts net} net]",
        "puts [test x-1 net unix {puts net} net]",
        "puts [test x-1 net; puts net; puts net]",
    ] {
        let source = format!("{SUITE}{place}\n");
        let renamed = rename(&source, "net", 0, "lan").expect(place);
        assert!(renamed.contains("testConstraint lan"), "{place}");
        assert!(renamed.ends_with(&format!("{place}\n")), "{place}");
    }
    // The patterns take the test under both names, or under neither.
    for place in [
        "tcltest::configure -match io-*",
        "tcltest::configure -skip chan-*",
    ] {
        let source = format!("{SUITE}{place}\n");
        assert!(rename(&source, "io-1.1", 0, "io-2.1").is_ok(), "{place}");
    }
}

#[test]
fn prepare_and_highlights_use_the_name_alone() {
    let analysis = analyse(SUITE);
    let (line, character) = at(SUITE, "io-1.2", 0);
    let prepared =
        crate::rename::prepare_rename(SUITE, line, character, &analysis).expect("a name");
    assert_eq!(prepared.placeholder, "io-1.2");
    let (line, character) = at(SUITE, "net", 1);
    let marks = crate::references::document_highlights(
        SUITE,
        crate::profile_for_dialect("tcl9.0"),
        line,
        character,
        &analysis,
    );
    assert_eq!(marks.len(), 5);
}

#[test]
fn hover_says_where_a_name_comes_from() {
    let analysis = analyse(SUITE);
    let text = |word: &str, nth: usize| {
        let offset = SUITE.match_indices(word).nth(nth).expect("the word").0;
        let name = test_name_at(&analysis, u32::try_from(offset).unwrap()).expect("a name");
        hover_text(SUITE, &analysis, Some(registry()), name, &[])
    };
    let net = text("net", 1).expect("a definition");
    assert!(net.contains("testConstraint net [expr {1}]"), "{net}");
    assert!(net.contains("4 uses in this file"), "{net}");
    let unix = text("unix", 0).expect("tcltest's own");
    assert!(unix.contains("Defined by the test package"), "{unix}");
    let first = text("io-1.1", 0).expect("a test");
    assert!(first.contains("reads a line"), "{first}");
    assert!(first.contains("`net`, `slow`"), "{first}");
}

/// The labels offered at `|` in `typed`, after [`SUITE`].
fn offered(typed: &str) -> Vec<String> {
    let source = format!("{SUITE}{typed}");
    let offset = source.find('|').expect("a cursor");
    let line = source[..offset].matches('\n').count();
    let column = offset - source[..offset].rfind('\n').map_or(0, |at| at + 1);
    let source = source.replacen('|', "", 1);
    crate::completion::completions(
        &source,
        u32::try_from(line).unwrap(),
        u32::try_from(column).unwrap(),
        &analyse(&source),
        Some(registry()),
        None,
        crate::profile_for_dialect("tcl9.0"),
    )
    .into_iter()
    .map(|item| item.label)
    .collect()
}

#[test]
fn completion_offers_the_names_that_fit() {
    for typed in [
        "test a d -constraints ne|",
        "test a d -constraints {unix ne|} -body {}",
        "test a d -constraints {!ne|",
        "::tcltest::test a d {-constraints ne|}",
        "test a d {\n    -constraints {unix ne|}\n    -body {}\n}",
        "test a d {ne|} {set x} 1",
        "if {[testConstraint ne|]} {}",
    ] {
        assert_eq!(offered(typed), ["net"], "{typed}");
    }
    let all = offered("test a d -constraints |");
    for name in ["net", "slow", "unix", "notRoot"] {
        assert!(all.iter().any(|label| label == name), "{name}: {all:?}");
    }
    let modes = offered("test a d -match |");
    for name in ["near", "exact", "glob", "regexp"] {
        assert!(modes.iter().any(|label| label == name), "{name}: {modes:?}");
    }
    assert!(!modes.iter().any(|label| label == "net"));
}

#[test]
fn completion_elsewhere_in_a_test_is_what_it_was() {
    for typed in [
        "test a d -body {ne|}",
        "test a d -constraints {[ne|]}",
        "test a d -result ne|",
        "# test a d -constraints ne|",
    ] {
        assert!(!offered(typed).contains(&"net".to_owned()), "{typed}");
    }
}
