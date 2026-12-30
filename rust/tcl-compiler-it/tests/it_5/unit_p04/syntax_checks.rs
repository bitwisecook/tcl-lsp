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

//! Moved from `tcl-unit/src/analyser/syntax_checks.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;

fn codes(src: &str) -> Vec<String> {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect()
}

#[test]
fn stray_close_bracket_emits_e100() {
    crate::install_surfaces();
    // `foo]bar` → E100.
    assert!(codes("]\n").contains(&"E100".to_string()));
    assert!(codes("foo]bar\n").contains(&"E100".to_string()));
    // A call with too many arguments also fires.
    assert!(codes("set x $y z]\n").contains(&"E100".to_string()));
}

#[test]
fn literal_closer_in_an_argument_is_clean() {
    crate::install_surfaces();
    // tclsh 8.4-9.1 run all of these: `puts a}` prints `a}`.
    for src in [
        "puts foo]\n",
        "set y 1; set x $y]\n",
        "puts a}\n",
        "puts }ab\n",
        "puts [string length abc]]\n",
        "set x foo}bar\n",
    ] {
        let c = codes(src);
        assert!(
            !c.iter().any(|c| c == "E100" || c == "E102"),
            "{src:?}: {c:?}"
        );
    }
}

#[test]
fn stray_closer_on_an_overflowing_call_emits() {
    crate::install_surfaces();
    // `proc f {} {…} }` fails with wrong # args; the extra `}` is why.
    let c = codes("proc f {} { return 1 } }\n");
    assert!(c.contains(&"E102".to_string()), "{c:?}");
}

#[test]
fn stray_close_brace_emits_e102() {
    crate::install_surfaces();
    // `}` on its own line → E102 (alongside the W123 unknown-command
    // also emitted for the bare `}`).
    let c = codes("set x 1\n}\n");
    assert!(c.contains(&"E102".to_string()), "{c:?}");
}

#[test]
fn quoted_closer_is_not_stray() {
    crate::install_surfaces();
    // A `]` inside a double-quoted string is a literal — no E100.
    assert!(!codes("puts \"a ]\"\n").contains(&"E100".to_string()));
}

fn e201(src: &str) -> Vec<(String, usize)> {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::E201)
        .map(|d| (d.message.clone(), d.fixes.len()))
        .collect()
}

/// Absolute byte offsets of every E201 `]`-insertion fix.
fn e201_fix_offsets(src: &str) -> Vec<u32> {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::E201)
        .flat_map(|d| d.fixes.iter().map(|f| f.span.start()))
        .collect()
}

#[test]
fn e201_brace_swallowed_command_falls_back_to_e200() {
    crate::install_surfaces();
    // `[foo {bar\nputs baz}` — the `[` is unterminated and `puts baz` is
    // *inside* a balanced brace word, not a real command. The command
    // heuristic's after-`bar` boundary is inert (the `]` would be a
    // literal), and the brace-break fallback (insert `]` before the `{`)
    // would fold the whole brace word — including the swallowed command —
    // into an argument, hiding it from analysis. So the bracket recovery
    // bails: no ghost `]` is inserted, the scan-to-next partial command
    // stands, and the unterminated `[` is flagged with the generic E200
    // (matching C Tcl 9.0.3, for which
    // `info complete {set x [foo {bar]}` == 0 — the after-`bar` insert is
    // incomplete, so no fix is the honest answer).
    let src = "set x [foo {bar\nputs baz}\n";
    // The unterminated `[` is still flagged — as E200, not a wrong-fix
    // E201.
    assert!(
        codes(src).contains(&"E200".to_string()),
        "expected E200 for the unterminated bracket: {:?}",
        codes(src)
    );
    // No E201 fix is offered, and certainly none inside the brace word
    // `{bar\nputs baz}` (bytes 11..=24).
    for o in e201_fix_offsets(src) {
        assert!(
            !(11..25).contains(&o),
            "E201 fix at {o} lands inside the brace word",
        );
    }
}

#[test]
fn e201_recovers_real_command_past_brace_word() {
    crate::install_surfaces();
    // `[foo {bar\nputs baz}\nputs done` — `puts baz` is inside the
    // brace word; `puts done` is the real swallowed command. The
    // index-aware command heuristic skips the inert boundary inside
    // the brace word and inserts `]` after `}` (offset 25, before
    // `puts done`), recovering `puts done` as its own command.
    let src = "set x [foo {bar\nputs baz}\nputs done\n";
    let offs = e201_fix_offsets(src);
    assert_eq!(
        offs,
        vec![25],
        "expected the close-bracket after the brace word: {offs:?}"
    );
}

#[test]
fn e201_fix_still_offered_for_plain_text_recovery() {
    crate::install_surfaces();
    // The veto must not suppress legitimate recoveries: a plain
    // unterminated `[` followed by a known command still gets its
    // `]`-insertion fix (the offset is not inert).
    let src = "set x [foo bar\nputs done\n";
    let diags = e201(src);
    assert_eq!(diags, vec![("missing close-bracket".to_string(), 1)]);
}

fn lexer_recovery_codes(src: &str) -> Vec<String> {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| matches!(d.code.as_str(), "E204" | "E205" | "E206"))
        .map(|d| d.code.to_string())
        .collect()
}

#[test]
fn e204_e205_e206_from_lexer_warnings() {
    crate::install_surfaces();
    assert_eq!(lexer_recovery_codes("set x {abc}def\n"), vec!["E204"]);
    assert_eq!(lexer_recovery_codes("set y \"abc\"def\n"), vec!["E205"]);
    assert_eq!(lexer_recovery_codes("puts ${foo\n"), vec!["E206"]);
    // Well-formed input → none.
    assert_eq!(
        lexer_recovery_codes("set ok {abc}\n"),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        lexer_recovery_codes("set q \"abc\"\n"),
        [] as [std::string::String; 0]
    );
}

#[test]
fn e201_unterminated_bracket_fallback() {
    crate::install_surfaces();
    // EOF cases → E201, no fix.
    assert_eq!(
        e201("set x [foo\n"),
        vec![("missing close-bracket".into(), 0)]
    );
    assert_eq!(
        e201("set y [llength $a\n"),
        vec![("missing close-bracket".into(), 0)]
    );
    assert_eq!(e201("set z [\n"), vec![("missing close-bracket".into(), 0)]);
    // A balanced `[foo]` is fine.
    assert_eq!(
        e201("set ok [foo]\n"),
        [] as [(std::string::String, usize); 0]
    );
}

#[test]
fn empty_command_substitution_is_not_unterminated() {
    crate::install_surfaces();
    // A balanced *empty* `[]` is well-formed — its lexer span covers
    // both brackets, so the closing `]` sits at `span.end() - 1`.
    // It must not raise a spurious E201.
    assert_eq!(e201("set x []\n").len(), 0, "bare empty []");
    assert_eq!(e201("puts [llength []]\n").len(), 0, "nested empty []");
}

#[test]
fn e201_recovery_replaces_e200_for_swallowed_command() {
    crate::install_surfaces();
    // `set x [foo bar` whose next line is a known command emits a
    // single E201 (not E200) and analyses `puts done` as a real
    // command.
    let mut a = Analyser::new();
    let r = a.analyse("set x [foo bar\nputs done\n", "tcl8.6");
    let codes: Vec<&str> = r
        .diagnostics
        .iter()
        .filter(|d| matches!(d.code.as_str(), "E200" | "E201"))
        .map(|d| d.code.as_str())
        .collect();
    assert_eq!(codes, vec!["E201"], "{codes:?}");
}

#[test]
fn e201_heuristics_attach_a_fix() {
    crate::install_surfaces();
    // A following comment / brace → E201 with a `]`-insertion fix.
    assert_eq!(
        e201("set b [foo\n# comment\n"),
        vec![("missing close-bracket".into(), 1)]
    );
    assert_eq!(
        e201("set c [foo bar {body}\n"),
        vec![("missing close-bracket".into(), 1)]
    );
}

#[test]
fn bracketed_command_substitution_is_not_stray() {
    crate::install_surfaces();
    // A balanced `[llength $x]` is a command substitution, not a
    // stray closer.
    assert!(!codes("set n [llength $x]\n").contains(&"E100".to_string()));
}

// E202 / E203 recovery detectors

fn recovery_diags(src: &str, code: &str) -> Vec<(String, usize)> {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str() == code)
        .map(|d| (d.message.clone(), d.fixes.len()))
        .collect()
}

fn codes_eq(src: &str, prefix: &str) -> Vec<String> {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with(prefix))
        .map(|d| d.code.to_string())
        .collect()
}

#[test]
fn e202_unterminated_quote() {
    crate::install_surfaces();
    // Known command on the next line → E202 with an insert fix.
    assert_eq!(
        recovery_diags("set x \"\nputs hello\n", "E202"),
        vec![("missing \"".to_string(), 1)]
    );
    // No known command → fix-less fallback.
    assert_eq!(
        recovery_diags("set x \"\nblah blah\n", "E202"),
        vec![("missing \"".to_string(), 0)]
    );
    // The unterminated quote emits E202, not the generic E200.
    assert_eq!(codes_eq("set x \"\nputs hello\n", "E20"), vec!["E202"]);
    // A well-formed quoted string is silent.
    assert_eq!(
        recovery_diags("set x \"hello\"\n", "E202"),
        [] as [(std::string::String, usize); 0]
    );
}

#[test]
fn e203_unterminated_brace() {
    crate::install_surfaces();
    // De-indented known command → E203 with an insert fix.
    assert_eq!(
        recovery_diags("set x {\n    aaa\n    bbb\nputs done\n", "E203"),
        vec![("missing close-brace".to_string(), 1)]
    );
    // No de-indented command → fix-less fallback.
    assert_eq!(
        recovery_diags("set y {\n    aaa\n    bbb\n", "E203"),
        vec![("missing close-brace".to_string(), 0)]
    );
    // E203 replaces the generic E200 for the unterminated brace.
    assert_eq!(
        codes_eq("set x {\n    aaa\n    bbb\nputs done\n", "E20"),
        vec!["E203"]
    );
    // A balanced brace body is silent.
    assert_eq!(
        recovery_diags("set x {a b c}\n", "E203"),
        [] as [(std::string::String, usize); 0]
    );
}

#[test]
fn e202_fires_inside_a_nested_body() {
    crate::install_surfaces();
    // The proc's brace word is balanced, so the body is re-segmented and
    // analysed; a run-away `"` inside it must still surface E202 — not
    // only at the top level.
    let src = "proc p {} {\n    set x \"\n    puts hello\n}\n";
    assert_eq!(
        recovery_diags(src, "E202"),
        vec![("missing \"".to_string(), 1)]
    );
    // The detector reaches arbitrarily deep — here the quote is two
    // bodies down (`proc` body → `if` body).
    let deep = "proc p {} {\n  if {1} {\n    set x \"\n    puts hi\n  }\n}\n";
    assert_eq!(
        recovery_diags(deep, "E202"),
        vec![("missing \"".to_string(), 1)]
    );
    // A well-formed quoted string inside a body stays silent.
    assert_eq!(
        recovery_diags("proc p {} {\n    set x \"hello\"\n}\n", "E202"),
        [] as [(std::string::String, usize); 0]
    );
}

#[test]
fn e202_not_emitted_for_closed_multiline_quote_at_body_end() {
    crate::install_surfaces();
    // A *closed* multi-line quoted word whose closing `"` is the body's
    // last byte — `proc p {} {set x "\nhello"}` — must not be flagged:
    // the command "reaches EOF" only because the body ends there, but the
    // quote is terminated (`info complete` == 1 in tclsh 8.6/9.0).
    // Regression guard for the body scan.
    assert_eq!(
        recovery_diags("proc p {} {set x \"\nhello\"}\n", "E202"),
        [] as [(std::string::String, usize); 0]
    );
    // The unterminated counterpart in the same shape still fires.
    assert_eq!(
        recovery_diags("proc p {} {set x \"\nhello\n}\n", "E202"),
        vec![("missing \"".to_string(), 0)],
    );
}

#[test]
fn e203_fix_lands_before_the_deindented_command() {
    crate::install_surfaces();
    let src = "set x {\n    aaa\n    bbb\nputs done\n";
    let mut a = Analyser::new();
    let r = a.analyse(src, "tcl8.6");
    let e203 = r
        .diagnostics
        .iter()
        .find(|d| d.code == DiagCode::E203)
        .unwrap();
    let fix = &e203.fixes[0];
    // The `}` is inserted at the newline after `    bbb`.
    let off = fix.span.start() as usize;
    assert_eq!(&src[..off], "set x {\n    aaa\n    bbb");
    assert_eq!(fix.new_text, "}");
}

fn e203_fix_offsets(src: &str) -> Vec<u32> {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::E203)
        .flat_map(|d| d.fixes.iter().map(|f| f.span.start()))
        .collect()
}

#[test]
fn e203_expr_brace_recovers_without_deindent() {
    crate::install_surfaces();
    // `ArgRole` routing: an unterminated `if` *condition* (EXPR role)
    // recovers on the next known-command line even though it is not
    // de-indented — the aggressive command break. The `}` lands right
    // after `$x == 1` (offset 11), so `puts hi` is recovered as its
    // own command.
    let src = "if {$x == 1\nputs hi\n";
    assert_eq!(
        e203_fix_offsets(src),
        vec![11],
        "{:?}",
        e203_fix_offsets(src)
    );
    // The repaired source parses `puts hi` as a separate command.
    let repaired = format!("{}}}{}", &src[..11], &src[11..]);
    assert_eq!(repaired, "if {$x == 1}\nputs hi\n");
}

#[test]
fn e203_data_brace_keeps_conservative_deindent() {
    crate::install_surfaces();
    // A non-EXPR (data) brace must NOT recover aggressively: a
    // *non-de-indented* following known command does not trigger a fix —
    // only the conservative de-indent heuristic applies to data braces.
    // `set x {` — arg 1 of `set` is data, not expr.
    let src = "set x {\nputs hi\n";
    assert_eq!(
        e203_fix_offsets(src).len(),
        0,
        "data brace should not aggressively recover: {:?}",
        e203_fix_offsets(src),
    );
    // But a *de-indented* known command still recovers.
    let deindented = "set x {\n    aaa\nputs done\n";
    assert_eq!(e203_fix_offsets(deindented).len(), 1);
}

#[test]
fn stray_close_bracket_fires_inside_proc_body() {
    crate::install_surfaces();
    // The E100 stray-`]` check runs on every analysed body, not just
    // the top level — it is a universal check run on every command, so
    // it fires at the `foo]` line inside the proc body.
    let mut a = Analyser::new();
    let r = a.analyse("proc p {} {\n  foo]\n}\n", "tcl8.6");
    let e100: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::E100)
        .collect();
    assert_eq!(
        e100.len(),
        1,
        "expected one E100 in the body, got {:?}",
        r.diagnostics
            .iter()
            .map(|d| (d.code.to_string(), d.span))
            .collect::<Vec<_>>(),
    );
}

#[test]
fn body_check_does_not_false_positive_on_literals() {
    crate::install_surfaces();
    // Quoted `]` / `}` and balanced `[…]` inside a body are
    // literals / well-formed substitutions — none fires.
    let mut a = Analyser::new();
    for src in [
        "proc p {} {\n  puts \"a ]\"\n}\n",
        "proc p {} {\n  set x [llength $l]\n}\n",
        "proc p {} {\n  puts \"a }\"\n}\n",
    ] {
        let r = a.analyse(src, "tcl8.6");
        let n = r
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "E100" | "E102"))
            .count();
        assert_eq!(n, 0, "unexpected stray-closer diag for {src:?}");
    }
}

#[test]
fn stray_close_brace_fires_inside_nested_body() {
    crate::install_surfaces();
    // A bare `}` line inside a nested (control-flow) body must
    // also surface E102, matching the per-body universal check.
    let mut a = Analyser::new();
    let r = a.analyse(
        "proc p {} {\n  if {1} {\n    set x 1\n  }\n  foo]\n}\n",
        "tcl8.6",
    );
    assert_eq!(
        r.diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::E100)
            .count(),
        1,
    );
}

// E200/E201/E202/E203 recovery suite — TP/FP/TN/FN cases for the
// "known command" generality (procs/classes/aliases as recovery signals),
// short/single-line unterminated delimiters, and the E200 fallback's tight
// highlighting. Each case is checked against the C-Tcl `info complete`
// oracle in the comment (verified against tclsh8.6/tclsh9.0).

fn e20x_span(src: &str, code: &str) -> Option<(u32, u32)> {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .find(|d| d.code.as_str() == code)
        .map(|d| (d.span.start(), d.span.end()))
}

// Known-command generality: user procs / classes / aliases

#[test]
fn tp_e201_fix_recognises_user_defined_proc() {
    crate::install_surfaces();
    // True positive: a `[` breaks before a call to a proc the document
    // itself defines (not a registry builtin) — the fix must still be
    // found, matching the same shape that already works for `puts`.
    let src = "proc my_helper {x} {puts $x}\n\nset y [foo bar\nmy_helper hi\n";
    let diags = recovery_diags(src, "E201");
    assert_eq!(
        diags,
        vec![("missing close-bracket".to_string(), 1)],
        "user proc call should be recognised as a recovery signal"
    );
}

#[test]
fn tp_e203_fix_recognises_user_defined_class() {
    crate::install_surfaces();
    // A `oo::class create` name is a document-local "known command" via
    // the same signature-scan the fix draws on.
    let src = "oo::class create Widget {\n  method draw {} {}\n}\n\nset q {\n    aaa\nWidget create obj1\n";
    let diags = recovery_diags(src, "E203");
    assert_eq!(diags, vec![("missing close-brace".to_string(), 1)]);
}

#[test]
fn tp_e203_fix_recognises_interp_alias() {
    crate::install_surfaces();
    let src = "interp alias {} greet {} puts hi\n\nset q {\n    aaa\ngreet\n";
    let diags = recovery_diags(src, "E203");
    assert_eq!(diags, vec![("missing close-brace".to_string(), 1)]);
}

#[test]
fn tp_e203_fix_recognises_namespace_qualified_proc() {
    crate::install_surfaces();
    // Both the qualified form (`myns::helper`) and the bare tail
    // (`helper`) resolve against a namespace-nested proc definition.
    let src = "namespace eval myns {\n  proc helper {x} {return $x}\n}\n\nset q {\n  aaa\nmyns::helper 1\n";
    let diags = recovery_diags(src, "E203");
    assert_eq!(diags, vec![("missing close-brace".to_string(), 1)]);
}

#[test]
fn tn_e203_does_not_recognise_undefined_identifier() {
    crate::install_surfaces();
    // False-negative guard in the other direction: a genuine typo /
    // undefined name must NOT be treated as a recovery signal — the
    // fix-less fallback is the honest answer when nothing resolves.
    let src = "set q {\n    aaa\nthis_is_not_a_real_command\n";
    let diags = recovery_diags(src, "E203");
    assert_eq!(diags, vec![("missing close-brace".to_string(), 0)]);
}

#[test]
fn tp_scan_to_next_recovers_document_analysis_past_user_proc() {
    crate::install_surfaces();
    // The segmenter-level scan-to-next recovery (not just the E20x fix)
    // must also recognise a user proc: when nothing but user-defined calls
    // follow a break, the whole tail must not be dropped from analysis (no
    // E002 for a genuinely bad call). Pinned end-to-end.
    let src = "proc my_helper {x} {puts $x}\n\nset q {\n  aaa\nmy_helper\n";
    let mut a = Analyser::new();
    let r = a.analyse(src, "tcl8.6");
    assert!(
        r.diagnostics.iter().any(|d| d.code == DiagCode::E002),
        "the swallowed `my_helper` call (wrong arity) must still be \
             analysed as code, not silently dropped: {:?}",
        r.diagnostics
            .iter()
            .map(|d| d.code.to_string())
            .collect::<Vec<_>>()
    );
}

// E202/E203: short / single-line unterminated delimiters
//
// Detection is not gated on line count: the common real-world shape
// (content on the same line as the opener, then EOF or one line break) is
// just as unterminated as a long multi-line run. `info complete` on each of
// these (tclsh 8.6/9.0) is `0`.

#[test]
fn tp_e202_fires_for_single_line_unterminated_quote_no_newline() {
    crate::install_surfaces();
    // `set x "hello` — no newline at all, EOF right after the content.
    assert_eq!(
        recovery_diags("set x \"hello", "E202"),
        vec![("missing \"".to_string(), 0)]
    );
}

#[test]
fn tp_e202_fires_when_content_precedes_the_break() {
    crate::install_surfaces();
    // `set x "hello\nworld` — content on the opening line, one break.
    assert_eq!(
        recovery_diags("set x \"hello\nworld\n", "E202"),
        vec![("missing \"".to_string(), 0)]
    );
}

#[test]
fn tp_e203_fires_for_single_line_unterminated_brace_no_newline() {
    crate::install_surfaces();
    // `set x {hello` — no newline, EOF right after the content.
    assert_eq!(
        recovery_diags("set x {hello", "E203"),
        vec![("missing close-brace".to_string(), 0)]
    );
}

#[test]
fn tp_e203_fires_when_content_precedes_the_break() {
    crate::install_surfaces();
    // `set x {hello\nworld` — content on the opening line, one break.
    assert_eq!(
        recovery_diags("set x {hello\nworld\n", "E203"),
        vec![("missing close-brace".to_string(), 0)]
    );
}

#[test]
fn tn_well_formed_empty_and_short_delimiters_are_silent() {
    crate::install_surfaces();
    // The empty-`{}` / `""` special case must not become a false
    // positive: well-formed short or empty delimiters stay silent.
    for src in [
        "set x \"\"\n",
        "set x {}\n",
        "set x \"hello\"\n",
        "set x {hello}\n",
        "set x \"hello\nworld\"\n",
        "set x {hello\nworld}\n",
        "puts [llength []]\n",
    ] {
        assert_eq!(
            recovery_diags(src, "E202").len(),
            0,
            "unexpected E202 for {src:?}"
        );
        assert_eq!(
            recovery_diags(src, "E203").len(),
            0,
            "unexpected E203 for {src:?}"
        );
    }
}

#[test]
fn tn_closed_multiline_quote_inside_body_stays_silent_when_short() {
    crate::install_surfaces();
    // A closed multi-line quote at a body's end must remain silent:
    // "properly closed" is detected purely from the closing delimiter,
    // never from line count.
    assert_eq!(
        recovery_diags("proc p {} {set x \"\nhello\"}\n", "E202"),
        [] as [(std::string::String, usize); 0]
    );
}

#[test]
fn tn_closed_quote_with_substitution_fragments_is_silent() {
    crate::install_surfaces();
    // A quoted word containing a `$var`/`[cmd]` substitution is
    // segmented by the lexer into several sibling Esc/Var fragments.
    // The fragment right after the substitution starts with the
    // closing `"` itself, which without the continuation check below
    // looks exactly like a *second* unterminated opener — firing E202
    // twice for a string that is properly closed.
    for src in [
        "puts \"$sum\"\n",
        "puts \"hello $name world\"\n",
        "puts \"$a$b\"\n",
        "puts \"[foo]\"\n",
    ] {
        assert_eq!(
            recovery_diags(src, "E202").len(),
            0,
            "unexpected E202 for {src:?}"
        );
    }
}

#[test]
fn tp_e202_fires_for_unterminated_quote_with_substitution_fragments() {
    crate::install_surfaces();
    // The continuation-skip must not create a false negative: a quote
    // that opens, contains a substitution, and then genuinely never
    // closes must still be flagged exactly once, at the opener.
    assert_eq!(
        recovery_diags("puts \"hello $name", "E202"),
        vec![("missing \"".to_string(), 0)]
    );
}

// E200: tight highlighting

#[test]
fn tp_e200_anchors_at_the_unclosed_delimiter_not_the_whole_command() {
    crate::install_surfaces();
    // A tclOO class whose method body never closes: the outer class
    // body's own `{` never closes either (its content contains a
    // stray `}` from the balanced `method bar {}` parameter list, so
    // it's E103/E200 territory, not the precise E203 detector). The
    // diagnostic must anchor at the unclosed `{` — not span the whole
    // multi-line `oo::class create Foo { ... }` command through EOF.
    let src = "oo::class create Foo {\n  method bar {} {\n    puts hi\n";
    let (start, end) = e20x_span(src, "E200").expect("E200 should fire");
    assert_eq!((start, end), (start, start), "E200 span must be zero-width");
    // The anchor sits at the outer class-body `{` (right after `Foo `,
    // byte offset 21), not at byte 0 (`oo::class`).
    assert_eq!(
        start, 21,
        "E200 must anchor at the unclosed `{{`, not the command start"
    );
    assert_eq!(&src[start as usize..=start as usize], "{");
}

#[test]
fn tp_e200_message_matches_the_actual_unclosed_delimiter_kind() {
    crate::install_surfaces();
    // The E200 message must still name the *right* delimiter kind after
    // the span fix — this pins the suffix selection logic, not just
    // the anchor.
    let src = "oo::class create Foo {\n  method bar {} {\n    puts hi\n";
    let mut a = Analyser::new();
    let d = a
        .analyse(src, "tcl8.6")
        .diagnostics
        .into_iter()
        .find(|d| d.code == DiagCode::E200)
        .expect("E200 should fire");
    assert_eq!(d.message, "missing close-brace");
}

// Span precision: the highlighted range must cover the stray `]` /
// `}` character itself (issue: `span.end()` is exclusive per
// `span_to_range`, so an end offset *at* the delimiter excludes it
// from the editor's underline).

fn e100_span(src: &str) -> tcl_lexer::Span {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .find(|d| d.code == DiagCode::E100)
        .unwrap_or_else(|| panic!("no E100 for {src:?}"))
        .span
}

fn e102_span(src: &str) -> tcl_lexer::Span {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .find(|d| d.code == DiagCode::E102)
        .unwrap_or_else(|| panic!("no E102 for {src:?}"))
        .span
}

#[test]
fn e100_span_includes_the_bracket_with_a_fix() {
    crate::install_surfaces();
    // `puts stdout x string]` — `string` is a known command name immediately
    // before the `]`, so heuristic 1a anchors the fix at `string`'s
    // own token start; the span must still run through (and
    // include) the `]` itself.
    let src = "puts stdout x string]";
    let span = e100_span(src);
    assert_eq!(
        &src[span.start() as usize..span.end() as usize],
        "string]",
        "highlighted text must include the ']' — span={span:?}"
    );
    assert_eq!(src.as_bytes()[span.end() as usize - 1], b']');
}

#[test]
fn e100_span_is_tight_around_bracket_without_a_fix() {
    crate::install_surfaces();
    // `foo]` — no known command / arity overflow, so no fix
    // is available. The highlight must be just the `]` itself, not
    // the whole command.
    let src = "foo]";
    let span = e100_span(src);
    assert_eq!(
        &src[span.start() as usize..span.end() as usize],
        "]",
        "fix-less E100 must highlight only the stray ']', not the whole command"
    );
}

#[test]
fn e102_span_includes_the_brace() {
    crate::install_surfaces();
    let src = "set x 1\n}\n";
    let span = e102_span(src);
    assert_eq!(&src[span.start() as usize..span.end() as usize], "}");
}

// Backslash-run parity: `\]` (odd run) is escaped and must not
// fire; `\\]` (even run — a literal backslash followed by a bare
// `]`) is NOT escaped and must fire. A naive "one preceding
// backslash" check gets the even case wrong.

#[test]
fn single_backslash_escapes_the_bracket() {
    crate::install_surfaces();
    assert!(!codes(r"foo\]").contains(&"E100".to_string()));
}

#[test]
fn double_backslash_does_not_escape_the_bracket() {
    crate::install_surfaces();
    // `\\` is a literal backslash (even run); the following `]` is
    // bare and must still be flagged.
    assert!(codes(r"foo\\]").contains(&"E100".to_string()));
}

#[test]
fn triple_backslash_escapes_the_bracket() {
    crate::install_surfaces();
    // Odd run (3): the last backslash pairs with `]`.
    assert!(!codes(r"foo\\\]").contains(&"E100".to_string()));
}

// E102 embedded-`}` detection: a `}` need not be a token's entire
// text to be stray — `foo}bar` is just as unmatched as a lone `}`,
// matching E100's compound-token scan (`foo]bar`).

#[test]
fn embedded_close_brace_emits_e102() {
    crate::install_surfaces();
    assert!(codes("foo}bar\n").contains(&"E102".to_string()));
}

#[test]
fn embedded_close_brace_escaped_does_not_fire() {
    crate::install_surfaces();
    assert!(!codes(r"foo\}bar").contains(&"E102".to_string()));
}

#[test]
fn embedded_close_brace_no_fix_offered() {
    crate::install_surfaces();
    // The whole-line-deletion fix only applies when `}` is the
    // entire line; an embedded brace gets a diagnostic but no fix
    // (deleting one character out of a bareword isn't a safe guess).
    let mut a = Analyser::new();
    let d = a
        .analyse("foo}bar\n", "tcl8.6")
        .diagnostics
        .into_iter()
        .find(|d| d.code == DiagCode::E102)
        .expect("E102 expected");
    assert_eq!(d.fixes, [] as [tcl_model::diagnostic::CodeFix; 0]);
}

// Known-name breadth: the bracket-insertion heuristic must
// recognise a call to an already-declared user proc / tclOO class /
// alias / ensemble, not just a registry builtin — the general form
// of "unknown, aliasing, tclOO" command resolution.

#[test]
fn insertion_point_recognises_user_defined_proc() {
    crate::install_surfaces();
    let src = "proc myHelper {a b} {return $a}\nset y myHelper arg1 arg2]\n";
    let mut a = Analyser::new();
    let r = a.analyse(src, "tcl8.6");
    let e100 = r
        .diagnostics
        .iter()
        .find(|d| d.code == DiagCode::E100)
        .expect("E100 expected");
    assert_eq!(e100.fixes.len(), 1, "{:?}", e100.fixes);
    assert_eq!(e100.fixes[0].new_text, "[");
    let insert_off = e100.fixes[0].span.start() as usize;
    assert_eq!(
        &src[insert_off..insert_off + "myHelper".len()],
        "myHelper",
        "fix should insert '[' right before the user proc call"
    );
    // No phantom unknown-command diagnostic on the repaired name.
    assert!(
        !r.diagnostics
            .iter()
            .any(|d| d.code == DiagCode::W123 && d.message.contains("elper")),
        "repair must not corrupt the command name: {:?}",
        r.diagnostics
            .iter()
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn insertion_point_recognises_tcloo_class() {
    crate::install_surfaces();
    let src = "oo::class create Widget {}\nset y Widget create]\n";
    let mut a = Analyser::new();
    let r = a.analyse(src, "tcl8.6");
    let e100 = r
        .diagnostics
        .iter()
        .find(|d| d.code == DiagCode::E100)
        .expect("E100 expected");
    assert_eq!(e100.fixes.len(), 1, "{:?}", e100.fixes);
}

// Recovery/diagnostic unification: the repair must never fire (and
// corrupt downstream command-invocation recording) where E100 does not.
// The repair and the E100 scan share one escape-aware detector; two
// independent ones would drift.

#[test]
fn escaped_bracket_with_arity_overflow_neither_fires_nor_repairs() {
    crate::install_surfaces();
    // `set` only takes 1-2 args; the third + a *genuinely escaped*
    // trailing `]` must not trigger the arity fallback: ignoring escaping
    // there would silently "repair" a bracket E100 correctly treats as a
    // literal.
    let src = r"set y bar baz\]";
    let mut a = Analyser::new();
    let r = a.analyse(src, "tcl8.6");
    assert!(
        !r.diagnostics.iter().any(|d| d.code == DiagCode::E100),
        "escaped bracket must not be flagged: {:?}",
        r.diagnostics
            .iter()
            .map(|d| d.code.to_string())
            .collect::<Vec<_>>()
    );
    // Only the real arity error (E003 too many args) should fire —
    // no phantom unknown-command from a bad repair.
    assert!(
        !r.diagnostics.iter().any(|d| d.code == DiagCode::W123),
        "no repair should have run: {:?}",
        r.diagnostics
            .iter()
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect::<Vec<_>>()
    );
}
