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

//! Moved from `tcl-compiler/src/dynamic_names/tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::dynamic_names::*;
use tcl_lexer::LexerConfig;
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;

fn barrier_for(src: &str) -> DynamicNameBarrier {
    barrier_for_dialect(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    )
}

/// The barrier for `src` analysed **as** `dialect` — registry, lexer
/// config, and expression grammar all that dialect's, which is the
/// configuration a real host builds.
fn barrier_for_dialect(
    src: &str,
    dialect: &'static tcl_dialect::DialectProfile,
) -> DynamicNameBarrier {
    let registry = tcl_registry::model::ingress::static_context_for_profile(dialect).commands();
    let cu = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        src,
        registry.facts(),
        false,
        dialect,
    );
    let fu = cu.procedures.values().next().unwrap_or(&cu.top_level);
    dynamic_name_barrier(
        &fu.cfg,
        registry.facts(),
        lexer_config_for(registry.facts()),
    )
}

#[test]
fn a_captured_literal_name_is_not_a_source_substitution() {
    crate::install_surfaces();
    let literal = barrier_for("interp alias {} assign {} set {$n}\nproc f {} {assign VALUE}");
    assert!(
        !literal.writes,
        "captured $n is a literal variable name: {literal:?}"
    );
    let dynamic = barrier_for("proc f {n} {set $n VALUE}");
    assert!(dynamic.writes, "the original dynamic name remains a hazard");
}

#[test]
fn a_computed_head_uses_its_retained_handler_for_name_hazards() {
    crate::install_surfaces();
    let barrier = barrier_for("proc f {name} {set operation array; $operation set $name {x 1}}");
    assert!(barrier.writes);
    assert!(!barrier.destroys);
    let unrelated = barrier_for("proc f {array name} {$array set $name {x 1}}");
    assert!(
        !unrelated.writes,
        "a variable name cannot donate array roles"
    );
}

/// The barrier reads the call's template-word plan: a computed
/// template reads any name only when variable or command substitution
/// runs over it, so `subst -nocommands -novariables $t` no longer blinds
/// every read, while `subst -novariables $t` still does — its `[set x]`
/// reads `x` (tclsh 8.4 to 9.1: `proc f {t} {set x 1; return [subst
/// -novariables $t]}; f {[set x]}` is `1`, and removing the `set` as a
/// dead store makes it raise) — as `subst -nocommands $t` and `subst $t`
/// do; a braced template's `[…]` region is script in this frame and is
/// scanned as such.
#[test]
fn a_computed_template_blinds_reads_while_it_substitutes() {
    crate::install_surfaces();
    let off = barrier_for("proc f {t} { return [subst -nocommands -novariables $t] }\n");
    assert!(!off.reads, "no variable of the template is read");
    assert!(barrier_for("proc f {t} { return [subst -novariables $t] }\n").reads);
    assert!(barrier_for("proc f {t} { return [subst -nocommands $t] }\n").reads);
    assert!(barrier_for("proc f {t} { return [subst $t] }\n").reads);
    assert!(
        barrier_for("proc f {n} { return [subst {x[set $n]}] }\n").reads,
        "the region's own dynamic read"
    );
}

/// The soundness pin: a dynamic write inside a shape whose word
/// boundaries are dialect-dependent still raises the write flag.
#[test]
fn a_dynamic_write_raises_the_barrier_under_every_dialect() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl8.4", "f5-irules"] {
        let b = barrier_for_dialect(
            "proc f {n} { set $n 1; return ok }\n",
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        assert!(b.writes, "`set $n 1` is a dynamic write under {dialect}");

        // …and through a `[…]` substitution, which is where the barrier
        // walk re-splits script text itself.
        let b = barrier_for_dialect(
            "proc f {n} { set out {}; lappend out [set $n 1]; return $out }\n",
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        assert!(b.writes, "nested dynamic write missed under {dialect}");
    }
}

/// TN control: a brace-literal name is static under every dialect, so the
/// dialect threading cannot be over-applied into blanket blindness.
#[test]
fn a_literal_name_stays_clear_under_every_dialect() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl8.4", "f5-irules"] {
        let b = barrier_for_dialect(
            "proc f {} { set {$n} 1; return ok }\n",
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        assert!(b.is_clear(), "{dialect}: got {b:?}");
    }
}

/// TN control: a fully spelled-out `incr` names one variable,
/// and a computed array *element* (`incr a($i)`) is not a computed
/// *name* — the array is named statically, the same line
/// [`names_a_dynamic_variable`] draws for `set` — so neither shape may
/// blind a function that computes nothing.
#[test]
fn a_spelled_out_incr_stays_clear_under_every_dialect() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl8.6", "tcl8.4", "f5-irules"] {
        for body in ["incr x", "incr a($i)", "incr x 1"] {
            let b = barrier_for_dialect(
                &format!("proc f {{i}} {{ set x 0; {body}; return ok }}\n"),
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(b.is_clear(), "{dialect}: `{body}` got {b:?}");
        }
    }
}

/// TN control: a fully spelled-out `set` names one variable, so
/// the gate must not blind a function that computes nothing.  The array
/// element with a computed *key* is the near miss — its array is named
/// statically, which is the line [`names_a_dynamic_variable`] draws.
#[test]
fn a_spelled_out_set_stays_clear_under_every_dialect() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl8.6", "tcl8.4", "f5-irules"] {
        for body in ["set x 1", "set a($i) 1", "set x 1; set y $x"] {
            let b = barrier_for_dialect(
                &format!("proc f {{i}} {{ {body}; return ok }}\n"),
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(b.is_clear(), "{dialect}: `{body}` got {b:?}");
        }
    }
}

/// The discriminating case, and the reason the config is threaded at all:
/// a `{*}` welded to a braced name.  Under **tcl8.4** there is no
/// expansion, so the word is the computed name `*$n` and the `[…]` holds a
/// dynamic write; read under the default (8.5+) grammar the very same text
/// is an expansion marker plus the brace-literal name `{$n}`, which is
/// *static* — so a barrier computed from a differently-configured
/// tokenisation reports "no dynamic write" for a script that has one, and
/// SCCP then propagates constants across it.
#[test]
fn an_84_expansionless_name_word_is_still_a_dynamic_write() {
    crate::install_surfaces();
    let b = barrier_for_dialect(
        "proc f {n} { set out [list [set {*}{$n} 1]]; return $out }\n",
        tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
    );
    assert!(
        b.writes,
        "`{{*}}{{$n}}` names `*$n` under 8.4 — a computed name; got {b:?}",
    );
}

/// The 9.0 grammar reaches the same answer by a different path: `{*}$n`
/// really is an expansion there, so the word is a plain `$n` substitution
/// and `set` is not specialised at all.  Pinned so the expansionless gate
/// cannot be credited with this result, or quietly change it.
#[test]
fn an_expanded_computed_name_statement_still_raises_the_write_barrier() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl8.6"] {
        let b = barrier_for_dialect(
            "proc f {n} { set {*}$n 1; return ok }\n",
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        assert!(
            b.writes,
            "{dialect}: expanded `{{*}}$n` write missed; got {b:?}"
        );
    }
}

#[test]
fn an_expansion_after_a_fixed_name_does_not_make_the_name_dynamic() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl8.6"] {
        for body in [
            "set fixed {*}$n",
            "set {*}{fixed} VALUE",
            "set fixed VALUE EXTRA",
        ] {
            let b = barrier_for_dialect(
                &format!("proc f {{n}} {{ {body}; return ok }}\n"),
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(b.is_clear(), "{dialect}: `{body}` got {b:?}");
        }
    }
}

/// The same expansionless `{*}` word as a *statement* of its own, not
/// buried in a `[…]` the text walk re-segments.
///
/// Under 8.4 / iRules `set {*}$n 1` is the literal `*` welded to `$n`: a
/// computed name.  Specialising it to `AssignConst`, whose name is static
/// by contract, would keep [`scan_statement`] from looking at it and leave
/// the write barrier down — freeing the value-motion passes to move stores
/// across a write that can land on any name.
#[test]
fn an_expansionless_computed_name_statement_raises_the_write_barrier() {
    crate::install_surfaces();
    let b = barrier_for_dialect(
        "proc f {n} { set {*}$n 1; return ok }\n",
        tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
    );
    assert!(
        b.writes,
        "tcl8.4: `set {{*}}$n 1` names `*$n` — a computed name; got {b:?}",
    );
    // F5 reclassification (measurements §1/§3 row 6): under the fork's
    // implicit word break `{*}$n` is TWO words — the literal `*` and
    // `$n` — so there is no welded computed name here any more; the
    // genuinely computed spelling still raises the barrier.
    let b = barrier_for_dialect(
        "proc f {n} { set x$n 1; return ok }\n",
        tcl_dialect::DialectProfile::irules(),
    );
    assert!(
        b.writes,
        "f5-irules: `set x$n 1` is a computed name; got {b:?}",
    );
}

#[test]
fn brace_quoted_destroy_target_is_not_a_barrier() {
    crate::install_surfaces();
    let b = barrier_for("proc f {} { unset {$n}; return ok }\n");
    assert!(b.is_clear(), "got {b:?}");
}

#[test]
fn brace_quoted_read_target_is_not_a_barrier() {
    crate::install_surfaces();
    let b = barrier_for("proc f {} { return [set {$n}] }\n");
    assert!(b.is_clear(), "got {b:?}");
}

#[test]
fn brace_quoted_write_target_is_not_a_barrier() {
    crate::install_surfaces();
    let b = barrier_for("proc f {} { set {$n} 1; return ok }\n");
    assert!(
        b.is_clear(),
        "`set {{$n}} 1` names the literal variable `$n`, so nothing is \
computed; got {b:?}"
    );
}

/// The bracket-depth cap protects the native stack, but it
/// cannot certify that the unread suffix has no dynamic variable access.
/// The source mutation is deliberately under the cap boundary: replacing
/// the dynamic `set $name` with a literal `set x` must not make a bounded
/// scan claim either source is fully known.
#[test]
fn bracket_depth_exhaustion_fails_closed_for_dynamic_name_facts() {
    crate::install_surfaces();
    let nest = |leaf: &str| {
        let mut text = leaf.to_owned();
        for _ in 0..=MAX_BRACKET_TEXT_DEPTH.0 {
            text = format!("[list {text}]");
        }
        text
    };
    let dynamic = barrier_for(&format!(
        "proc f {{name}} {{ set sink {}; return ok }}\n",
        nest("[set $name 2]")
    ));
    let literal = barrier_for(&format!(
        "proc f {{}} {{ set sink {}; return ok }}\n",
        nest("[set x 2]")
    ));
    assert_eq!(dynamic, DynamicNameBarrier::OPAQUE_SCRIPT, "{dynamic:?}");
    assert_eq!(literal, DynamicNameBarrier::OPAQUE_SCRIPT, "{literal:?}");
}

/// The dialect-dependent word shapes themselves: a `}{` weld (which only
/// an iRule splits) and a `{*}` (which only 8.5+ expands), each wrapped
/// around a nested dynamic write.  Whichever way the words fall, the
/// write inside the `[…]` is still there and the barrier must find it —
/// this is the walk re-splitting script text under the document's own
/// config.
#[test]
fn dialect_specific_word_shapes_do_not_hide_a_dynamic_write() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl8.4", "f5-irules"] {
        for body in [
            "set out [list {a}{b} [set $n 1]]",
            "set out [list {*}$n [set $n 1]]",
            "set out [concat {a}{b} {*}$n [set $n 1]]",
        ] {
            let b = barrier_for_dialect(
                &format!("proc f {{n}} {{ {body}; return $out }}\n"),
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(b.writes, "{dialect}: `{body}` hides a dynamic write");
        }
    }
}

#[test]
fn dynamic_array_set_is_a_write_barrier() {
    crate::install_surfaces();
    let b = barrier_for("proc f {n} { array set $n {x 1} }\n");
    assert!(b.writes);
    let literal = barrier_for("proc f {} { array set table {x 1} }");
    assert!(
        !literal.writes,
        "the selected handler's literal destination does not blind every name"
    );
}

#[test]
fn dynamic_name_in_a_branch_condition_is_seen() {
    crate::install_surfaces();
    let b = barrier_for("proc f {n} { if {[set $n] eq {}} { return empty }; return full }\n");
    assert!(b.reads);
}

#[test]
fn dynamic_name_nested_in_a_command_substitution_is_seen() {
    crate::install_surfaces();
    let b = barrier_for("proc f {n} { set out {}; lappend out [set $n]; return $out }\n");
    assert!(b.reads, "the dynamic read sits inside a `[…]` argument");
}

#[test]
fn dynamic_one_arg_set_sets_the_read_flag_only() {
    crate::install_surfaces();
    let b = barrier_for("proc f {n} { return [set $n] }\n");
    assert!(b.reads, "`[set $n]` is a dynamic read");
    assert!(!b.writes);
    assert!(!b.destroys);
}

#[test]
fn dynamic_set_sets_the_write_flag_only() {
    crate::install_surfaces();
    let b = barrier_for("proc f {n} { set $n 1; return ok }\n");
    assert!(b.writes, "`set $n 1` is a dynamic write");
    assert!(!b.reads);
    assert!(!b.destroys);
}

#[test]
fn dynamic_subst_template_sets_the_read_flag() {
    crate::install_surfaces();
    let b = barrier_for("proc f {t} { return [subst $t] }\n");
    assert!(b.reads, "`subst $t` can dereference any name");
}

#[test]
fn dynamic_unset_sets_the_destroy_flag_only() {
    crate::install_surfaces();
    let b = barrier_for("proc f {n} { unset $n; return ok }\n");
    assert!(b.destroys, "`unset $n` is a dynamic destroy");
    assert!(!b.writes);
}

#[test]
fn fallback_role_scan_distinguishes_unknown_options_from_ordinary_values() {
    crate::install_surfaces();
    // Each body is the only command of its proc, so the proc's barrier is
    // the command's.
    assert_eq!(
        barrier_for("proc f {option} {regsub $option x x value target}"),
        DynamicNameBarrier::OPAQUE_SCRIPT,
        "a computed switch cannot be treated as literal source spelling"
    );
    assert!(barrier_for("proc f {value} {set {$name} $value}").is_clear());
    assert_eq!(
        barrier_for("proc f {body} {uplevel {0} $body}"),
        DynamicNameBarrier::OPAQUE_SCRIPT,
        "the quoted zero still selects the current frame"
    );
    let quoted_option = barrier_for("proc f {} {regsub {-nocase} x x value target}");
    assert!(quoted_option.is_clear(), "{quoted_option:?}");
}

/// `incr $n` is a computed name, not a literal target.  Specialising it
/// to `Statement::Incr { name: "${n}" }`, whose name is static by
/// contract, would keep [`scan_statement`]'s `Incr` arm — which reads no
/// word text at all — from looking at it and leave the write barrier down,
/// freeing the value-motion passes to move stores across a write that can
/// land on any name. Unlike the `{*}$n` shape, a bare `$n` substitutes
/// under every grammar, so all four dialects see the same computed name.
#[test]
fn incr_of_a_computed_name_raises_the_write_barrier() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "f5-irules", "tcl8.6", "tcl9.0"] {
        let b = barrier_for_dialect(
            "proc f {n} { incr $n; return ok }\n",
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        assert!(
            b.writes,
            "{dialect}: `incr $n` names `$n` — a computed name; got {b:?}",
        );
    }
}

#[test]
fn literal_head_with_a_computed_name_still_raises_the_write_flag() {
    crate::install_surfaces();
    // TN control: the same argument shape under a *literal* head is the
    // genuine dynamic write.
    let b = barrier_for("proc f {n} { set $n 1; return ok }\n");
    assert!(b.writes, "got {b:?}");
}

#[test]
fn literal_subst_template_is_not_a_barrier() {
    crate::install_surfaces();
    let b = barrier_for("proc f {} { set a 1; return [subst {$a}] }\n");
    assert!(b.is_clear(), "a literal template names its reads");
}

#[test]
fn original_substitution_name_effects_keep_native_child_receipts() {
    crate::install_surfaces();
    assert!(barrier_for("set x [list]; lappend x a; puts $x").is_clear());
    assert!(barrier_for("set x {[set $name 2]}; puts $x").is_clear());
    assert!(barrier_for("set {name[} DATA; puts ${name[}").is_clear());
    assert!(barrier_for("puts [list [set $name 2]]").writes);
    assert!(barrier_for("set x [unknown_child]").reads);
    assert!(barrier_for("set x $a([set $name 2])").writes);
}

#[test]
fn plain_proc_has_no_barrier() {
    crate::install_surfaces();
    assert!(barrier_for("proc f {} { set a 1; return $a }\n").is_clear());
}

#[test]
fn substituted_command_head_raises_no_flag() {
    crate::install_surfaces();
    // The head's content spelling is `set`, but `string length foo` is
    // what runs. Resolving the lookalike would answer for a command that
    // never executes, so the call contributes nothing — see the module
    // docs for why it raises no flag either.
    let b = barrier_for("proc f {set n} { $set $n 1; return ok }\n");
    assert!(
        b.is_clear(),
        "a computed head is an unknown command, not a computed name; got {b:?}"
    );
}

#[test]
fn supplied_logical_name_patterns_require_an_actual_authored_c_policy() {
    // naming.core.original-dynamic-name-value-purpose
    // docs/design/analysis/name-resolution-proofs/core-original-dynamic-name-value-purpose.md
    use tcl_binding::registry_invocation::InvocationMetadataContext;
    use tcl_model::input::ResolvedAnalysisInput;
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::projected_from_point(
        "explicit-pattern-logical-grammar",
        &[],
        "Logical grammar only",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    )
    .intern();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        LexerConfig::for_profile(Some(profile)),
    );
    assert!(input.has_logical_source_name_context());
    assert!(
        tcl_native_model::InvocationDialect::of_profile(profile)
            .authored_name_policy()
            .is_none()
    );
    let metadata = InvocationMetadataContext::for_source_input(
        input.borrowed_context_registry().commands().facts(),
        &input,
        input.lexer_config(),
        Some(profile),
    );
    assert!(metadata.is_some());
    assert_eq!(
        source_name_pattern_can_spell(
            "::other::$n",
            "::ns::v",
            SourceNamePatternPurpose::VariableRoot,
            metadata
        ),
        None
    );
}

#[test]
fn supplied_name_patterns_do_not_borrow_native_hosted_or_display_identity() {
    // naming.core.original-dynamic-name-value-purpose
    // docs/design/analysis/name-resolution-proofs/core-original-dynamic-name-value-purpose.md
    use tcl_binding::registry_invocation::InvocationMetadataContext;
    use tcl_diagnostics::analyser::Analyser;
    use tcl_registry::model::semantic::SemanticContext;
    crate::install_surfaces();
    let purpose = SourceNamePatternPurpose::VariableRoot;
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jim",
        "f5-irules",
    ] {
        let analysis = tcl_irules::analyser().analyse("set value 1", dialect);
        let input = analysis.resolved_input.as_ref().unwrap();
        let metadata = InvocationMetadataContext::for_source_input(
            input.borrowed_context_registry().commands().facts(),
            input,
            input.lexer_config(),
            Some(input.unit_profile()),
        );
        assert!(
            metadata.is_some(),
            "actual metadata remains independently available: {dialect}"
        );
        assert_eq!(
            source_name_word_is_dynamic("a($key)", purpose, metadata),
            None,
            "{dialect}"
        );
        assert_eq!(
            source_name_pattern_can_spell("::other::$n", "::ns::v", purpose, metadata),
            None,
            "{dialect}"
        );
    }
    let analysis = tcl_irules::analyser().analyse("set value 1", "tcl");
    let input = analysis.resolved_input.as_ref().unwrap();
    let supplied_availability = input.borrowed_context_registry().into();
    let standalone = SemanticContext::for_profile(input.unit_profile()).into();
    for metadata in [None, Some(supplied_availability), Some(standalone)] {
        assert_eq!(
            source_name_word_is_dynamic("a($key)", purpose, metadata),
            None
        );
        assert_eq!(
            source_name_pattern_can_spell("::other::$n", "::ns::v", purpose, metadata),
            None
        );
        assert_eq!(
            source_name_pattern_can_spell("v", "::captured::display", purpose, metadata),
            None
        );
    }
    let foreign = tcl_registry::CommandRegistry::build_default();
    assert!(
        InvocationMetadataContext::for_source_input(
            foreign.facts(),
            input,
            input.lexer_config(),
            Some(input.unit_profile()),
        )
        .is_none()
    );
}

#[test]
fn supplied_name_patterns_keep_variable_root_and_namespace_name_purposes() {
    // naming.core.original-dynamic-name-value-purpose
    // docs/design/analysis/name-resolution-proofs/core-original-dynamic-name-value-purpose.md
    // Conditional Logical source coordinates, independent of target/edit identity.
    use SourceNamePatternPurpose::{NamespaceName, VariableRoot};
    use tcl_binding::registry_invocation::InvocationMetadataContext;
    use tcl_diagnostics::analyser::Analyser;
    crate::install_surfaces();
    let analysis = tcl_irules::analyser().analyse("set value 1", "tcl");
    let input = analysis.resolved_input.as_ref().unwrap();
    let metadata = InvocationMetadataContext::for_source_input(
        input.borrowed_context_registry().commands().facts(),
        input,
        input.lexer_config(),
        Some(input.unit_profile()),
    );
    for purpose in [VariableRoot, NamespaceName] {
        assert_eq!(
            source_name_pattern_can_spell("a:::$x:b", "::a::b", purpose, metadata),
            Some(true)
        );
        assert_eq!(
            source_name_pattern_can_spell("a:::$x:b", "::a::OTHER", purpose, metadata),
            Some(false)
        );
    }
    assert_eq!(
        source_name_word_is_dynamic("a($key)", VariableRoot, metadata),
        Some(false)
    );
    assert_eq!(
        source_name_word_is_dynamic("a($key", VariableRoot, metadata),
        Some(true)
    );
    assert_eq!(
        source_name_word_is_dynamic("a($key)", NamespaceName, metadata),
        Some(true)
    );
    for (word, coordinate, expected) in [
        ("::other::$n", "::ns::v", false),
        ("${prefix}::v", "::ns::v", true),
        ("a($key", "::ns::a(TAIL", true),
        ("a($key)", "::ns::a(TAIL", false),
        ("v", "::ns::v", true),
    ] {
        assert_eq!(
            source_name_pattern_can_spell(word, coordinate, VariableRoot, metadata),
            Some(expected),
            "{word}"
        );
    }
    assert_eq!(
        source_name_pattern_can_spell("::ns::a($key)", "::ns::a(TAIL)", NamespaceName, metadata),
        Some(true)
    );
    assert_eq!(
        source_name_pattern_can_spell("::ns::a($key)", "::ns::a(TAIL)", VariableRoot, metadata),
        Some(false)
    );
}

#[test]
fn unbraced_substituted_target_still_raises_the_write_flag() {
    crate::install_surfaces();
    // TN control for the three above: dropping the braces restores the
    // barrier, so the brace check cannot be over-applied.
    let b = barrier_for("proc f {n} { set $n 1; return ok }\n");
    assert!(b.writes, "`set $n 1` is still a dynamic write; got {b:?}");
}
