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

//! Moved from `tcl-compiler/src/var_refs.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::BTreeSet;
use tcl_binding::var_refs::*;
use tcl_lexer::LexerConfig;
use tcl_registry::{ArgRole, CommandRegistry};

fn default_registry() -> CommandRegistry {
    CommandRegistry::build_default()
}

#[test]
fn a_braced_variable_name_does_not_substitute_its_index_text() {
    crate::install_surfaces();
    let registry = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    assert_eq!(
        scanner.scan_word("${a($k)}", registry.facts()),
        BTreeSet::from(["a".to_owned()])
    );
}

#[test]
fn a_source_replacement_does_not_inherit_builtin_variable_read_roles() {
    crate::install_surfaces();
    let source = "proc set {args} {return LITERAL}\nset k\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        analysis.body_lexer_config.unwrap(),
    )
    .pop()
    .unwrap();
    assert_eq!(
        original_variable_name_role_words(source, &analysis, &command),
        [] as [tcl_binding::var_refs::NameRoleWord; 0]
    );
}

#[test]
fn cache_eviction() {
    crate::install_surfaces();
    // The cache is transparent: an evicted word scans to the same result.
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::with_cache_size(VarScanOptions::default(), 2);
    let first = scanner.scan_word("$a", reg.facts());
    scanner.scan_word("$b", reg.facts());
    scanner.scan_word("$c", reg.facts()); // evicts $a
    assert_eq!(scanner.scan_word("$a", reg.facts()), first);
}

#[test]
fn cache_works() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars1 = scanner.scan_word("$cached_var", reg.facts());
    let vars2 = scanner.scan_word("$cached_var", reg.facts());
    assert_eq!(vars1, vars2);
}

#[test]
fn clear_cache() {
    crate::install_surfaces();
    // Clearing the cache does not change what a word scans to.
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let before = scanner.scan_word("$x", reg.facts());
    scanner.clear_cache();
    assert_eq!(scanner.scan_word("$x", reg.facts()), before);
}

#[test]
fn empty_input() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_word("", reg.facts());
    assert_eq!(vars.len(), 0);
}

#[test]
fn index_words_do_not_infer_receiver_roles_from_a_written_head() {
    crate::install_surfaces();
    let registry = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions {
        include_var_read_roles: true,
        ..VarScanOptions::default()
    });
    assert_eq!(
        scanner.scan_word("$a([set k])", registry.facts()),
        BTreeSet::from(["a".to_owned()])
    );
}

#[test]
fn lexical_and_standalone_role_results_have_distinct_cache_entries() {
    crate::install_surfaces();
    let registry = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    assert_eq!(
        scanner.scan_standalone_word("[set {}]", registry.facts()),
        BTreeSet::from([String::new()])
    );
    assert!(
        scanner
            .scan_lexical_word("[set {}]", registry.facts())
            .is_empty()
    );
    assert_eq!(
        scanner.scan_standalone_word("[set {}]", registry.facts()),
        BTreeSet::from([String::new()])
    );
}

#[test]
fn no_vars() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_word("hello world", reg.facts());
    assert_eq!(vars.len(), 0);
}

#[test]
fn original_array_index_components_include_nested_variable_reads() {
    crate::install_surfaces();
    let registry = default_registry();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let mut scanner = VarReferenceScanner::with_config(
            VarScanOptions::default(),
            LexerConfig::for_dialect(dialect),
        );
        assert_eq!(
            scanner.scan_word("$a($b($k))", registry.facts()),
            BTreeSet::from(["a".to_owned(), "b".to_owned(), "k".to_owned()])
        );
        assert_eq!(
            scanner.scan_word("$a([pick $k])", registry.facts()),
            BTreeSet::from(["a".to_owned(), "k".to_owned()])
        );
    }
}

#[test]
fn original_empty_variable_names_remain_present_reads() {
    crate::install_surfaces();
    let registry = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    assert_eq!(
        scanner.scan_word("${}", registry.facts()),
        BTreeSet::from([String::new()])
    );
    assert!(scanner.scan_word("literal", registry.facts()).is_empty());
}

#[test]
fn scan_array_var() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_word("$arr(idx)", reg.facts());
    assert!(vars.contains("arr"), "should find array base name");
}

#[test]
fn scan_braced_var() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_word("${name}", reg.facts());
    assert!(vars.contains("name"), "should find ${{name}}");
}

#[test]
fn scan_multiple_vars() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    // Use unbraced expression so $a and $b are tokenised as VAR.
    let vars = scanner.scan_script("set result [expr $a + $b]", reg.facts());
    assert!(vars.contains("a"), "should find $a; got {vars:?}");
    assert!(vars.contains("b"), "should find $b; got {vars:?}");
}

#[test]
fn scan_no_recurse() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions {
        include_var_read_roles: false,
        recurse_cmd_substitutions: false,
        include_reads_before_write: false,
        element_qualified: false,
    });
    // With recursion off, $inner inside [cmd $inner] should NOT be found.
    let vars = scanner.scan_word("[set x $inner]", reg.facts());
    assert!(
        !vars.contains("inner"),
        "should not recurse into cmd substitution"
    );
}

#[test]
fn scan_script_keeps_brace_quoting_in_a_genuine_script_body_issue_1024() {
    crate::install_surfaces();
    // TN twin of `scan_word_finds_a_var_inside_braces_within_a_value_body`
    // — same `{$x}` text, opposite answer, because a *script* body is
    // ordinary Tcl: its `{…}` is real brace-quoting, not literal text
    // that survived from an enclosing quoted word. tclsh8.6/9.0: `set x
    // GLOBALX; eval {set literal {$x}}; puts [set literal]` prints `$x`
    // — unsubstituted.
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_script("set literal {$x}", reg.facts());
    assert!(
        !vars.contains("x"),
        "a script body's brace-quoted {{$x}} must stay literal; got {vars:?}"
    );
}

#[test]
fn scan_script_still_finds_a_bare_substitution_in_a_script_body_issue_1024() {
    crate::install_surfaces();
    // TP guard for the same fix: dropping quoted-body mode must not
    // stop `scan_script` seeing ordinary substitutions.
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_script("set copy $x\nputs [foo $y]", reg.facts());
    assert!(vars.contains("x"), "should find bare $x; got {vars:?}");
    assert!(
        vars.contains("y"),
        "should recurse into [foo $y]; got {vars:?}"
    );
}

#[test]
fn scan_simple_var() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_word("$x", reg.facts());
    assert!(vars.contains("x"), "should find $x; got {vars:?}");
}

#[test]
fn scan_with_recurse() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions {
        include_var_read_roles: false,
        recurse_cmd_substitutions: true,
        include_reads_before_write: false,
        element_qualified: false,
    });
    let vars = scanner.scan_word("[set x $inner]", reg.facts());
    assert!(
        vars.contains("inner"),
        "should recurse into cmd substitution"
    );
}

#[test]
fn scan_word_and_scan_script_cache_the_same_text_separately_issue_1024() {
    crate::install_surfaces();
    // The LRU key must carry the mode: the same source text has two
    // legitimate answers, and whichever ran first must not poison the
    // other.
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let as_word = scanner.scan_word("set literal {$x}", reg.facts());
    let as_script = scanner.scan_script("set literal {$x}", reg.facts());
    assert!(
        as_word.contains("x"),
        "value-body mode substitutes {{$x}}; got {as_word:?}"
    );
    assert!(
        !as_script.contains("x"),
        "script mode must not inherit the cached value-body answer; got {as_script:?}"
    );
    // And the reverse order, on a fresh scanner.
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let as_script = scanner.scan_script("set literal {$x}", reg.facts());
    let as_word = scanner.scan_word("set literal {$x}", reg.facts());
    assert!(!as_script.contains("x"), "got {as_script:?}");
    assert!(as_word.contains("x"), "got {as_word:?}");
}

#[test]
fn scan_word_finds_a_var_inside_braces_within_a_value_body() {
    crate::install_surfaces();
    // TP — the core case: `{$a}` survived from a double-quoted
    // source word, so `a` must be found, not swallowed as a
    // non-substituting brace-quoted word.
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_word("prefix {$a} suffix $b $c", reg.facts());
    assert!(
        vars.contains("a"),
        "should find $a inside {{$a}}; got {vars:?}"
    );
    assert!(
        vars.contains("b"),
        "should still find bare $b; got {vars:?}"
    );
    assert!(
        vars.contains("c"),
        "should still find bare $c; got {vars:?}"
    );
}

#[test]
fn scan_word_keeps_brace_quoting_inside_a_nested_command_substitutions_own_words() {
    crate::install_surfaces();
    // TN — a nested `[…]` substitution's own content is a fresh Tcl
    // command: full word-splitting/brace-quoting rules apply there,
    // same as any top-level command (tclsh9.0/8.6-verified: `proc foo {a
    // b} {return "a=$a b=$b"}; puts [foo {$bar} world]` prints `a=$bar
    // b=world` — `{$bar}` is a literal, non-substituting argument, so
    // `bar` itself is never read).
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_word("[foo {$bar} baz]", reg.facts());
    assert!(
        !vars.contains("bar"),
        "a nested command's own {{$bar}} argument must stay literal; got {vars:?}"
    );
}

#[test]
fn scan_word_still_recurses_a_nested_command_substitution_inside_a_value_body() {
    crate::install_surfaces();
    // A genuine `[…]` substitution embedded in a value body still
    // recurses (tclsh9.0/8.6-verified: `set x 1; set s "pre [bar $x]
    // post"` reads `x`).
    let reg = default_registry();
    let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
    let vars = scanner.scan_word("pre [bar $x] post", reg.facts());
    assert!(
        vars.contains("x"),
        "should recurse into the nested [bar $x]; got {vars:?}"
    );
}

#[test]
fn source_name_roles_preserve_literal_sigils_and_empty_names() {
    crate::install_surfaces();
    let source = "set {$n} VALUE\nset {$n}\nset {} EMPTY\nset {}\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        analysis.body_lexer_config.unwrap(),
    );
    let named = original_variable_name_role_words(source, &analysis, &commands[1]);
    assert!(named.iter().any(|word| word.role == ArgRole::VarRead
        && word.word == "$n"
        && word.base_name() == "$n"));
    let empty = original_variable_name_role_words(source, &analysis, &commands[3]);
    assert!(
        empty
            .iter()
            .any(|word| word.role == ArgRole::VarRead && word.word.is_empty())
    );
    assert_eq!(
        original_variable_name_role_words("set changed VALUE\n", &analysis, &commands[1]),
        [] as [tcl_binding::var_refs::NameRoleWord; 0]
    );
}
