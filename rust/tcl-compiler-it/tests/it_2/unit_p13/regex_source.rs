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

//! Moved from `tcl-compiler/src/regex_source.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_diagnostics::regex_source::*;
use tcl_registry::CommandRegistry;

fn spans_text(source: &str) -> Vec<String> {
    spans_text_dialect(source, tcl_dialect::DialectProfile::find("tcl9.0").unwrap())
}

fn spans_text_dialect(source: &str, dialect: &'static tcl_dialect::DialectProfile) -> Vec<String> {
    let registry = CommandRegistry::build_default().project_for_profile(dialect);
    let cu = CompilationUnit::build_for_profile(source, registry.facts(), false, dialect);
    regex_source_literal_spans(source, &cu, registry.facts(), dialect)
        .into_iter()
        .map(|s| source[s.start() as usize..s.end() as usize].to_owned())
        .collect()
}

#[test]
fn apply_lambda_param_is_not_a_def_site() {
    crate::install_surfaces();
    // The pattern variable is the lambda's *parameter* `re` (bound to the
    // caller's arg), not a body literal — so there is no def-site literal to
    // highlight. Proves the body unit binds params correctly (a bare `$re`
    // read resolves to the param, not to some caller scalar).
    let src = "apply {{re s} {\n  regexp $re $s\n}} {a+} foo\n";
    let got = spans_text(src);
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn array_for_body_reads_caller_literal() {
    crate::install_surfaces();
    // The body runs in the caller frame (`vm.eval_source` in place), so a
    // `regexp $re` reading a *caller* literal resolves to it — the inline
    // lowering shares the caller unit's reaching defs (regression for the
    // fresh-frame-body-unit false-negative).
    let src = "proc p {} {\n  array set a {one foo}\n  set re {a+}\n  array for {k v} a {regexp $re $v}\n}\n";
    let got = spans_text(src);
    assert_eq!(got, vec!["{a+}".to_owned()]);
}

#[test]
fn array_for_loop_var_is_not_a_def_site() {
    crate::install_surfaces();
    // The pattern variable is the loop var `v` (bound per entry), not a body
    // literal — so there is no def-site literal to highlight. Proves the
    // inline lowering binds the loop vars so they shadow any caller scalar.
    let src = "array set a {one foo}\narray for {k v} a {\n  regexp $v $s\n}\n";
    let got = spans_text(src);
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn bare_literal_span_stops_at_command_separator() {
    crate::install_surfaces();
    let got = spans_text("set s subject; set re x+; regsub -command $re $s callback out\n");
    assert_eq!(got, vec!["x+".to_owned()]);
}

#[test]
fn braced_literal_flows_to_regexp() {
    crate::install_surfaces();
    let got = spans_text("set s subject\nset re {a+b}\nregexp $re $s\n");
    assert_eq!(got, vec!["{a+b}".to_owned()]);
}

#[test]
fn callback_barrier_does_not_promote_a_mixed_pattern_phi() {
    crate::install_surfaces();
    let src = "if {$flag} { set re {x+} } else { set re $dynamic }\nregsub -command $re $s Y out\n";
    assert!(
        spans_text(src).is_empty(),
        "a same-invocation callback barrier must not make one literal arm stand for a dynamic phi"
    );
}

#[test]
fn conditional_resolves_to_all_reaching_literals() {
    crate::install_surfaces();
    // Both branches assign a constant → both literals are regex sources.
    let src =
        "proc p {c s} {if {$c} {\n  set re \"aa\"\n} else {\n  set re \"bb\"\n}\nregexp $re $s\n}";
    let mut got = spans_text(src);
    got.sort();
    assert_eq!(got, vec!["\"aa\"".to_owned(), "\"bb\"".to_owned()]);
}

#[test]
fn joined_values_that_change_generic_pattern_layout_are_not_tracked() {
    crate::install_surfaces();
    let source = "proc p {choice subject} {\n\
                  set re {seed}\n\
                  if {$choice} {set re {-all}}\n\
                  regsub -command $re $subject callback out\n}";
    assert_eq!(spans_text(source), [] as [String; 0]);
}

/// The retag must still fire
/// when the enclosing proc sits alongside hundreds of unrelated ones in
/// the same file, matching the `large_file_semantic_tokens_refresh_delivers_enriched_result`
/// e2e fixture — proves the per-function CFG/SSA facts this depends on
/// don't get lost or truncated at scale.
#[test]
fn literal_flows_to_regexp_in_a_large_multi_proc_file() {
    use std::fmt::Write as _;
    crate::install_surfaces();
    let mut s = String::new();
    s.push_str("namespace eval ::bench {\n    variable counter 0\n}\n\n");
    for i in 0..600 {
        let _ = write!(
            s,
            "# proc number {i}\n\
             proc ::bench::step{i} {{a b}} {{\n\
             \x20   set v{i} [expr {{$a + $b}}]\n\
             \x20   set msg \"step {i} = $v{i}\"\n\
             \x20   if {{$v{i} > 10}} {{\n\
             \x20       set v{i} [expr {{$v{i} + 1}}]\n\
             \x20   }}\n\
             \x20   return $v{i}\n\
             }}\n\n"
        );
    }
    s.push_str(
        "proc ::bench::regex_check {s} {\n    set my_re \".*abc\"\n    regexp $my_re $s\n}\n",
    );
    let got = spans_text(&s);
    assert_eq!(got, vec!["\".*abc\"".to_owned()]);
}

#[test]
fn literal_pattern_is_not_a_variable_source() {
    crate::install_surfaces();
    // An inline literal pattern is handled by the token layer, not here.
    let got = spans_text("regexp {abc} $s\n");
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn missing_array_rejects_iteration_before_pattern_body_entry() {
    crate::install_surfaces();
    // C Tcl 9.0/9.1 rejects a missing array before entering the body;
    // earlier releases do not provide this subcommand. A lexical body
    // must not invent reached pattern reads in either case.
    let src = "array for {k v} a {set re {a+}; regexp $re $v}";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(dialect).unwrap();
        let got = spans_text_dialect(src, profile);
        assert!(got.is_empty(), "{dialect}: {got:?}");
    }
}

#[test]
fn namespace_eval_body_unit_does_not_change_bytecode() {
    crate::install_surfaces();
    // Recording a body unit is analysis-only: the module still emits the
    // `namespace` runtime barrier, and codegen never reads `body_units`, so
    // the presence of a body unit must not perturb compiled output. Assert
    // the body unit is recorded (coverage) but lives outside procedures.
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let src = "namespace eval ::ns { set s subject; set re \".*x\"\n regexp $re $s }\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    assert_eq!(cu.body_units.len(), 1, "one namespace-eval body unit");
    assert!(
        cu.body_units
            .values()
            .all(|body| body.name.starts_with("::ns::namespace-eval#")),
        "the qname's enclosing namespace must be `::ns` (the block's own \
         target namespace), not global: {:?}",
        cu.body_units.keys().collect::<Vec<_>>()
    );
    // The body unit is not a real procedure (codegen would emit it).
    assert!(cu.procedures.is_empty(), "no procedures materialised");
}

#[test]
fn non_constant_source_is_not_tracked() {
    crate::install_surfaces();
    // `$x` is not a compile-time constant → nothing highlighted.
    let got = spans_text("set re $x\nregexp $re $s\n");
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn pattern_inside_apply_lambda_body_tracked() {
    crate::install_surfaces();
    // An `apply` lambda body is a fresh-frame body unit; a `set re`/`regexp`
    // wholly inside the lambda tracks its def-site literal.
    let src = "apply {{s} {\n  set re {a+b}\n  regexp $re $s\n}} foo\n";
    let got = spans_text(src);
    assert_eq!(got, vec!["{a+b}".to_owned()]);
}

#[test]
fn pattern_inside_array_for_body_tracked() {
    crate::install_surfaces();
    // `array for {k v} arr body` (Tcl 9.0) runs its body in the caller's
    // frame, so it is inlined into the caller unit with the loop vars bound;
    // a `set re`/`regexp` inside the body tracks its def-site literal.
    let src = "array set a {one foo}\narray for {k v} a {\n  set re \".*x\"\n  regexp $re $v\n}\n";
    let got = spans_text(src);
    assert_eq!(got, vec!["\".*x\"".to_owned()]);
}

#[test]
fn pattern_inside_constructor_body_tracked() {
    crate::install_surfaces();
    let src = "oo::class create C {\n  constructor {s} {\n    ::set re {a+}\n    ::regexp $re $s\n  }\n}\n";
    let got = spans_text(src);
    assert_eq!(got, vec!["{a+}".to_owned()]);
}

#[test]
fn pattern_inside_namespace_eval_body_tracked() {
    crate::install_surfaces();
    // A `namespace eval` body runs in its own frame, lowered to a synthetic
    // body unit (`CompilationUnit::body_units`), so the `set`/`regexp` flow
    // tracks inside it the same as in a proc.
    let src = "namespace eval ::ns {\n  set s subject\n  set re \".*x\"\n  regexp $re $s\n}\n";
    let got = spans_text(src);
    assert_eq!(got, vec!["\".*x\"".to_owned()]);
}

#[test]
fn pattern_inside_oo_method_body_tracked() {
    crate::install_surfaces();
    // TclOO method bodies are lowered to their own `FunctionUnit`
    // (`CompilationUnit::methods`), so the flow tracks inside a method too.
    let src = "oo::class create C {\n  method m {s} {\n    ::set re \".*x\"\n    ::regexp $re $s\n  }\n}\n";
    let got = spans_text(src);
    assert_eq!(got, vec!["\".*x\"".to_owned()]);
}

#[test]
fn pattern_inside_proc_body_tracked() {
    crate::install_surfaces();
    let src = "proc p {s} {\n  set re \".*x\"\n  regexp $re $s\n}\n";
    let got = spans_text(src);
    assert_eq!(got, vec!["\".*x\"".to_owned()]);
}

#[test]
fn pattern_layout_preserves_unknown_options_and_fixed_option_values() {
    crate::install_surfaces();
    let reaching = |call: &str| spans_text(&format!("set p x+; {call}\n"));
    // A computed first word may be any option: no pattern position.
    assert_eq!(
        reaching("regexp $option $p s"),
        [] as [std::string::String; 0]
    );
    assert_eq!(reaching("regexp -- $p s"), vec!["x+".to_owned()]);
    // An expanded word hides the layout.
    assert_eq!(
        reaching("regexp {*}$options $p s"),
        [] as [std::string::String; 0]
    );
}

#[test]
fn pattern_read_preserves_the_receiver_selected_after_alias_retargeting() {
    crate::install_surfaces();
    let source = "set ::first {x+}; set ::second {y+}; upvar #0 ::first alias; \
                  regexp $alias x; upvar #0 ::second alias; regexp $alias y";
    assert_eq!(spans_text(source), vec!["{x+}", "{y+}"]);
    let opaque = "set ::first {x+}; upvar #0 $receiver alias; regexp $alias x";
    assert_eq!(spans_text(opaque), [] as [String; 0]);
}

#[test]
fn pattern_read_uses_physical_identity_for_qualified_and_quoted_words() {
    crate::install_surfaces();
    for read in ["$::re", "\"$::re\"", "${::re}"] {
        let source = format!("set ::re {{x+}}; regexp {read} x");
        assert_eq!(spans_text(&source), vec!["{x+}"], "{source}");
    }
    let source = "set ::re {x+}; upvar #0 ::re alias; regexp $alias x";
    assert_eq!(spans_text(source), vec!["{x+}"]);
}

#[test]
fn proc_wrapped_literal_flows_to_regexp() {
    crate::install_surfaces();
    // Same shape as `single_literal_flows_to_regexp`, but the `set`/
    // `regexp` pair lives inside a proc body rather than at top level —
    // the per-function CFG/SSA path must resolve it the same way.
    let got = spans_text(
        "namespace eval ::bench {}\n\
         proc ::bench::regex_check {s} {\n    set my_re \".*abc\"\n    regexp $my_re $s\n}\n",
    );
    assert_eq!(got, vec!["\".*abc\"".to_owned()]);
}

#[test]
fn reassignment_resolves_to_reaching_def() {
    crate::install_surfaces();
    // The use reaches the SECOND assignment only.
    let got = spans_text("set s subject\nset re \"a\"\nset re \"b\"\nregexp $re $s\n");
    assert_eq!(got, vec!["\"b\"".to_owned()]);
}

#[test]
fn regexp_pattern_index_skips_options() {
    crate::install_surfaces();
    let reaching = |call: &str| spans_text(&format!("set p x+; {call}\n"));
    // No options: the pattern is the first word.
    assert_eq!(reaching("regexp $p s"), vec!["x+".to_owned()]);
    // Boolean flags are skipped one word each.
    assert_eq!(reaching("regexp -nocase -all $p s"), vec!["x+".to_owned()]);
    // `-start` consumes its value word.
    assert_eq!(reaching("regexp -start 5 $p s"), vec!["x+".to_owned()]);
    // `--` ends the option scan; the next word is the pattern even when it
    // starts with `-`.
    let dashed = spans_text("set p -x; regexp -nocase -- $p s\n");
    assert_eq!(dashed, vec!["-x".to_owned()]);
    // `-start` takes the following word as its index, leaving no pattern.
    assert_eq!(reaching("regexp -start $p"), [] as [std::string::String; 0]);
}

#[test]
fn regsub_command_tracks_all_literal_word_forms() {
    crate::install_surfaces();
    for (value, expected) in [("{x+}", "{x+}"), ("\"x+\"", "\"x+\""), ("x+", "x+")] {
        let src = format!("set s subject\nset re {value}\nregsub -command $re $s callback out\n");
        assert_eq!(
            spans_text(&src),
            vec![expected.to_owned()],
            "source {src:?}"
        );
    }
}

#[test]
fn regsub_command_tracks_global_qualified_spelling() {
    crate::install_surfaces();
    let got = spans_text("set s subject\nset re {x+}\n::regsub -command $re $s callback out\n");
    assert_eq!(got, vec!["{x+}".to_owned()]);
}

#[test]
fn regsub_command_tracks_static_command_alias() {
    crate::install_surfaces();
    let src = "interp alias {} myregsub {} regsub\n\
               set s subject\n\
               set re {x+}\n\
               myregsub -command $re $s callback out\n";
    assert_eq!(spans_text(src), vec!["{x+}".to_owned()]);
}

#[test]
fn regsub_pattern_variable_tracked() {
    crate::install_surfaces();
    let got = spans_text("set s subject\nset re {x+}\nregsub -all $re $s Y out\n");
    assert_eq!(got, vec!["{x+}".to_owned()]);
}

#[test]
fn result_is_dialect_invariant() {
    crate::install_surfaces();
    // ARE pattern syntax, `set`, and variable resolution are identical
    // across Tcl 8.4–9.0, so the tracked source literal is the same under
    // every dialect.
    let src = "set s subject\nset re {a+b[0-9]*}\nregexp $re $s\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0"] {
        assert_eq!(
            spans_text_dialect(
                src,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile()
            ),
            vec!["{a+b[0-9]*}".to_owned()],
            "dialect {dialect}"
        );
    }
}

#[test]
fn shared_diamond_literal_phi_is_not_rejected_as_cycle() {
    crate::install_surfaces();
    // The seed definition is shared by two nested-diamond arms.  The
    // proof must revisit that same incoming version after the first arm;
    // a global visited set would falsely treat the second visit as a
    // cycle and abstain.
    for invocation in [
        "regexp $re $s",
        "regsub -command $re $s callback out",
        "regsub $re $s replacement out",
    ] {
        let source = format!(
            "proc p {{outer inner s}} {{set re {{seed}}\n\
             if {{$outer}} {{if {{$inner}} {{set re {{left}}}}}}\n\
             {invocation}\n}}"
        );
        let mut got = spans_text(&source);
        got.sort();
        assert_eq!(
            got,
            vec!["{left}".to_owned(), "{seed}".to_owned()],
            "nested diamond at {invocation}"
        );
    }
}

#[test]
fn single_literal_flows_to_regexp() {
    crate::install_surfaces();
    // The `.*abc` literal at the `set` is the regex source.
    let got = spans_text("set s subject\nset my_re \".*abc\"\nregexp $my_re $s\n");
    assert_eq!(got, vec!["\".*abc\"".to_owned()]);
}

#[test]
fn subject_variable_is_not_treated_as_pattern() {
    crate::install_surfaces();
    // `$s` is the subject string, not the pattern — must not be tracked.
    let got = spans_text("set s \"literal\"\nregexp {abc} $s\n");
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn substituted_assign_value_is_not_a_regex_source() {
    crate::install_surfaces();
    for value in ["$dynamic", "x+$dynamic", "[make_pattern]"] {
        let src = format!("set re {value}\nregsub -command $re $s callback out\n");
        assert!(spans_text(&src).is_empty(), "source {src:?}");
    }
}

#[test]
fn wrong_dialect_option_does_not_misplace_pattern() {
    crate::install_surfaces();
    // The physical-read query must use the selected release's actual
    // option grammar; C8.6 rejects -command before selecting a pattern.
    let src = "set s subject\nset re {x+}\nregsub -command $re $s Y out\n";
    assert_eq!(
        spans_text_dialect(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        spans_text_dialect(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()
        ),
        vec!["{x+}".to_owned()]
    );
}
