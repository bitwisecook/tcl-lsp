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

//! Moved from `tcl-compiler/src/analyser/handlers/tests/scope_aliases.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;
use tcl_lexer::Span;
use tcl_lexer::Token;
use tcl_lexer::TokenType;

/// Dispatch `upvar <args>` and report the alias's link target, if it got
/// one.
fn upvar_link_of(args: &[&str], local: &str) -> Option<String> {
    let mut a = Analyser::new();
    let words: Vec<&str> = std::iter::once("upvar")
        .chain(args.iter().copied())
        .collect();
    dispatch_words(&mut a, &words);
    a.result
        .global_scope
        .variables
        .get(local)
        .and_then(|v| v.link_target.clone())
}

fn esc_tok(span: Span) -> Token {
    Token::new(TokenType::Esc, span)
}

fn span(start: u32, end: u32) -> Span {
    Span::new(start, end)
}

// Scope aliases through the generic consumer — the dispatch tail's
// `apply_state_transitions`, reached by `process_command` exactly as a
// walked command reaches it.

/// Dispatch one command whose words are bare (`Esc`) tokens four bytes
/// apart — a word carrying `$` or `[` reads as computed, as it would in
/// source.
fn dispatch_words(a: &mut Analyser, words: &[&str]) {
    let owned: Vec<String> = words.iter().map(|s| (*s).to_string()).collect();
    let toks: Vec<Token> = (0..owned.len())
        .map(|i| {
            let at = u32::try_from(i).unwrap() * 4;
            esc_tok(span(at, at + 1))
        })
        .collect();
    let single = vec![true; owned.len()];
    let expanded = vec![false; owned.len()];
    a.process_command(&owned, &toks, &single, &expanded, &[]);
}

#[test]
fn namespace_upvar_with_a_computed_word_keeps_the_cell_as_written() {
    crate::install_surfaces();
    // A computed local binds nothing.
    let mut a = Analyser::new();
    dispatch_words(&mut a, &["namespace", "upvar", "::a", "x", "$local"]);
    assert!(!a.result.global_scope.variables.contains_key("local"));
    // Inside a procedure whose formal names the namespace (at file level
    // `$ns` is unbound: tclsh8.6.18/9.0.4 can't read "ns"), the local's
    // definition points at the written `otherVar` word.
    let src = "proc p {ns} {\n    namespace upvar $ns x l\n    return $l\n}\n";
    let r = Analyser::new().analyse(src, "tcl8.6");
    let l = &r.global_scope.children[0].variables["l"];
    let target = l.link_target_span.expect("the otherVar word");
    assert_eq!(&src[target.start() as usize..target.end() as usize], "x");
    let mut a = Analyser::new();
    dispatch_words(&mut a, &["namespace", "upvar", "::mypkg", "$v", "l"]);
    assert_eq!(
        a.result.global_scope.variables["l"].link_target.as_deref(),
        Some("::mypkg::$v"),
    );
    // An absolute `otherVar` names its cell whatever the namespace word.
    let mut a = Analyser::new();
    dispatch_words(&mut a, &["namespace", "upvar", "$ns", "::abs", "l"]);
    assert_eq!(
        a.result.global_scope.variables["l"].link_target.as_deref(),
        Some("::abs"),
    );
}

#[test]
fn upvar_links_an_array_other_var_to_its_base() {
    crate::install_surfaces();
    // tk.tcl:177 `upvar ::tk::FocusGrab($index) data` — the element key
    // is runtime data, the array is the named cell every sibling access
    // shares.
    // Inside a procedure, as tk.tcl has it: at the global level `upvar`
    // raises `bad level "1"` (tclsh 8.6.18 / 9.0.4).
    let result = Analyser::new().analyse(
        "proc p {index} {\n    upvar ::tk::FocusGrab($index) data\n    set data 5\n}\n",
        "tcl8.6",
    );
    let body = result
        .global_scope
        .children
        .iter()
        .find(|scope| scope.name == "p")
        .expect("procedure scope");
    assert_eq!(
        body.variables
            .get("data")
            .and_then(|v| v.link_target.clone()),
        Some("::tk::FocusGrab".to_string()),
    );
}

#[test]
fn logical_upvar_targets_share_literal_scalar_and_element_geometry() {
    crate::install_surfaces();
    // naming.compiler.logical-upvar-target-element-geometry
    // docs/design/analysis/name-resolution-proofs/logical-upvar-target-element-geometry.md
    // These are readonly Logical source coordinates, not executed links.
    // Literal name parsing must preserve a scalar's unmatched parenthesis
    // and must not strip substitution sigils before the dynamic refusal.
    for (other, expected) in [
        ("a(b", Some("::a(b")),
        ("a(b)c", Some("::a(b)c")),
        ("a(b)", Some("::a")),
        ("π(β", Some("::π(β")),
        ("π(β)", Some("::π")),
        ("a($key)", Some("::a")),
        ("::ns::a(b", Some("::ns::a(b")),
        ("$computed", None),
    ] {
        let source = format!("upvar #0 {{{other}}} local");
        let analysis = Analyser::new().analyse(&source, "tcl");
        assert!(analysis.allows_retained_logical_declaration_advice());
        assert_eq!(
            analysis.global_scope.variables["local"]
                .link_target
                .as_deref(),
            expected,
            "{source}",
        );
    }
}

#[test]
fn upvar_does_not_link_a_frame_relative_other_var() {
    crate::install_surfaces();
    // TN — `upvar 1 x y` names whatever local the *caller* happens to
    // have; there is no namespace path for it, so inventing one would
    // unify unrelated cells.
    assert_eq!(upvar_link_of(&["1", "x", "y"], "y"), None);
    assert_eq!(upvar_link_of(&["x", "y"], "y"), None);
    // A computed target has no readable name at all.
    assert_eq!(upvar_link_of(&["1", "$name", "obj"], "obj"), None);
    // A computed *level* could be `#0`, but could equally be `1` — the
    // alias must not be linked on a guess.
    assert_eq!(upvar_link_of(&["$lvl", "counter", "c"], "c"), None);
}

#[test]
fn variable_global_upvar_skip_dynamic_names() {
    crate::install_surfaces();
    // A `variable` / `global` / `upvar` / `namespace upvar` whose name word
    // is computed (`$dyn` / `[f]`) is not a static declaration — the literal
    // substitution text must not be recorded as a variable.
    let mut a = tcl_compiler::analyser::Analyser::new();
    let r = a.analyse(
            "namespace eval ns {\n    variable $dyn\n    variable realvar 1\n}\nproc p {} {\n    global $g\n    upvar 1 other $loc\n}\n",
            "tcl8.6",
        );
    let ns = r
        .global_scope
        .children
        .iter()
        .find(|c| c.name == "ns")
        .expect("ns scope");
    assert!(
        ns.variables.contains_key("realvar"),
        "a static `variable` name is still recorded",
    );
    assert!(
        !ns.variables.contains_key("dyn"),
        "`variable $dyn` must not record `dyn`: {:?}",
        ns.variables.keys().collect::<Vec<_>>(),
    );
    let p = r
        .global_scope
        .children
        .iter()
        .find(|c| c.name == "p")
        .expect("p scope");
    assert!(
        !p.variables.contains_key("g") && !p.variables.contains_key("loc"),
        "dynamic `global`/`upvar` names must not be recorded: {:?}",
        p.variables.keys().collect::<Vec<_>>(),
    );
}
