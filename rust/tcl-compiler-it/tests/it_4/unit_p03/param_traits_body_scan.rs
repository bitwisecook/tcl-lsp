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

//! Moved from `tcl-compiler/src/analyser/param_traits/tests/body_scan.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use std::collections::HashSet;
use tcl_compiler::analyser::param_traits::TraitScanEnv;
use tcl_compiler::analyser::param_traits::infer_param_traits;
use tcl_compiler::analyser::param_traits::infer_param_traits_deep;
use tcl_compiler::analyser::types::*;
use tcl_lexer::LexerConfig;
use tcl_registry::CommandRegistry;
use tcl_registry::model::DocumentCommandSurface;
use tcl_source::segment::segment_commands_with_offset_and_config;

/// Deep-pass helper that mirrors [`infer`] for ergonomics.
fn infer_deep(params: &[&str], body: &str) -> HashMap<String, HashSet<ProcArgTrait>> {
    infer_owned(params, body, true)
}

fn assert_trait(
    traits: &HashMap<String, HashSet<ProcArgTrait>>,
    param: &str,
    expected: ProcArgTrait,
) {
    let set = traits
        .get(param)
        .unwrap_or_else(|| panic!("no traits for {param}"));
    assert!(
        set.contains(&expected),
        "{param}: expected {expected:?}, got {set:?}",
    );
}

/// Retain an uncalled declaration with its exact formals and body source.
/// Successful own-body advice requires this receipt; no caller is invented.
fn infer(params: &[&str], body: &str) -> HashMap<String, HashSet<ProcArgTrait>> {
    infer_owned(params, body, false)
}

fn infer_owned(params: &[&str], body: &str, deep: bool) -> HashMap<String, HashSet<ProcArgTrait>> {
    with_receipt(params, body, |env| {
        if deep {
            infer_param_traits_deep(params, body, env)
        } else {
            infer_param_traits(params, body, env)
        }
    })
}

/// Run `scan` over the receipt [`infer`] retains for `body` declared with
/// exactly `params` as its formals.
fn with_receipt<R>(params: &[&str], body: &str, scan: impl FnOnce(TraitScanEnv<'_>) -> R) -> R {
    let registry = CommandRegistry::build_default();
    let formals = tcl_syntax::list::join_list(params);
    let source = tcl_syntax::list::join_list(["proc", "__trait_probe", &formals, body]);
    let identities = tcl_compiler::realm::document_realm_bindings(
        &source,
        tcl_dialect::DialectProfile::find("tcl9.0").unwrap(),
        registry.facts(),
    );
    let command = segment_commands_with_offset_and_config(&source, 0, LexerConfig::default())
        .pop()
        .unwrap();
    let script = identities
        .executed_script_for_word(command.argv.last().unwrap().span)
        .unwrap();
    assert_eq!(script.text.try_text().unwrap(), body);
    scan(TraitScanEnv {
        surface: DocumentCommandSurface::new(registry.facts(), None),
        config: LexerConfig::default(),
        identities: &identities,
        executed_source: Some(script),
        original_logical_body: None,
    })
}

#[test]
fn deep_pass_surfaces_eval_trait_inside_braced_body() {
    crate::install_surfaces();
    // `$body` is used inside a nested `foreach` body — the
    // shallow pass walks only top-level commands, so it
    // misses the trait.  The deep pass descends into the
    // braced `foreach` body and surfaces `Eval`.
    let body = "foreach item $items {\n  uplevel 1 $body\n}";
    let shallow = infer(&["items", "body"], body);
    let deep = infer_deep(&["items", "body"], body);
    // Shallow catches `items` (LoopList) but misses `body`.
    assert_trait(&shallow, "items", ProcArgTrait::LoopList);
    assert!(
        !shallow
            .get("body")
            .is_some_and(|s| s.contains(&ProcArgTrait::Eval)),
        "shallow pass should not surface nested Eval, got {shallow:?}",
    );
    // Deep catches both.
    assert_trait(&deep, "items", ProcArgTrait::LoopList);
    assert_trait(&deep, "body", ProcArgTrait::Eval);
}

#[test]
fn deep_pass_descends_through_multiple_levels() {
    crate::install_surfaces();
    // `$inner` is buried two levels deep: `if` → `while` →
    // `eval $inner`.  Shallow misses it; deep finds it.
    let body = "if {1} {\n  while {1} {\n    eval $inner\n  }\n}";
    let deep = infer_deep(&["inner"], body);
    assert_trait(&deep, "inner", ProcArgTrait::Eval);
}

#[test]
fn deep_pass_skips_dynamic_body_args() {
    crate::install_surfaces();
    // `if {1} $body` — the body is a `$var` reference,
    // not a braced literal.  The deep pass shouldn't try
    // to descend into it (we have no body text to scan);
    // the shallow pass already surfaces the `Body` trait
    // via the registry's role scan.  This pins that
    // contract: dynamic body args don't double-count.
    let body = "if {1} $body";
    let deep = infer_deep(&["body"], body);
    assert_trait(&deep, "body", ProcArgTrait::Body);
}

#[test]
fn deep_pass_matches_shallow_for_top_level_only_bodies() {
    crate::install_surfaces();
    // When there are no nested bodies, the deep pass
    // should return exactly what the shallow pass does.
    let body = "set $x 1\nupvar 1 $var local";
    let shallow = infer(&["x", "var"], body);
    let deep = infer_deep(&["x", "var"], body);
    assert_eq!(shallow, deep);
}

#[test]
fn deep_pass_empty_params_returns_empty_map() {
    crate::install_surfaces();
    let deep = infer_deep(&[], "foreach item $items { uplevel 1 $body }");
    assert!(deep.is_empty());
}

/// A scan environment over `registry` with no document declarations and
/// no document binding facts — what a bare-body unit test scans under.
fn env_for(registry: &CommandRegistry, config: LexerConfig) -> TraitScanEnv<'_> {
    TraitScanEnv {
        surface: DocumentCommandSurface::new(registry.facts(), None),
        config,
        executed_source: None,
        original_logical_body: None,
        identities: if registry.profile().is_some() {
            tcl_compiler::realm::CommandBindingRealm::none()
        } else {
            Box::leak(Box::new({
                tcl_compiler::realm::document_realm_bindings(
                    "",
                    tcl_dialect::DialectProfile::find("tcl9.0").expect("test native core"),
                    tcl_registry::default_registry().facts(),
                )
            }))
        },
    }
}

/// Depth coverage for the `apply` seam: `scan_deep`'s `apply`
/// (`ArgRole::LambdaLiteral`) handling must thread its own `depth + 1`
/// rather than re-enter `infer_param_traits_deep_with_config` — the
/// *public*, depth-0 entry point. Re-entering resets the *logical*
/// [`MAX_DEPTH`] counter to 0 on every `apply` boundary while the
/// *native* Rust call stack (`scan_deep` ↔
/// `infer_param_traits_deep_at_depth`) keeps growing one frame group per
/// level regardless — unboundedly, for however deep the input
/// alternates, so `MAX_DEPTH` (8) never bites.
///
/// 2000 alternating pairs (4000 real nesting levels) is far beyond
/// anything such a bypass would survive on a small-stack
/// thread; this must terminate cleanly, not hang or overflow the
/// stack — the same rationale as the big-stack helpers in
/// `analyser::commands::tests` / `lowering::tests` (`cargo test`'s
/// per-test thread has the same undersized default stack production hits).
#[test]
fn deep_pass_bounds_alternating_if_apply_nesting() {
    const PAIRS: usize = 2000;
    crate::install_surfaces();
    let mut body = String::from("puts leaf");
    for _ in 0..PAIRS {
        body = format!("if {{1}} {{ apply {{x {{ {body} }}}} 1 }}");
    }
    // With `depth` correctly threaded, an `if`/`apply` pair costs 2
    // logical levels, so real recursion stops at MAX_DEPTH (8) — a
    // handful of native frames regardless of PAIRS. This deliberately
    // runs on the *default* test-thread stack (no big-stack wrapper,
    // unlike the sibling tests in this file and in
    // `commands::tests`/`lowering::tests`): if the reset bug ever comes
    // back, real recursion runs all the way down through every one of
    // PAIRS × 2 levels again — verified locally, reverting just the
    // `depth + 1` fix below to `0` reliably overflows the stack and
    // aborts the test process outright on this same (small,
    // default-sized) thread, before the wall-clock assertion even gets
    // a chance to run. The elapsed-time check below is a second,
    // softer signal for the rare platform/build where the crash
    // threshold happens to sit a little higher.
    let registry = CommandRegistry::build_default();
    let start = std::time::Instant::now();
    let _ = infer_param_traits_deep(&["p"], &body, env_for(&registry, LexerConfig::default()));
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(2),
        "took {elapsed:?} — alternating if/apply nesting is no longer bounded by \
             MAX_DEPTH (reset-to-0 bypass regression?)"
    );
}

/// Deeper than the deep pass's recursion bound (`MAX_DEPTH`, 8 levels of
/// nesting) the `eval $deep_var` at the innermost level is not surfaced.
#[test]
fn deep_pass_respects_max_depth() {
    crate::install_surfaces();
    // Build a body nested past the bound (10 levels of `if {1} { ... }`)
    // with `eval $deep_var` at the innermost level. The recursion stops
    // before reaching it and the trait is not surfaced.
    let mut body = String::from("eval $deep_var");
    for _ in 0..10 {
        body = format!("if {{1}} {{ {body} }}");
    }
    let deep = infer_deep(&["deep_var"], &body);
    assert!(
        !deep
            .get("deep_var")
            .is_some_and(|s| s.contains(&ProcArgTrait::Eval)),
        "the depth bound should keep a deeply-nested eval from being surfaced, got {deep:?}",
    );
}
