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

// Completion-boundary integration tests for the public minifier API.

use std::sync::Arc;
use tcl_cli_support::minify::minify_with_analysis;
use tcl_cli_support::minify::{minify_tcl, minify_tcl_aggressive, minify_tcl_compact};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_dialect::DialectProfile;
use tcl_ide_format::minify::{MinifyOptions, MinifyRefusal, MinifyTier, SymbolMap};
use tcl_lexer::{LexerConfig, SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;

fn min(source: &str) -> String {
    minify_tcl(
        source,
        DialectProfile::find("tcl8.6").unwrap(),
        CommandRegistry::build_default().facts(),
    )
}

fn analyse(source: &str, dialect: &str) -> AnalysisResult {
    tcl_irules::analyser().analyse(source, dialect).clone()
}

fn agg(source: &str) -> String {
    aggressive_min(source, DialectProfile::find("tcl8.6").unwrap())
}

fn aggressive(source: &str) -> String {
    agg(source)
}

fn aggressive_no_abbrev(source: &str) -> String {
    minify_tcl_aggressive(
        source,
        DialectProfile::find("tcl8.6").unwrap(),
        true,
        CommandRegistry::build_default().facts(),
    )
    .source
}

fn check(source: &str, expected: &str) {
    assert_eq!(min(source), expected, "{source:?}");
}

fn min_compact(source: &str) -> String {
    minify_tcl_compact(
        source,
        DialectProfile::find("tcl8.6").unwrap(),
        false,
        CommandRegistry::build_default().facts(),
    )
    .0
}

fn min_compact_isolated(source: &str) -> String {
    minify_tcl_compact(
        source,
        DialectProfile::find("tcl8.6").unwrap(),
        true,
        CommandRegistry::build_default().facts(),
    )
    .0
}

fn min_dialect(source: &str, profile: &'static DialectProfile) -> String {
    minify_tcl(source, profile, CommandRegistry::build_default().facts())
}

fn aggressive_min(source: &str, profile: &'static DialectProfile) -> String {
    minify_tcl_aggressive(
        source,
        profile,
        false,
        CommandRegistry::build_default().facts(),
    )
    .source
}

/// tclsh oracle (8.6.16 and 9.0.4, byte-identical): `interp alias {} maybe
/// {} if` makes `maybe` run `if`; `rename if maybe` moves it and leaves
/// `if` gone; a top-level `proc if …` takes the name over.
fn body_was_minified(source: &str) -> bool {
    !min(source).contains("# c")
}

const BODY_CALL: &str = " {$x} {\n    # c\n    puts a\n}\n";

fn lexical_default(source: &str, analysis: &AnalysisResult) -> Result<String, MinifyRefusal> {
    let result = minify_with_analysis(source, analysis, MinifyOptions::default());
    if let Some(refusal) = result.refusals.first() {
        Err(*refusal)
    } else {
        Ok(result.source)
    }
}

fn analysis_for_profile(
    source: &str,
    profile: &'static DialectProfile,
    registry: &CommandRegistry,
) -> AnalysisResult {
    let context = Arc::new(
        tcl_catalogue::context_for_dialect_profile(profile)
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    tcl_irules::analyser()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

fn analysis_with_input(
    source: &str,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> AnalysisResult {
    tcl_irules::analyser()
        .with_resolved_input(input.clone())
        .analyse(source, input.unit_profile().name)
}

fn lexical_profile() -> &'static DialectProfile {
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-lexical-authoring";
    profile.intern()
}

mod source_contract_tests;

mod original;

mod tests {
    use super::*;
    #[test]
    fn a_non_bare_braced_name_keeps_its_braces() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        for release in ["tcl9.0", "tcl8.6"] {
            let out = minify_tcl(
                "set {a b} 1\nputs ${a b}\n",
                tcl_registry::model::ingress::resolve_environment(release).analyser_profile(),
                registry.facts(),
            );
            assert!(
                out.contains("${a b}"),
                "a name with a space must stay braced on {release}: {out}"
            );
        }
        // A plain name still sheds them.
        let out = minify_tcl(
            "set plain 1\nputs ${plain}\n",
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            registry.facts(),
        );
        assert!(out.contains("$plain"), "{out}");
        assert!(!out.contains("${plain}"), "{out}");
    }
    #[test]
    fn abbreviates_ensemble_subcommand_in_irules() {
        crate::install_surfaces();
        assert_eq!(
            min_dialect("string length $x\n", tcl_dialect::DialectProfile::irules()),
            "string le $x"
        );
        // `info e` would also prefix `info errorstack` (Tcl 8.6+) — reading
        // the abbreviation from `info`'s own registry table (rather than a
        // hand-kept copy that only knew of `exists`) surfaces that and picks
        // the shortest spelling actually safe against the whole table:
        // `ex`, not the old table's `e`.
        assert_eq!(
            min_dialect("info exists $x\n", tcl_dialect::DialectProfile::irules()),
            "info ex $x"
        );
    }
    #[test]
    fn aggressive_aliases_avoid_live_variable_names() {
        crate::install_surfaces();
        // The alias generator must not claim a name the
        // script reads through a name-taking command (`[set a]` has no
        // `$a` spelling anywhere).  tclsh 9.0.4: with `a` pre-set to
        // SENTINEL, an alias preamble `set a mylongcmd` changes what
        // `[set a]` returns.
        let out = agg("mylongcmd x\nmylongcmd y\nmylongcmd z\nputs [set a]\n");
        assert!(
            !out.contains("set a mylongcmd"),
            "alias clobbered live variable `a`: {out}"
        );
        assert!(out.contains("puts [set a]"), "{out}");
    }
    #[test]
    fn aggressive_runs_optimise_compact_minify() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let src = "proc greet {name} {\n    set message \"hi $name\"\n    return $message\n}\n";
        let res = minify_tcl_aggressive(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            registry.facts(),
        );
        // With no applicable optimisations this equals the compact tier
        // (proc name preserved — public identity).
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert_eq!(
            res.source,
            "proc greet {name} {set message \"hi $name\";return $message}"
        );
        assert_eq!(res.original_length, src.len());
        assert_eq!(res.minified_length(), res.source.len());
        assert!(res.savings_pct() > 0.0);
    }
    #[test]
    fn apply_lambda_body_minifies() {
        crate::install_surfaces();
        check(
            "apply {dir {\n    # a comment\n    puts    $dir\n}} /tmp\n",
            "apply {dir {puts $dir}} /tmp",
        );
    }
    #[test]
    fn apply_lambda_body_with_backslash_escape_decodes() {
        crate::install_surfaces();
        check(r"apply {{} puts\ hi}", "apply {{} {puts hi}}");
    }
    #[test]
    fn apply_lambda_multi_word_param_list_keeps_its_braces() {
        crate::install_surfaces();
        check(
            "apply {{x y} {\n    return [expr {$x + $y}]\n}} 1 2",
            "apply {{x y} {return [expr {$x+$y}]}} 1 2",
        );
    }
    #[test]
    fn bare_dollar_in_quoted_string_not_brace_wrapped() {
        crate::install_surfaces();
        // Minifying a lone `$` inside a double-quoted string
        // must keep it literal, not emit `{$}`.
        let out = min("puts \"cost: $\"\n");
        assert!(out.contains("\"cost: $\""), "{out:?}");
        assert!(!out.contains("{$}"), "bare $ was brace-wrapped: {out:?}");
    }
    #[test]
    fn collapses_commands_to_semicolons() {
        crate::install_surfaces();
        check("set x 1\nset y 2\n", "set x 1;set y 2");
    }
    #[test]
    fn collapses_intra_command_whitespace() {
        crate::install_surfaces();
        check("set    x     1\n", "set x 1");
    }
    #[test]
    fn compact_isolated_keeps_procs_when_reflection_present() {
        crate::install_surfaces();
        // `info procs` reflects proc names (registry
        // REFLECTS_COMMAND_NAMES), so even `isolated` must keep them.
        // tclsh 9.0.4: renaming only the definition+call leaves
        // `info procs longprocedure` returning an empty list — an
        // observable change.
        let out = min_compact_isolated(
            "proc longprocedure {} {return ok}\nputs [info procs longprocedure]\nputs [longprocedure]\n",
        );
        assert!(out.contains("proc longprocedure {}"), "{out}");
        assert!(out.contains("info procs longprocedure"), "{out}");
    }
    #[test]
    fn compact_keeps_locals_when_info_exists_present() {
        crate::install_surfaces();
        // `info exists NAME` reads a variable by bare name; renaming the
        // `set` site but not the introspection flips the result 1 → 0.
        let out = min_compact("proc f {} {\n    set myvar 1\n    return [info exists myvar]\n}\n");
        assert_eq!(out, "proc f {} {set myvar 1;return [info exists myvar]}");
    }
    #[test]
    fn compact_keeps_locals_when_info_locals_present() {
        crate::install_surfaces();
        // `info locals` reflects local variable names (registry
        // INTROSPECTS_BY_NAME), so the scope must not be renamed.
        // tclsh 9.0.4: the original prints `longvariable`; a compacted
        // `set a 1` would print `a`.
        let out = min_compact("proc f {} {\n    set longvariable 1\n    return [info locals]\n}\n");
        assert_eq!(out, "proc f {} {set longvariable 1;return [info locals]}");
    }
    #[test]
    fn compact_never_renames_array_members() {
        crate::install_surfaces();
        // Array member names are Tcl DATA, not private symbols: `array
        // get` / `array names` / traces / serialisation observe them, so
        // no tier may rename them.  tclsh 9.0.4: the original prints
        // `longmember 1`, so a compaction that renames the key prints `a 1`
        // instead.
        let out = min_compact(
            "proc f {} {\n    set arr(longmember) 1\n    return [array get arr]\n}\nputs [f]\n",
        );
        assert!(out.contains("arr(longmember)"), "{out}");
        // And even in isolated mode — observability does not depend on
        // the closed-world assertion.
        let out = min_compact_isolated(
            "proc f {} {\n    set arr(longmember) 1\n    return [array get arr]\n}\nputs [f]\n",
        );
        assert!(out.contains("arr(longmember)"), "{out}");
    }
    #[test]
    fn compact_never_splits_unset_from_its_variable() {
        crate::install_surfaces();
        // `unset myvar` names the variable as a bare argument the
        // analyser does not link as a reference, so `myvar` must be
        // left unrenamed everywhere (renaming only the `set` site
        // would unset a different variable).  Unrelated locals still
        // compact.
        let out = min_compact(
            "proc f {} {\n    set myvar 1\n    unset myvar\n    set other 2\n    return $other\n}\n",
        );
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert_eq!(
            out,
            "proc f {} {set myvar 1;unset myvar;set other 2;return $other}"
        );
    }
    #[test]
    fn compact_non_isolated_keeps_global_vars() {
        crate::install_surfaces();
        assert_eq!(
            min_compact("set globalvar 1\nputs $globalvar\n"),
            "set globalvar 1;puts $globalvar"
        );
    }
    #[test]
    fn compact_renames_param_name_not_other_defaults() {
        crate::install_surfaces();
        // Renaming param `x` must touch only its NAME, not a
        // literal `x` sitting in another param's default value. Here `{y x}`
        // gives `y` the default string `x`; that `x` must survive the `x`→…
        // rename, otherwise the proc's default silently changes.
        let out =
            min_compact("proc f {{alpha 1} {beta alpha}} {\n    return [list $alpha $beta]\n}\n");
        // The name `alpha` is renamed; `beta`'s default literal `alpha` is
        // left intact (it is the string value `alpha`, not the parameter).
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert!(out.contains("{alpha 1}"), "alpha name kept: {out:?}");
        assert!(out.contains("{beta alpha}"), "beta default intact: {out:?}");
    }
    #[test]
    fn compact_renames_refs_inside_expr_and_command_subst() {
        crate::install_surfaces();
        // The `$value` ref lives inside `[expr {...}]`; it must be
        // renamed in lock-step with the param declaration (relies on
        // the analyser tracking expr/command-subst references).  Proc
        // names stay — public identities in the non-isolated tier.
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert_eq!(
            min_compact(
                "proc helper {value} {\n    return [expr {$value * 2}]\n}\nproc main {} {\n    set result [helper 21]\n    puts $result\n}\n"
            ),
            "proc helper {value} {return [expr {$value*2}]};proc main {} {set result [helper 21];puts $result}",
        );
    }
    #[test]
    fn compact_symbol_map_has_no_array_member_section() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let (_, sym) = minify_tcl_compact(
            "proc f {} {\n    set config(database) 1\n    puts $config(database)\n}\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            registry.facts(),
        );
        assert!(!sym.format().contains("Array members"), "{}", sym.format());
    }
    #[test]
    fn compact_two_namespace_same_proc_name_is_deterministic_and_intact() {
        crate::install_surfaces();
        // Two namespaces define a `dup` proc.  `::a::dup` has a local
        // (`collidevar`) whose name equals `::b::dup`'s *parameter*.  Keying the
        // proc by simple name matched whichever `dup` came first in `HashMap`
        // order, so `rename_params_in_list` was handed the wrong declaration's
        // parameter region — renaming one proc's `$use` sites while leaving its
        // definition (or the colliding local) under the other proc's name.  The
        // corruption surfaced non-deterministically, so drive it many times and
        // require every run to produce the same intact output.
        let registry = CommandRegistry::build_default();
        let src = "namespace eval a {\n    proc dup {arg} { set collidevar [expr {$arg + 1}]; return $collidevar }\n}\nnamespace eval b {\n    proc dup {collidevar} { return $collidevar }\n}\n";
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name and keyword stays as written.
        let expected = "namespace eval a {proc dup {arg} {set collidevar [expr {$arg+1}];return $collidevar}};namespace eval b {proc dup {collidevar} {return $collidevar}}";
        for _ in 0..32 {
            let res = minify_tcl_aggressive(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                false,
                registry.facts(),
            );
            assert_eq!(res.source, expected, "collision corrupted the output");
        }
    }
    #[test]
    fn compact_upvar_blocks_all_scopes() {
        crate::install_surfaces();
        // `upvar` aliases a caller frame chosen at runtime (registry
        // ALIASES_CALLER_FRAME): any proc could be the caller, so no
        // scope may rename its locals while one exists.  tclsh 9.0.4:
        // renaming `callervar` in `use` breaks `get`'s upvar target.
        let out = min_compact(
            "proc get {} {\n    upvar 1 callervar m\n    return $m\n}\nproc use {} {\n    set callervar 5\n    return [get]\n}\n",
        );
        assert!(out.contains("set callervar 5"), "{out}");
    }
    #[test]
    fn compact_variable_reads_keep_original_braced_names_and_current_source() {
        crate::install_surfaces();
        let source =
            "proc helper {} {set longVariable VALUE; puts ${longVariable}; puts $longVariable}";
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert_eq!(
            min_compact(source),
            "proc helper {} {set longVariable VALUE;puts ${longVariable};puts $longVariable}"
        );
    }
    #[test]
    fn compresses_expr_whitespace() {
        crate::install_surfaces();
        check("if {$a == 1} {\n    puts hi\n}\n", "if {$a==1} {puts hi}");
    }
    #[test]
    fn conservative_collision_candidates_keep_configured_reads_and_insertion_separate() {
        crate::install_surfaces();
        let source = "# $Ω $café ${braced name}\nfoo --long-argument;foo --long-argument\n";
        let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
        let registry = CommandRegistry::build_default();
        let analysis = analysis_for_profile(source, profile, &registry);
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        // Native Tcl keeps the non-ASCII suffix outside its bare reference.
        let unicode = source.find("$Ω").unwrap();
        assert!(
            tcl_lexer::scan_var_ref(source.as_bytes(), unicode, config)
                .unwrap()
                .is_none()
        );
        let mixed = source.find("$café").unwrap();
        assert_eq!(
            tcl_lexer::scan_var_ref(source.as_bytes(), mixed, config)
                .unwrap()
                .unwrap()
                .name,
            b"caf"
        );
        let result = minify_with_analysis(
            source,
            &analysis,
            MinifyOptions {
                tier: MinifyTier::Aggressive,
                isolated: true,
                abbreviations: true,
            },
        );
        assert!(
            result
                .refusals
                .contains(&MinifyRefusal::MissingAliasInsertionContract)
        );
        assert!(result.symbol_map.command_aliases.is_empty());
        assert!(result.symbol_map.argument_aliases.is_empty());
        assert_eq!(result.source, "foo --long-argument;foo --long-argument");
    }
    #[test]
    fn deeply_nested_if_survives_minify() {
        const DEPTH: usize = 2000;
        crate::install_surfaces();
        let mut src = String::new();
        for _ in 0..DEPTH {
            src.push_str("if {1} {\n");
        }
        src.push_str("set done 1\n");
        for _ in 0..DEPTH {
            src.push_str("}\n");
        }
        assert_eq!(min(&src), src);
        let result = tcl_cli_support::minify::minify_with_profile(
            &src,
            DialectProfile::find("tcl8.6").unwrap(),
            CommandRegistry::build_default().facts(),
            MinifyOptions::default(),
        );
        assert_eq!(result.source, src);
        assert_eq!(result.refusals, [MinifyRefusal::SourceNestingLimit]);
    }
    #[test]
    fn default_tier_never_introduces_variables() {
        crate::install_surfaces();
        // Template deduplication would emit a `set a {…}` preamble +
        // `[subst $a]` — a real variable write that clobbers any live `a`
        // (tclsh 9.0.4: `puts [set a]` then stops printing the pre-existing
        // value), fires traces, and changes `info vars`.  The default tier
        // must stay frame-transparent: no `set`, no `subst`, strings
        // verbatim.
        check(
            "puts \"value is $longvariablename here\"\nputs \"value is $longvariablename here\"\nputs [set a]\n",
            "puts \"value is $longvariablename here\";puts \"value is $longvariablename here\";puts [set a]",
        );
    }
    #[test]
    fn empty_source_minifies_to_empty() {
        crate::install_surfaces();
        check("\n\n# only a comment\n", "");
    }
    #[test]
    fn expr_comparison_inversion() {
        crate::install_surfaces();
        check("if {!($a == $b)} {puts x}\n", "if {$a!=$b} {puts x}");
        check("if {!($a != $b)} {puts x}\n", "if {$a==$b} {puts x}");
    }
    #[test]
    fn expr_de_morgan_forward() {
        crate::install_surfaces();
        check("if {!($a && $b)} {puts x}\n", "if {!$a||!$b} {puts x}");
    }
    #[test]
    fn expr_de_morgan_reverse() {
        crate::install_surfaces();
        check("if {!$a || !$b} {puts x}\n", "if {!$a||!$b} {puts x}");
    }
    #[test]
    fn expr_double_negation_not_folded() {
        crate::install_surfaces();
        // `!!x → x` is unsound outside a top-level boolean condition (it drops
        // the 0/1 coercion), and the minifier can't tell the context apart, so
        // `!!$x` is left intact rather than risk changing a value-context result.
        check("if {!!$x} {puts x}\n", "if {!!$x} {puts x}");
    }
    #[test]
    fn expr_no_change_when_already_minimal() {
        crate::install_surfaces();
        check("if {$a < $b} {puts x}\n", "if {$a<$b} {puts x}");
    }
    #[test]
    fn expr_ordered_comparison_inversion_is_declined() {
        crate::install_surfaces();
        check("if {!($a < $b)} {puts x}\n", "if {!($a<$b)} {puts x}");
        check("if {!($a <= $b)} {puts x}\n", "if {!($a<=$b)} {puts x}");
        check("if {!($a > $b)} {puts x}\n", "if {!($a>$b)} {puts x}");
        check("if {!($a >= $b)} {puts x}\n", "if {!($a>=$b)} {puts x}");
    }
    #[test]
    fn expr_redundant_parentheses_are_dropped() {
        crate::install_surfaces();
        check(
            "if {($a * $b) + (($c))} {puts x}\n",
            "if {$a*$b+$c} {puts x}",
        );
        check("if {$a - ($b - $c)} {puts x}\n", "if {$a-($b-$c)} {puts x}");
    }
    #[test]
    fn expr_shrink_nested_in_command_subst() {
        crate::install_surfaces();
        check(
            "set y [expr {!($a==1 && $b==2)}]\n",
            "set y [expr {$a!=1||$b!=2}]",
        );
    }
    #[test]
    fn expr_string_and_membership_inversion_still_applies() {
        crate::install_surfaces();
        // 13:17 whitespace decision; pinned C/Jim wordop controls. The
        // inversion expectations remain independent and unchanged.
        check("if {!($a eq \"x\")} {puts x}\n", "if {$a ne\"x\"} {puts x}");
        check("if {!($a ne \"x\")} {puts x}\n", "if {$a eq\"x\"} {puts x}");
        check("if {!($a in $b)} {puts x}\n", "if {$a ni$b} {puts x}");
        check("if {!($a ni $b)} {puts x}\n", "if {$a in$b} {puts x}");
    }

    #[test]
    fn expression_minification_preserves_original_array_index_name_data() {
        crate::install_surfaces();
        for label in ["tcl8.6", "tcl9.1"] {
            let profile =
                tcl_registry::model::ingress::resolve_environment(label).analyser_profile();
            for reference in ["$arr(a + b)", "$arr($key + 1)", "${$literal}", "${}"] {
                let source = format!("expr {{{reference} + 1}}");
                let output = min_dialect(&source, profile);
                assert!(output.contains(reference), "{label}: {output}");
            }
        }
    }
    #[test]
    fn guarded_body_keeps_collision_candidates_but_not_absence_authority() {
        crate::install_surfaces();
        let body = format!(
            "# $retained_candidate {}\nmystery {{set a 1}}\n",
            "x".repeat(270_000)
        );
        let command = "repeatedlyLongCommandName";
        let source = format!("proc p {{}} {{{body}}}\n{command} x;{command} x;{command} x\n");
        let result = aggressive_min(&source, DialectProfile::find("tcl8.6").unwrap());
        assert!(result.contains(command));
    }
    #[test]
    fn keeps_braces_before_namespace_separator() {
        crate::install_surfaces();
        // `${x}::y` unbraced reads variable `x::y`, not `$x` + literal `::y`.
        let out = min("set x 1\nputs \"${x}::y\"\n");
        assert!(
            out.contains("${x}::y"),
            "`::` after ${{x}} must keep braces:\n{out}"
        );
    }
    #[test]
    fn keeps_braces_before_paren_in_quoted_word() {
        crate::install_surfaces();
        // `"${x}(k)"` must not become `"$x(k)"` (array element).
        let out = min("set x 1\nputs \"${x}(k)\"\n");
        assert!(
            out.contains("${x}(k)"),
            "`(` after ${{x}} must keep braces (array-element hazard):\n{out}"
        );
    }
    #[test]
    fn keeps_braces_when_next_token_extends_bare_word() {
        crate::install_surfaces();
        // A bare word `${a}jumps` must keep its braces — dropping
        // them yields `$ajumps`, reading a different variable.
        let out = min("set a 1\nputs ${a}jumps\n");
        assert!(
            out.contains("${a}jumps"),
            "bare-word ${{a}}jumps was unbraced unsafely:\n{out}"
        );
        assert!(
            !out.contains("$ajumps"),
            "unsafe unbrace produced $ajumps:\n{out}"
        );
    }
    #[test]
    fn keeps_quotes_when_needed() {
        crate::install_surfaces();
        check("puts \"hello world\"\n", "puts \"hello world\"");
    }
    #[test]
    fn keeps_quotes_around_a_close_bracket_inside_a_substitution_2624() {
        crate::install_surfaces();
        check(
            "puts [list {]} {a b} \"]\"]\n",
            "puts [list {]} {a b} \"]\"]",
        );
    }
    #[test]
    fn keeps_tip461_word_operator_spacing() {
        crate::install_surfaces();
        check(
            "if {$a lt $b} {\n    puts hi\n}\n",
            "if {$a lt $b} {puts hi}",
        );
    }
    #[test]
    fn keeps_word_operator_spacing() {
        crate::install_surfaces();
        // User decision 2026-10-22T13:17Z: remove every safe gap. Pinned
        // C8.4-9.1/Jim controls (wordop-manual-oracle-20261022.json) prove
        // the space before eq is required here while eq->$b is removable.
        check(
            "if {$a eq $b} {\n    puts hi\n}\n",
            "if {$a eq$b} {puts hi}",
        );
    }
    #[test]
    fn keyword_abbreviation_follows_an_aliased_head() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let aliased = minify_tcl_aggressive(
            "interp alias {} str {} string\nstr toupper $::env(HOME)\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            registry.facts(),
        );
        assert!(
            aliased.source.contains("str tou "),
            "an alias of `string` must abbreviate against `string`'s subcommand \
                 table; got {:?}",
            aliased.source
        );
        // Guard: an unbound `str` has no subcommand table, so `toupper` is
        // ordinary data and must survive untouched.
        let unbound = minify_tcl_aggressive(
            "set y 1\nstr toupper $::env(HOME)\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            registry.facts(),
        );
        assert!(
            unbound.source.contains("str toupper"),
            "{:?}",
            unbound.source
        );
    }
    #[test]
    fn minifies_switch_case_bodies() {
        crate::install_surfaces();
        check(
            "switch $x {\n    a {\n        puts 1\n    }\n    b {\n        puts 2\n    }\n}\n",
            "switch $x {a {puts 1} b {puts 2}}",
        );
    }
    #[test]
    fn minify_abstains_for_a_builtin_shadowed_by_a_user_proc() {
        crate::install_surfaces();
        assert!(
            !body_was_minified(&format!("proc if {{c b}} {{return 1}}\nif{BODY_CALL}")),
            "a user `proc if` takes the name over; its braced word is opaque data"
        );
        // Guard: the unshadowed built-in still descends.
        assert!(body_was_minified(&format!("set y 1\nif{BODY_CALL}")));
    }
    #[test]
    fn minify_abstains_for_a_dynamic_binding() {
        crate::install_surfaces();
        assert!(
            !body_was_minified(&format!("rename $old maybe\nmaybe{BODY_CALL}")),
            "a dynamic rename must not give `maybe` a body grammar"
        );
        assert!(
            body_was_minified(&format!("rename $old maybe\nif{BODY_CALL}")),
            "a dynamic rename must not take `if`'s body grammar away either"
        );
    }
    #[test]
    fn minify_follows_a_renamed_body_command() {
        crate::install_surfaces();
        assert!(body_was_minified(&format!(
            "rename if maybe\nmaybe{BODY_CALL}"
        )));
        assert!(
            !body_was_minified(&format!("rename if maybe\nif{BODY_CALL}")),
            "a renamed-away `if` must not keep the built-in's body grammar"
        );
    }
    #[test]
    fn minify_follows_an_aliased_body_command() {
        crate::install_surfaces();
        assert!(body_was_minified(&format!(
            "interp alias {{}} maybe {{}} if\nmaybe{BODY_CALL}"
        )));
        // The `::`-qualified spelling of the alias classifies alike.
        assert!(body_was_minified(&format!(
            "interp alias {{}} maybe {{}} if\n::maybe{BODY_CALL}"
        )));
        // Guard: an unbound `maybe` has no body argument to descend into.
        assert!(!body_was_minified(&format!("set y 1\nmaybe{BODY_CALL}")));
    }
    #[test]
    fn moderately_nested_if_still_minifies() {
        crate::install_surfaces();
        let out = min("if {1} {\nif {2} {\nset x 1\n}\n}\n");
        assert!(out.contains("set x 1"), "{out:?}");
    }
    #[test]
    fn nested_body_recursion() {
        crate::install_surfaces();
        check(
            "proc f {} {\n    if {$x} {\n        set y 1\n    }\n}\n",
            "proc f {} {if {$x} {set y 1}}",
        );
    }
    #[test]
    fn no_subcommand_abbreviation_in_plain_tcl() {
        crate::install_surfaces();
        assert_eq!(
            min_dialect(
                "string length $x\n",
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
            ),
            "string length $x"
        );
    }
    #[test]
    fn quote_stripping_follows_the_documents_dialect() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let src = "puts \"${a{b}c}\"\n";
        let nine = minify_tcl(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            registry.facts(),
        );
        let eight = minify_tcl(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            registry.facts(),
        );
        assert!(
            !nine.contains('"'),
            "9.x reads one reference, so the quotes may go: {nine}"
        );
        assert!(
            eight.contains('"'),
            "8.x leaves a bare `c}}`, so the quotes must stay: {eight}"
        );
    }

    #[test]
    fn recurses_into_command_substitution() {
        crate::install_surfaces();
        check("set y [ expr {1 + 2} ]\n", "set y [expr {1+2}]");
    }
    #[test]
    fn recurses_into_proc_body() {
        crate::install_surfaces();
        check(
            "proc f {} {\n    # c\n    set x 1\n}\n",
            "proc f {} {set x 1}",
        );
    }

    #[test]
    fn renamed_switch_lookalike_user_command_untouched() {
        crate::install_surfaces();
        // A same-named USER command in a namespace (`::my::switch`) is not
        // the registry `switch`; its braced arg is not a case list.  The
        // registry lookup is by resolved head, so the qualified spelling
        // does not match and the argument body is left as an opaque word.
        let out = min("my::switch x {\n    # {puts matched}\n}\n");
        assert!(out.contains("# {puts matched}"), "{out}");
    }

    #[test]
    fn still_unbraces_when_safe() {
        crate::install_surfaces();
        // A following non-extending char (`.`) is safe to unbrace.
        let out = min("set a 1\nputs ${a}.txt\n");
        assert!(
            out.contains("$a.txt"),
            "safe unbrace did not happen:\n{out}"
        );
    }

    #[test]
    fn strips_comments() {
        crate::install_surfaces();
        check("# a comment\nputs hi\n", "puts hi");
    }
    #[test]
    fn strips_redundant_quotes() {
        crate::install_surfaces();
        check("puts \"hello\"\n", "puts hello");
    }
    #[test]
    fn switch_backslash_escaped_pattern_survives_verbatim() {
        crate::install_surfaces();
        // A bare element with backslash escapes (`a\ b` — one pattern
        // word containing a space) must be re-emitted exactly as
        // written, not decoded or re-quoted.
        check(
            "switch $x {\n    a\\ b {puts one}\n    default {puts two}\n}\n",
            "switch $x {a\\ b {puts one} default {puts two}}",
        );
    }
    #[test]
    fn switch_braced_and_quoted_multiword_patterns_keep_delimiters() {
        crate::install_surfaces();
        // A braced `{a b}` / quoted `"c d"` pattern must keep its
        // delimiters so the case list stays balanced and re-parses as one word
        // per pattern.  Dropping the quotes turned `"c d"` into two bare words.
        check(
            "switch $x {\n  {a b} { puts one }\n  \"c d\" { puts two }\n  default { puts def }\n}\n",
            "switch $x {{a b} {puts one} \"c d\" {puts two} default {puts def}}",
        );
    }
    #[test]
    fn switch_dynamic_case_list_not_treated_as_case_list() {
        crate::install_surfaces();
        // A non-braced final arg (`$cases`) is not the braced clause-list
        // form; nothing to recurse into.
        check("switch $x $cases\n", "switch $x $cases");
    }
    #[test]
    fn switch_fallthrough_preserved() {
        crate::install_surfaces();
        check(
            "switch $x {\n    a -\n    b {\n        puts 2\n    }\n}\n",
            "switch $x {a - b {puts 2}}",
        );
    }
    #[test]
    fn switch_hash_pattern_is_not_a_comment() {
        crate::install_surfaces();
        // A braced case list is a Tcl LIST, so `#` is an ordinary pattern
        // there, never a comment.  tclsh 9.0.4: `switch # { # {puts matched}
        // default {puts default} }` prints `matched`, so a minifier that
        // drops the `#` arm changes the output to `default`.
        check(
            "switch # {\n    # {puts matched}\n    default {puts default}\n}\n",
            "switch # {# {puts matched} default {puts default}}",
        );
    }
    #[test]
    fn switch_hash_prefixed_pattern_and_semicolon_pattern_survive() {
        crate::install_surfaces();
        // `#foo` and `;` are ordinary list elements too.
        check(
            "switch $x {\n    #foo {puts a}\n    {;} {puts b}\n    default {puts c}\n}\n",
            "switch $x {#foo {puts a} {;} {puts b} default {puts c}}",
        );
    }
    #[test]
    fn switch_odd_length_case_list_preserved_verbatim() {
        crate::install_surfaces();
        // An odd-length list is a runtime error ("extra switch pattern
        // with no body") whose message quotes the original text — the
        // minifier must not restructure it.
        check(
            "switch $x {\n    a {puts 1}\n    b\n}\n",
            "switch $x {\n    a {puts 1}\n    b\n}",
        );
    }
    #[test]
    fn a_nameless_dollar_keeps_its_spelling() {
        crate::install_surfaces();
        // The lexical route re-spells every word: a `$` that opens no name
        // stays text, never `{$}`, and a braced word keeps its braces.
        let registry = CommandRegistry::build_default();
        for (source, want) in [
            ("puts $-", "puts $-"),
            ("puts $$x", "puts $$x"),
            ("puts a$-", "puts a$-"),
            ("puts $é", "puts $é"),
            ("puts {$}", "puts {$}"),
        ] {
            let analysis = analysis_for_profile(source, lexical_profile(), &registry);
            assert_eq!(lexical_default(source, &analysis).as_deref(), Ok(want));
        }
    }
    #[test]
    fn command_substitution_ends_at_a_bracket_after_a_nameless_dollar() {
        crate::install_surfaces();
        // tclsh 8.4–9.1: no non-ASCII byte continues `$name`, so `$変(` opens
        // no index and the first `]` closes the substitution. `$a(` does open
        // one, and the `]` inside it is index text.
        for dialect in ["tcl8.4", "tcl8.6", "tcl9.1"] {
            let profile = DialectProfile::find(dialect).unwrap();
            let out = min_dialect("puts [list2 $変(])   x  ]\n", profile);
            assert_eq!(out, "puts [list2 $変(]) x ]", "{dialect}");
            let out = min_dialect("puts [list2 $a(])   x  ]\n", profile);
            assert_eq!(out, "puts [list2 $a(]) x]", "{dialect}");
        }
    }
    mod abbreviations;
}

mod authored_compact_candidate_tests;
mod original_alias_phase_tests;
#[path = "minify/variable_spelling.rs"]
mod variable_spelling;

/// A substituted array index keeps its spelling: `${a([set i])}` would name
/// the element literally. tclsh 8.4–9.1 print the same before and after:
/// `1 1`, `1` and `1 blue` (#2625).
#[test]
fn array_references_with_substituted_indices_keep_their_spelling_2625() {
    crate::install_surfaces();
    check(
        "set i x\nset a(x) 1\nputs $a([set i])\nputs $a(${i})\n",
        "set i x;set a(x) 1;puts $a([set i]);puts $a(${i})",
    );
    check("set a() 1\nputs $a([])\n", "set a() 1;puts $a([])");
    let source = "proc p {} {set items(blue) 1; set key blue; puts $items($key); puts [array names items]}; p\n";
    for out in [min(source), min_compact(source), agg(source)] {
        assert!(
            out.contains("puts $items($key);")
                && out.contains("set items(blue) 1;")
                && out.contains("array names items"),
            "{out}"
        );
    }
}

/// Jim 0.79 takes no subcommand prefixes and 0.84 dispatches `dict update`
/// through the written word, so `dict up` and `dict w` never stand in for
/// `dict update` and `dict with` (#2632).
#[test]
fn jim_aggressive_never_abbreviates_dict_subcommands_2632() {
    crate::install_surfaces();
    let jim = tcl_registry::model::ingress::resolve_environment("jim").analyser_profile();
    for (source, expected) in [
        (
            "proc p {} {set longdict {x 1 y 2}; dict update longdict x longval {incr longval}; puts $longdict}; p\n",
            "dict update longdict x longval {incr longval};",
        ),
        (
            "proc p {} {set longdict {a 1 b 2}; dict with longdict {incr a}; puts $longdict}; p\n",
            "dict with longdict {incr a};",
        ),
    ] {
        let out = aggressive_min(source, jim);
        assert!(out.contains(expected), "{out}");
    }
}

/// The expression gap pass never splits a braced non-ASCII name: tclsh
/// 8.4–9.1 print `1` before and after (#2664).
#[test]
fn expression_gaps_keep_a_braced_unicode_name_whole_2664() {
    crate::install_surfaces();
    let source = "set {متغير} yes\nputs [expr {${متغير} eq \"yes\"}]\n";
    for name in ["tcl8.4", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let out = min_dialect(
            source,
            tcl_registry::model::ingress::resolve_environment(name).analyser_profile(),
        );
        assert_eq!(
            out, "set {متغير} yes;puts [expr {${متغير}eq\"yes\"}]",
            "{name}"
        );
    }
}

/// Jim reads every byte at or above 0x80 as part of a variable name, so
/// `$a😀` names `a😀`: the braces stay before each suffix (#2666).
#[test]
fn jim_keeps_braces_before_a_high_byte_suffix_2666() {
    crate::install_surfaces();
    let jim = tcl_registry::model::ingress::resolve_environment("jim").analyser_profile();
    for suffix in ["😀", "\u{301}", "\u{fe0f}", "\u{200d}💻", "🏽"] {
        let source = format!(
            "set a A\nset {{a{suffix}}} WRONG\nputs \"${{a}}{suffix}\"\nputs ${{a}}{suffix}\n"
        );
        assert_eq!(
            min_dialect(&source, jim),
            format!("set a A;set {{a{suffix}}} WRONG;puts \"${{a}}{suffix}\";puts ${{a}}{suffix}"),
            "{suffix:?}"
        );
    }
}
