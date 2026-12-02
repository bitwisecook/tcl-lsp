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

//! Moved from `tcl-compiler/src/const_subst.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::const_subst::*;
use tcl_dialect::TclVersion;
use tcl_registry::CommandRegistry;
use tcl_registry::TclType;
use tcl_registry::value_transfer::ExactValue;
use tcl_registry::value_transfer::RepresentationEvidence;

fn registry() -> &'static CommandRegistry {
    tcl_registry::default_registry()
}

fn ctx<'a>(
    registry: &'a CommandRegistry,
    trusts: &'a dyn Fn(&str) -> bool,
    lookup: &'a dyn Fn(&str) -> Option<String>,
) -> ConstSubstCtx<'a> {
    ConstSubstCtx {
        registry: registry.facts(),
        resolution_namespace: "::",
        namespace_context: None,
        version: None,
        defining_class: None,
        trusts,
        lookup_var: lookup,
        script_encoding: tcl_registry::value_transfer::ScriptEncoding::Auto,
    }
}

#[test]
fn range_folding_retains_the_actual_native_result_bytes() {
    crate::install_surfaces();
    let trust = |_: &str| true;
    let lookup = |_: &str| None;
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let supplied = tcl_registry::model::ingress::static_context_for(profile);
        let registry = supplied.commands();
        let dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
        let fold = ctx(registry, &trust, &lookup);
        assert_eq!(
            fold.fold_cmd_subst_in("lrange {x #value end} 1 1", dialect)
                .as_deref(),
            Some(if profile == "tcl8.4" {
                "#value"
            } else {
                "{#value}"
            }),
            "{profile}"
        );
        assert_eq!(
            fold.fold_cmd_subst_in("lrange {x a b} 8 end", dialect)
                .as_deref(),
            Some("")
        );
        assert!(
            fold.fold_cmd_subst_in("lrange {x a b} nope end", dialect)
                .is_none()
        );
    }
    assert!(
        ctx(registry(), &trust, &lookup)
            .fold_cmd_subst("lrange {x #value end} 1 1")
            .is_none()
    );
}

#[test]
fn folds_subcommand_dispatch() {
    crate::install_surfaces();
    let trust = |_: &str| true;
    let lookup = |_: &str| None;
    let c = ctx(registry(), &trust, &lookup);
    assert_eq!(
        c.fold_cmd_subst("namespace qualifiers ::tc::X").as_deref(),
        Some("::tc"),
    );
    assert_eq!(c.fold_cmd_subst("string length abc").as_deref(), Some("3"));
}

#[test]
fn actual_native_axes_select_the_fold_independently_of_catalogue_order() {
    crate::install_surfaces();
    let catalogue = CommandRegistry::build_default();
    let trust = |_: &str| true;
    let lookup = |_: &str| None;
    let fold = ctx(&catalogue, &trust, &lookup);
    let tcl = tcl_native_model::InvocationDialect::for_version(TclVersion::V9_0);
    let jim = tcl_native_model::InvocationDialect::of_profile(
        tcl_registry::model::ingress::resolve_environment("jim").analyser_profile(),
    );
    assert_eq!(
        fold.fold_cmd_subst_in("concat a b c", tcl).as_deref(),
        Some("a b c")
    );
    assert!(fold.fold_cmd_subst_in("concat a b c", jim).is_none());
    let reject = |_: &str| false;
    assert!(
        ctx(&catalogue, &reject, &lookup)
            .fold_cmd_subst_in("concat a b c", tcl)
            .is_none()
    );
    let mut unknown = tcl;
    unknown.native_family = None;
    unknown.core_point = None;
    unknown.tcl_version = None;
    assert!(fold.fold_cmd_subst_in("concat a b c", unknown).is_none());
}

#[test]
fn multiple_commands_decline_const_fold() {
    crate::install_surfaces();
    let trust = |_: &str| true;
    let lookup = |_: &str| None;
    let c = ctx(registry(), &trust, &lookup);
    assert_eq!(c.fold_cmd_subst("string cat a; string cat b"), None);
    // A separator after the sole command does not manufacture another
    // command and keeps the existing fold behaviour.
    assert_eq!(c.fold_cmd_subst("string length abc;").as_deref(), Some("3"));
}

#[test]
fn literal_word_reads_keep_original_scalar_names_and_refuse_array_roots() {
    crate::install_surfaces();
    // Original inputs: experiments/name-handling/oracles/literal-reference-names-20261014.
    let trust = |_: &str| true;
    let lookup = |name: &str| match name {
        "x" => Some("PLAIN".to_owned()),
        "{x}" => Some("WRAPPED".to_owned()),
        "cash$name" => Some("CASH".to_owned()),
        "" => Some("EMPTY".to_owned()),
        "arr" => Some("unrelated root value".to_owned()),
        _ => None,
    };
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let context = tcl_registry::model::ingress::static_context_for(profile);
        let current = ctx(context.commands(), &trust, &lookup);
        for (reference, value) in [("${cash$name}", "CASH"), ("${}", "EMPTY")] {
            assert_eq!(
                current.literal_words(&format!("list {reference}")),
                Some(vec!["list".to_owned(), value.to_owned()]),
                "{profile}: {reference}"
            );
        }
        for reference in ["${arr(k)}", "$arr(k)"] {
            assert_eq!(
                current.literal_words(&format!("list {reference}")),
                None,
                "{profile}: {reference}"
            );
        }
        assert_eq!(
            current.literal_words("list ${{x}}"),
            matches!(profile, "tcl9.0" | "tcl9.1")
                .then(|| vec!["list".to_owned(), "WRAPPED".to_owned()]),
            "{profile}"
        );
        assert_eq!(current.literal_words("list ${missing}"), None);
    }
}

#[test]
fn resolves_constant_vars_through_the_lookup() {
    crate::install_surfaces();
    let trust = |_: &str| true;
    let lookup = |name: &str| (name == "base").then(|| "::a::b".to_owned());
    let c = ctx(registry(), &trust, &lookup);
    assert_eq!(
        c.fold_cmd_subst("namespace qualifiers $base").as_deref(),
        Some("::a"),
    );
    // Unknown var → abstain.
    assert_eq!(c.fold_cmd_subst("namespace qualifiers $other"), None);
}

#[test]
fn untrusted_head_declines() {
    crate::install_surfaces();
    let trust = |name: &str| name != "namespace";
    let lookup = |_: &str| None;
    let c = ctx(registry(), &trust, &lookup);
    assert_eq!(c.fold_cmd_subst("namespace qualifiers ::tc::X"), None);
}

#[test]
fn nested_untrusted_head_declines_the_whole_fold() {
    crate::install_surfaces();
    // The nested `[list …]` is untrusted, so the outer `llength` must
    // not see a manufactured constant.
    let trust = |name: &str| name != "list";
    let lookup = |_: &str| None;
    let c = ctx(registry(), &trust, &lookup);
    assert_eq!(c.fold_cmd_subst("llength [list a b c]"), None);
    let trust_all = |_: &str| true;
    let c = ctx(registry(), &trust_all, &lookup);
    assert_eq!(
        c.fold_cmd_subst("llength [list a b c]").as_deref(),
        Some("3")
    );
}

#[test]
fn frame_fact_folds_only_with_a_proven_class() {
    crate::install_surfaces();
    let trust = |_: &str| true;
    let lookup = |_: &str| None;
    let mut c = ctx(registry(), &trust, &lookup);
    // No proven frame → abstain (a class-side method would raise).
    assert_eq!(c.fold_cmd_subst("self class"), None);
    c.defining_class = Some("::C");
    assert_eq!(c.fold_cmd_subst("self class").as_deref(), Some("::C"));
    // Chained through a nested sub in one step.
    assert_eq!(
        c.fold_cmd_subst("namespace qualifiers [self class]")
            .as_deref(),
        Some(""),
    );
}

#[test]
fn literal_escapes_decode_but_expansions_and_composites_bail() {
    crate::install_surfaces();
    let trust = |_: &str| true;
    let lookup = |_: &str| None;
    let c = ctx(registry(), &trust, &lookup);
    assert_eq!(
        c.fold_cmd_subst(r"string length a\tb").as_deref(),
        Some("3")
    );
    assert_eq!(c.fold_cmd_subst(r"format %s a\ b").as_deref(), Some("a b"));
    assert_eq!(c.fold_cmd_subst(r"format %s \{\}").as_deref(), Some("{}"));
    assert_eq!(
        c.fold_cmd_subst(r"format %s {a\tb}").as_deref(),
        Some(r"a\tb")
    );
    assert_eq!(
        c.fold_cmd_subst("format %s {a\\\n  b}").as_deref(),
        Some("a b")
    );
    assert_eq!(c.fold_cmd_subst("list {*}$xs"), None);
    assert_eq!(c.fold_cmd_subst("string length a$b"), None);
}

#[test]
fn literal_escape_decoding_uses_the_registry_profile() {
    crate::install_surfaces();
    let trust = |_: &str| true;
    let lookup = |_: &str| None;
    let profile_85 = tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile();
    let profile_86 = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let c85 = ctx(
        tcl_registry::model::ingress::static_context_for_profile(profile_85).commands(),
        &trust,
        &lookup,
    );
    let c86 = ctx(
        tcl_registry::model::ingress::static_context_for_profile(profile_86).commands(),
        &trust,
        &lookup,
    );

    assert_eq!(c85.fold_cmd_subst(r"format %s \x123").as_deref(), Some("#"));
    assert_eq!(
        c86.fold_cmd_subst(r"format %s \x123").as_deref(),
        Some("\u{12}3")
    );
}

/// A routed command folds through its route — the empty `split` is the
/// empty list (#2418) — and a byte array or an answer beyond ASCII stays
/// a call: the engine writes its answer back into a script, where a byte
/// array has no lossless spelling and 8.x reads text in the system
/// encoding.
#[test]
fn a_routed_command_folds_through_its_route_within_ascii() {
    crate::install_surfaces();
    let trust = |_: &str| true;
    let lookup = |_: &str| None;
    let c = ctx(registry(), &trust, &lookup);
    assert_eq!(c.fold_cmd_subst("split {}").as_deref(), Some(""));
    assert_eq!(c.fold_cmd_subst("split {a b}").as_deref(), Some("a b"));
    assert_eq!(
        c.fold_cmd_subst("file dirname a/b/c").as_deref(),
        Some("a/b")
    );
    assert_eq!(c.fold_cmd_subst("file dirname C:/a"), None);
    assert_eq!(c.fold_cmd_subst("binary format a3 abc"), None);
    assert_eq!(c.fold_cmd_subst("binary format c* {128 195 255}"), None);
    assert_eq!(c.fold_cmd_subst("format %c 233"), None);
    assert_eq!(c.fold_cmd_subst("format %c 65").as_deref(), Some("A"));
}

#[test]
fn head_may_fold_gates_cheaply() {
    crate::install_surfaces();
    let reg = registry();
    assert!(head_may_fold(reg.facts(), "namespace qualifiers ::a::b"));
    assert!(head_may_fold(reg.facts(), "string length abc"));
    assert!(head_may_fold(reg.facts(), "self class"));
    // `puts` has no fold surface; a dynamic head never folds.
    assert!(!head_may_fold(reg.facts(), "puts hi"));
    assert!(!head_may_fold(reg.facts(), "$cmd x"));
    assert!(!head_may_fold(reg.facts(), ""));
}

#[test]
fn resolved_substitution_retains_direct_result_evidence_and_legacy_text() {
    crate::install_surfaces();
    let fold = ctx(registry(), &|_| true, &|_| None);
    let direct = fold.fold_cmd_subst_resolved_exact("split {a b}").unwrap();
    assert_eq!(direct.value.bytes, "a b");
    assert_eq!(
        direct.value.representation,
        RepresentationEvidence::Constructed(TclType::List),
    );
    let _text = fold.fold_cmd_subst_resolved("split {a b}").unwrap();
    let legacy = fold
        .fold_cmd_subst_resolved_exact("namespace qualifiers ::tc::X")
        .unwrap();
    assert_eq!(legacy.value, ExactValue::utf8("::tc"));
}
