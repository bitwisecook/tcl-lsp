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

//! Semantic-analyser tests.
//!
//! These drive `analyser.analyse(src)` and assert over the
//! returned result's `.diagnostics` (W###/E###/I###/H### codes) *and* its
//! structured semantic model (`global_scope`, `all_procs`, `all_classes`,
//! `regex_patterns`, `package_requires`, `command_aliases`, `source_targets`,
//! `unknown_proc_info`). [`tcl_compiler::analyser::AnalysisResult`]
//! exposes all these fields.
//!
//! ## Diagnostic surface
//!
//! Diagnostic assertions go through [`codes`]/[`fires`], copied verbatim from
//! the in-crate harness `src/analyser/diagnostics/fp/mod.rs`: they merge the
//! analyser pass with the `run_all_checks` compiler-checks pass (shimmer /
//! taint / dead-store) and drop optimisation codes, exactly mirroring the
//! user-facing `tcl diag` surface.
//!
//! ## C-Tcl ground truth
//!
//! Diagnostics that mirror a real tclsh error are pinned to ground truth from
//! `scripts/dev/tclsh_check.sh` (tclsh8.6 + tclsh9.0 on PATH). The headline
//! correspondences, verified while authoring this file:
//!   * `puts $x`            → `can't read "x": no such variable`      (W210)
//!   * `set`                → `wrong # args: should be "set …"`       (E002)
//!   * `break extra`        → `wrong # args: should be "break"`       (E003)
//!   * `regsub a b c d e`   → `wrong # args: should be "regsub …"`    (E003)
//!   * `string bogus hello` → `unknown … subcommand "bogus"`          (W001)
//!   * `namespace`          → `wrong # args: should be "namespace …"` (E001)
//!   * `unset x` (unset)    → `can't unset "x": no such variable`     (W213)
//!
//! Pure static-analysis heuristics with no direct runtime analogue (unused
//! params, dead stores, paste-error hints, etc.) are noted as such inline.
//!
//! ## Behavioural notes
//!
//! A handful of cases target features the single-document analyser +
//! `run_all_checks` surface does not reproduce (they live in the cross-file
//! workspace index). Each is asserted against the actual verdict with an
//! explanatory comment; where the behaviour is tracked elsewhere it is omitted.
//! See the per-section notes below.

use tcl_compiler::analyser::{Analyser, Severity};
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compiler_checks::run_all_checks;
use tcl_registry::model::ingress::static_context_for;

/// Default dialect for reproducers that are not dialect-sensitive.
const D: &str = "tcl8.6";

#[test]
fn numeral_release_diagnostic_tracks_profile() {
    assert!(fires("set x 0d5; set y 1_000", "tcl8.4", "W148"));
    assert!(fires("set x 0d5; set y 1_000", "tcl8.6", "W148"));
    assert!(!fires("set x 0d5; set y 1_000", "tcl9.0", "W148"));
    assert!(!fires("set x 010", "tcl8.6", "W148"));
    assert!(!fires("set x 010", "tcl9.0", "W148"));
}

/// Every diagnostic code the full pipeline surfaces for `src` under `dialect`,
/// mirroring the user-facing `tcl diag` path: the analyser pass plus the
/// `run_all_checks` compiler-checks pass (shimmer / taint / dead-store), with
/// optimisation codes excluded exactly as `diag` excludes them.
///
/// Copied verbatim from `src/analyser/diagnostics/fp/mod.rs::codes`.
fn codes(src: &str, dialect: &str) -> Vec<String> {
    let mut out: Vec<String> = Analyser::new()
        .analyse(src, dialect)
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    let registry = static_context_for(dialect).commands();
    let cu = CompilationUnit::build_for(src, registry, false);
    let dialect_opt = (!dialect.is_empty())
        .then(|| tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile());
    for d in run_all_checks(&cu, registry, dialect_opt) {
        if d.code.is_optimisation() {
            continue;
        }
        out.push(d.code.to_string());
    }
    out
}

/// True if `code` appears anywhere in the full diagnostic set for `src`.
fn fires(src: &str, dialect: &str, code: &str) -> bool {
    codes(src, dialect).iter().any(|c| c == code)
}

/// Count of how many times `code` appears in the merged diagnostic set.
fn count(src: &str, dialect: &str, code: &str) -> usize {
    codes(src, dialect)
        .iter()
        .filter(|c| c.as_str() == code)
        .count()
}

/// Full `(code, message)` pairs from the *analyser pass only* — used when a
/// test pins a message substring or message-scoped count (the analyser
/// pass owns every code those tests inspect: W210/W211/W213/W214/W215/W216/
/// W123/E001/E002/E003/W001).
fn analyser_diags(src: &str, dialect: &str) -> Vec<(String, String, Severity)> {
    Analyser::new()
        .analyse(src, dialect)
        .diagnostics
        .iter()
        .map(|d| (d.code.to_string(), d.message.clone(), d.severity))
        .collect()
}

/// Count of W210 diagnostics whose message names `var`.
fn w210_for(src: &str, var: &str) -> usize {
    analyser_diags(src, D)
        .iter()
        .filter(|(c, m, _)| c == "W210" && m.contains(var))
        .count()
}

// Proc records in the semantic model.
mod proc_analysis {
    use super::*;

    #[test]
    fn simple_proc_records_name_and_params() {
        let r = Analyser::new().analyse("proc greet {name} { puts $name }", D);
        let proc = r.global_scope.procs.get("greet").expect("greet recorded");
        assert_eq!(proc.name, "greet");
        assert_eq!(proc.qualified_name, "::greet");
        assert_eq!(proc.params.len(), 1);
        assert_eq!(proc.params[0].name, "name");
    }

    #[test]
    fn multiple_params_in_order() {
        let r = Analyser::new().analyse("proc add {a b} { return [+ $a $b] }", D);
        let proc = &r.global_scope.procs["add"];
        assert_eq!(
            proc.params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    #[test]
    fn default_param_value_captured() {
        let r = Analyser::new().analyse("proc greet {{name World}} { puts $name }", D);
        let p = &r.global_scope.procs["greet"].params[0];
        assert_eq!(p.name, "name");
        assert!(p.has_default);
        assert_eq!(p.default_value.as_deref(), Some("World"));
    }

    #[test]
    fn no_params_is_empty() {
        let r = Analyser::new().analyse("proc noop {} { }", D);
        assert_eq!(r.global_scope.procs["noop"].params.len(), 0);
    }

    #[test]
    fn proc_in_all_procs_qualified() {
        let r = Analyser::new().analyse("proc foo {} {}", D);
        assert!(r.all_procs.contains_key("::foo"));
    }

    #[test]
    fn doc_harvested_from_preceding_comment() {
        let src = "# Adds two numbers\nproc add {a b} { return [+ $a $b] }\n";
        let r = Analyser::new().analyse(src, D);
        assert!(r.global_scope.procs["add"].doc.contains("Adds two numbers"));
    }

    #[test]
    fn multiple_procs_each_recorded() {
        let r = Analyser::new().analyse("proc foo {} {}\nproc bar {x} { return $x }\n", D);
        assert!(r.global_scope.procs.contains_key("foo"));
        assert!(r.global_scope.procs.contains_key("bar"));
    }

    #[test]
    fn proc_creates_child_scope_with_param_and_local() {
        let r = Analyser::new().analyse("proc foo {x} { set y 1 }", D);
        assert_eq!(r.global_scope.children.len(), 1);
        let s = &r.global_scope.children[0];
        assert_eq!(s.kind, tcl_compiler::analyser::ScopeKind::Proc);
        assert_eq!(s.name, "foo"); // proc-scope is keyed by the simple name
        assert!(s.variables.contains_key("x"));
        assert!(s.variables.contains_key("y"));
    }
}

// `tcl::OptProc` — the `opt` package's automatic-option-parsing proc
// definer. Runtime mechanism (tclsh9.0/8.6-verified):
// installs `::proc $name args {...}` unconditionally — the real Tcl-level
// signature is always the single `args` catch-all, regardless of what
// `optlist` declares; `optlist`'s own descriptor words are bound as local
// variables in the body by `::tcl::OptKeyParse`, with a leading `-` on a
// flag descriptor stripped for the bound name.
mod opt_proc_definer {
    use super::*;

    #[test]
    fn records_proc_with_real_args_only_arity() {
        // TP — the analyser must record the *real* Tcl-level signature,
        // never `optlist`'s own descriptor words.
        let r = Analyser::new().analyse(
            "tcl::OptProc greet {child -use -display} { return $child }",
            D,
        );
        let proc = r.all_procs.get("::greet").expect("greet recorded");
        assert_eq!(
            proc.params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["args"],
            "the real Tcl-level signature is always the single args catch-all"
        );
    }

    #[test]
    fn fully_qualified_spelling_also_registers() {
        // TP — real corpus code commonly writes this fully qualified;
        // `resolve_analyser_hook` must resolve it identically to the bare
        // spelling.
        let r = Analyser::new().analyse(
            "::tcl::OptProc greet {child -use -display} { return $child }",
            D,
        );
        assert!(r.all_procs.contains_key("::greet"), "{:?}", r.all_procs);
    }

    #[test]
    fn call_with_any_arity_draws_no_wrong_arg_count_diagnostic() {
        // TP: every real call must not report "wrong number of arguments" —
        // the stub proc's `{}`-arity `ProcDef` must be overwritten with the
        // real signature.
        let src = "tcl::OptProc greet {child -use -display} { return $child }\ngreet a b c d\n";
        assert!(!fires(src, D, "E003"), "{:?}", codes(src, D));
    }

    /// The **accepted trade-off**, pinned as a choice rather than left to
    /// read as an oversight.
    ///
    /// C Tcl does enforce a positional-argument bound for an `OptProc`, at
    /// call time, from the parsed optlist — tclsh 9.0.4 and 8.6.16 agree
    /// exactly:
    ///
    /// ```text
    /// ::tcl::OptProc ::safe::loadTk {{child -tkAppName} {-use …} {-display …}} {…}
    /// ::safe::loadTk interp1                       → OK (one positional arg)
    /// ::safe::loadTk interp1 extraPositionalArg    → too many arguments
    ///                                                (unexpected argument(s): …)
    /// ```
    ///
    /// The definer installs `::proc $name args {…}`, so nothing in the
    /// *declaration* bounds the call; reproducing the bound would mean
    /// modelling `::tcl::OptKeyParse`'s runtime dispatch over the optlist
    /// (flag descriptors, defaults, `-…` terminators).  Until that exists,
    /// the choice is between a false E003 on every legitimate call — the
    /// defect the audit found, `::safe::loadTk interp1` reported as "too
    /// many arguments: expected at most 0" — and silence on a genuine
    /// overflow.  Silence is the abstaining direction this whole cluster
    /// takes, so the overflow goes unreported **on purpose**.
    ///
    /// The scope of that silence is what keeps it honest, so it is asserted
    /// here too: an ordinary proc is still arity-checked
    /// (`unrelated_proc_still_gets_real_arity_checked`), and this is a
    /// definer-scoped abstention, not a retreat from arity checking.
    #[test]
    fn a_genuine_opt_proc_arity_overflow_is_deliberately_unreported() {
        let src = "tcl::OptProc greet {child -use -display} { return $child }\n\
                   greet interp1 extraPositionalArg\n";
        assert!(
            !fires(src, D, "E002") && !fires(src, D, "E003"),
            "the overflow is real in C Tcl but deliberately not modelled here: {:?}",
            codes(src, D)
        );
        // …and the legitimate call is silent for the same reason, which is
        // the half the audit was actually about.
        let ok = "tcl::OptProc greet {child -use -display} { return $child }\ngreet interp1\n";
        assert!(
            !fires(ok, D, "E002") && !fires(ok, D, "E003"),
            "a legitimate OptProc call must never draw arity noise: {:?}",
            codes(ok, D)
        );
    }

    #[test]
    fn optlist_flag_descriptor_dash_is_stripped_for_the_bound_local() {
        // TP — `::tcl::OptKeyParse` binds `-use`/`-display` as `use`/
        // `display`, never with the leading dash.
        let src =
            "tcl::OptProc greet {child -use -display} { return \"$use $display\" }\ngreet a\n";
        assert!(
            !fires(src, D, "W210"),
            "use/display must resolve as bound locals, not read-before-set: {:?}",
            codes(src, D)
        );
    }

    #[test]
    fn args_catch_all_is_readable_in_the_body() {
        // TP — `$args` still holds the whole original argument list after
        // `OptKeyParse` runs, so a body reference to it (inspecting
        // leftovers) is legitimate, not a false read-before-set.
        let src = "tcl::OptProc greet {child} { return $args }\ngreet a\n";
        assert!(!fires(src, D, "W210"), "{:?}", codes(src, D));
    }

    #[test]
    fn dash_stripped_local_does_not_collide_with_its_own_optlist_declaration() {
        // FN guard: a naive anchor for the synthetic `args` binding (this
        // idiom writes no literal `args` word anywhere) could collide with
        // another symbol's own span and silently hide it — every
        // optlist-derived local must still resolve to its own name, not
        // `args` (anchoring `args` to the whole `optlist` word instead
        // would swallow every one of its own descriptor sub-spans).
        let r = Analyser::new().analyse(
            "tcl::OptProc greet {child -use -display} { return $child }",
            D,
        );
        let scope = &r.global_scope.children[0];
        assert!(
            scope.variables.contains_key("child"),
            "{:?}",
            scope.variables
        );
        assert!(scope.variables.contains_key("use"), "{:?}", scope.variables);
        assert!(
            scope.variables.contains_key("display"),
            "{:?}",
            scope.variables
        );
        assert!(
            scope.variables.contains_key("args"),
            "{:?}",
            scope.variables
        );
    }

    #[test]
    fn unrelated_proc_still_gets_real_arity_checked() {
        // FP guard: the fix must not loosen arity checking for ordinary
        // procs elsewhere in the same document.
        let src = "proc real {a b} { return [+ $a $b] }\nreal 1\n";
        assert!(fires(src, D, "E002"), "{:?}", codes(src, D));
    }

    #[test]
    fn plain_double_proc_redefinition_still_last_definition_wins() {
        // TN — control: an ordinary double-`proc` redefinition (unrelated
        // to `tcl::OptProc`) is unaffected by any of this fix's changes.
        let r = Analyser::new().analyse(
            "proc greet {} { return 1 }\nproc greet {x} { return $x }\n",
            D,
        );
        let proc = r.all_procs.get("::greet").expect("greet recorded");
        assert_eq!(
            proc.params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["x"],
            "last definition wins: {:?}",
            proc.params
        );
    }
}

// Variable definitions across scopes.
mod variable_analysis {
    use super::*;

    #[test]
    fn set_defines_var() {
        let r = Analyser::new().analyse("set x 42", D);
        assert!(r.global_scope.variables.contains_key("x"));
    }

    #[test]
    fn multiple_sets_define_each() {
        let r = Analyser::new().analyse("set x 1\nset y 2\nset z 3", D);
        for v in ["x", "y", "z"] {
            assert!(r.global_scope.variables.contains_key(v), "{v} missing");
        }
    }

    #[test]
    fn incr_defines_var() {
        let r = Analyser::new().analyse("incr counter", D);
        assert!(r.global_scope.variables.contains_key("counter"));
    }

    #[test]
    fn array_set_defines_base_name() {
        let r = Analyser::new().analyse("set arr(key) value", D);
        assert!(r.global_scope.variables.contains_key("arr"));
    }

    #[test]
    fn proc_local_not_in_global_scope() {
        let r = Analyser::new().analyse("proc foo {} { set local 1 }", D);
        assert!(!r.global_scope.variables.contains_key("local"));
        assert!(r.global_scope.children[0].variables.contains_key("local"));
    }

    #[test]
    fn set_one_arg_is_read_only() {
        // `set x` (1 arg) is a *read*, not a definition. C-Tcl: `set x` on an
        // undefined var errors `can't read "x"`, confirming it is a read.
        let r = Analyser::new().analyse("set x", D);
        assert!(!r.global_scope.variables.contains_key("x"));
    }

    #[test]
    fn variable_command_skips_value_word() {
        let r = Analyser::new().analyse("variable port 8080", D);
        assert!(r.global_scope.variables.contains_key("port"));
        assert!(!r.global_scope.variables.contains_key("8080"));
    }
}

// A registry `VarRead`-role name word is a reference site.
//
// A variable is read by more than `$name`. Any command whose spec puts an
// argument in `ArgRole::VarRead` reads the cell that word names, and tclsh
// agrees (9.0.4 and 8.6.16, byte-identical):
//
//   proc f {} {set m 1; puts [set m]};        f   -> 1
//   proc f {} {set m 1; puts [info exists m]}; f  -> 1
//   proc f {} {set m 1; return [set m]};      f   -> 1
//
// `VarDef::references` must include every one of these sites, not just
// `$m` and the *statement* form `set m` — otherwise Find References /
// document-highlight / the minifier's rename pass under-report them.
mod var_read_role_references {
    use super::*;

    /// The read spans recorded for `name` in the first proc scope, as the
    /// source text each one covers.
    fn read_texts(src: &str, name: &str) -> Vec<String> {
        fn walk(
            scope: &tcl_compiler::analyser::Scope,
            name: &str,
            src: &str,
        ) -> Option<Vec<String>> {
            if let Some(v) = scope.variables.get(name) {
                return Some(
                    v.references
                        .iter()
                        .map(|r| src[r.start() as usize..r.end() as usize].to_owned())
                        .collect(),
                );
            }
            scope.children.iter().find_map(|c| walk(c, name, src))
        }
        walk(&Analyser::new().analyse(src, D).global_scope, name, src).unwrap_or_default()
    }

    #[test]
    fn tp_a_substituted_set_read_is_recorded() {
        // FN before the fix: `refs` was empty.
        assert_eq!(
            read_texts("proc f {} {\n    set m 1\n    puts [set m]\n}\n", "m"),
            vec!["m".to_owned()],
            "`[set m]` is a read of `m`"
        );
    }

    #[test]
    fn tp_every_var_read_role_contributes_not_just_set() {
        // Registry-driven, so the fix is not about `set`: `info exists` and
        // `array get` declare `VarRead` positions too.
        for (src, name) in [
            ("proc f {} {\n    set m 1\n    info exists m\n}\n", "m"),
            (
                "proc f {} {\n    set m 1\n    puts [info exists m]\n}\n",
                "m",
            ),
            (
                "proc f {} {\n    array set a {k 1}\n    puts [array get a]\n}\n",
                "a",
            ),
        ] {
            assert_eq!(
                read_texts(src, name),
                vec![name.to_owned()],
                "a `VarRead`-role word must be a reference site: {src:?}"
            );
        }
    }

    #[test]
    fn tn_the_write_form_records_no_read() {
        // `set m 1` is a definition, not a read — the two-argument form has no
        // `VarRead` role at all, so nothing new appears.
        assert!(
            read_texts("proc f {} {\n    set m 1\n}\n", "m").is_empty(),
            "a plain write must not become its own reference"
        );
    }

    #[test]
    fn tn_a_computed_name_records_nothing() {
        // `set $n` reads whatever *value* `n` holds; which cell that is cannot
        // be known statically, so no read is attributed to `m`.
        assert!(
            read_texts(
                "proc f {} {\n    set m 1\n    set n m\n    puts [set $n]\n}\n",
                "m"
            )
            .is_empty(),
            "a `$`-computed name must not be credited to a same-spelled cell"
        );
    }

    #[test]
    fn fp_the_statement_form_is_recorded_exactly_once() {
        // `set m` is recorded by `set`'s own handler *and* by the generic
        // role pass; the sink dedupes by span, so the site appears once. A
        // duplicate would make hover's "N reference(s)" count read double.
        assert_eq!(
            read_texts("proc f {} {\n    set m 1\n    set m\n}\n", "m"),
            vec!["m".to_owned()],
            "one source location is one reference"
        );
    }

    #[test]
    fn tp_a_brace_quoted_name_word_reads_the_literal_cell() {
        // The cell read through the role path: `{$n}` names the
        // variable *called* `$n`. tclsh 9.0.4 / 8.6.16: `set {$n} v; set {$n}`
        // -> v, while `info exists n` -> 0.
        let src = "proc f {} {\n    set {$n} 1\n    puts [set {$n}]\n}\n";
        // The recorded span is the word token's, which follows the inner-end
        // convention — the closing `}` sits one past its end, exactly as the
        // `{$n}` *declaration*'s span does.
        assert_eq!(
            read_texts(src, "$n"),
            vec!["{$n".to_owned()],
            "the literal cell owns the read"
        );
        assert!(
            read_texts(src, "n").is_empty(),
            "the unrelated plain cell must own nothing"
        );
    }
}

// A script argument *built* with `list` is walked as the command it
// provably is.
//
// tclsh 9.0.4 and 8.6.16 agree that the three spellings are functionally
// identical:
//
//   proc f {} {upvar #0 g l; set l 1}
//   proc f {} {uplevel #0 {upvar #0 g l}; …}
//   proc f {} {uplevel #0 [list upvar #0 g l]; …}
//
// `list` packs its already-substituted arguments into exactly one command,
// so the built form is not dynamic — yet every pass keyed on a literal
// `{…}` body skipped it.
mod list_quoted_script_arguments {
    use super::*;

    fn scope_named(
        scope: &tcl_compiler::analyser::Scope,
        kind: tcl_compiler::analyser::ScopeKind,
    ) -> Option<&tcl_compiler::analyser::Scope> {
        if scope.kind == kind {
            return Some(scope);
        }
        scope.children.iter().find_map(|c| scope_named(c, kind))
    }

    #[test]
    fn tp_a_list_built_uplevel_body_declares_in_the_uplevel_frame() {
        use tcl_compiler::analyser::ScopeKind;
        for src in [
            "proc f {} {\n    uplevel 1 [list set inner 1]\n}\n",
            // The braced control, which already worked — both must agree.
            "proc f {} {\n    uplevel 1 {set inner 1}\n}\n",
        ] {
            let r = Analyser::new().analyse(src, D);
            let up = scope_named(&r.global_scope, ScopeKind::Uplevel)
                .unwrap_or_else(|| panic!("an uplevel frame scope must open for {src:?}"));
            assert!(
                up.variables.contains_key("inner"),
                "`inner` belongs to the uplevel frame, not the proc: {src:?}"
            );
        }
    }

    #[test]
    fn tp_a_list_built_namespace_body_declares_in_the_namespace() {
        let src = "namespace eval ::ns [list set v 1]\n";
        let r = Analyser::new().analyse(src, D);
        let ns = &r.global_scope.children[0];
        assert!(
            ns.variables.contains_key("v"),
            "the built `set v 1` runs in `::ns`: {:?}",
            ns.variables.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn fp_a_list_built_uplevel_body_does_not_claim_the_substitution_bytes() {
        let src = "proc p {file} {\n    uplevel #0 [list source [file join $file]]\n}\n";
        let r = Analyser::new().analyse(src, D);
        let proc_scope = &r.global_scope.children[0];
        let file_var = proc_scope.variables.get("file").expect("param");
        let read_off = u32::try_from(src.find("$file").unwrap()).unwrap();
        assert!(
            file_var.references.iter().any(|s| s.start() == read_off),
            "the $file read at {read_off} must attach to the proc param; refs {:?}",
            file_var.references
        );
        let up = scope_named(&r.global_scope, tcl_compiler::analyser::ScopeKind::Uplevel)
            .expect("uplevel scope opens");
        let claimed = up.body_span.expect("the command word runs in the frame");
        assert_eq!(
            &src[claimed.start() as usize..claimed.end() as usize],
            "source",
            "a list-built uplevel body must not claim the substitution bytes"
        );
    }

    #[test]
    fn fp_a_rewalked_built_body_emits_no_duplicate_diagnostics() {
        let src = "proc p {} {\n    namespace eval :: [list puts [string index abc 99]]\n}\n";
        let r = Analyser::new().analyse(src, D);
        let mut spans: Vec<_> = r
            .diagnostics
            .iter()
            .map(|d| (d.code.as_str().to_owned(), d.span.start(), d.span.end()))
            .collect();
        let n = spans.len();
        spans.sort();
        spans.dedup();
        eprintln!(
            "diags: {:?}",
            r.diagnostics
                .iter()
                .map(|d| (d.code.as_str(), d.span, d.message.clone()))
                .collect::<Vec<_>>()
        );
        assert_eq!(n, spans.len(), "duplicate diagnostics from the re-walk");
    }

    #[test]
    fn fp_a_nested_subst_in_a_built_body_is_not_rerecorded_in_the_target_scope() {
        let src = "namespace eval ::app {\n    proc helper {} { return 1 }\n    proc user {} { namespace eval :: [list puts [helper]] }\n}\n";
        let r = Analyser::new().analyse(src, D);
        let inv: Vec<_> = r
            .command_invocations
            .iter()
            .filter(|i| i.name.contains("helper"))
            .collect();
        eprintln!("helper invocations: {inv:?}");
        assert!(inv.len() <= 1, "double-recorded invocation: {inv:?}");
    }

    #[test]
    fn tn_a_dynamic_build_stays_an_opaque_barrier() {
        // `[list $cb inner 1]` names no statically known command, and
        // `[$build …]` is not a list build at all — both keep today's
        // behaviour rather than guessing.
        use tcl_compiler::analyser::ScopeKind;
        for src in [
            "proc f {} {\n    uplevel 1 [list $cb inner 1]\n}\n",
            "proc f {} {\n    uplevel 1 [$build inner]\n}\n",
        ] {
            let r = Analyser::new().analyse(src, D);
            assert!(
                scope_named(&r.global_scope, ScopeKind::Uplevel).is_none(),
                "an unresolvable body must not be walked: {src:?}"
            );
        }
    }

    #[test]
    fn tp_a_substituted_read_in_a_built_body_belongs_to_the_building_frame() {
        // `::tk::SourceLibFile`'s real shape. `$file` is the proc's own
        // parameter, substituted in the proc frame *before* `namespace eval`
        // enters `::` — so the read is the proc's, and the namespace scope
        // must not claim those bytes.
        let src = "proc ::tk::SourceLibFile {file} {\n    \
namespace eval :: [list source [file join $::tk_library $file.tcl]]\n\
}\n";
        let r = Analyser::new().analyse(src, D);
        let proc_scope = &r.global_scope.children[0];
        let file_var = &proc_scope.variables["file"];
        assert_eq!(
            file_var
                .references
                .iter()
                .map(|s| &src[s.start() as usize..s.end() as usize])
                .collect::<Vec<_>>(),
            vec!["$file"],
            "the parameter's read must be recorded"
        );
        let ns = proc_scope
            .children
            .iter()
            .find(|c| c.kind == tcl_compiler::analyser::ScopeKind::Namespace)
            .expect("the `namespace eval ::` scope exists");
        let claimed = ns
            .body_span
            .expect("the command word runs in the namespace");
        assert_eq!(
            &src[claimed.start() as usize..claimed.end() as usize],
            "source",
            "the words after it are substituted in the calling frame, so the \
namespace scope must not own their bytes: a scope-chain lookup would stop \
there and answer nothing for `$file`"
        );
    }

    #[test]
    fn tn_a_braced_namespace_body_still_owns_its_bytes() {
        // Control for the span above: a literal `{…}` body really does run in
        // the namespace frame, so it keeps its `body_span`.
        let src = "namespace eval ::ns {\n    variable v 1\n}\n";
        let r = Analyser::new().analyse(src, D);
        assert!(
            r.global_scope.children[0].body_span.is_some(),
            "a literal braced body is the namespace's own"
        );
    }
}

// Namespace scopes + qualified procs.
mod namespace_analysis {
    use super::*;

    #[test]
    fn namespace_eval_creates_namespace_scope() {
        let src = "namespace eval myns {\n    proc helper {} { return 1 }\n}\n";
        let r = Analyser::new().analyse(src, D);
        assert_eq!(r.global_scope.children.len(), 1);
        let ns = &r.global_scope.children[0];
        assert_eq!(ns.kind, tcl_compiler::analyser::ScopeKind::Namespace);
        assert_eq!(ns.name, "myns");
        assert!(ns.procs.contains_key("helper"));
    }

    #[test]
    fn namespace_qualified_proc_in_all_procs() {
        let src = "namespace eval math {\n    proc add {a b} { return [+ $a $b] }\n}\n";
        let r = Analyser::new().analyse(src, D);
        assert!(r.all_procs.contains_key("::math::add"));
    }
}

// Arity (E001/E002/E003), unknown subcommand (W001),
// read-before-set (W210), and the constant-branch family (I230).
mod diagnostics {
    use super::*;

    #[test]
    fn w100_quoted_condition_fix_round_trips() {
        for source in [
            "set x 1\nif \"$x == 1\" {puts yes}\n",
            "set x 1; set tag 👩‍💻; if \"$x == 1\" {puts yes}\n",
        ] {
            let mut analyser = Analyser::new();
            let result = analyser.analyse(source, D);
            let diagnostic = result
                .diagnostics
                .iter()
                .find(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W100)
                .expect("W100 on the quoted condition");
            let [fix] = diagnostic.fixes.as_slice() else {
                panic!("expected one W100 fix, got {:?}", diagnostic.fixes);
            };
            let mut fixed = source.to_owned();
            fixed.replace_range(fix.span.as_range(), &fix.new_text);
            for version in tcl_dialect::TclVersion::ALL {
                let Some(tclsh) = tcl_test_support::witness_tclsh(version) else {
                    continue;
                };
                let run = |program: &str| {
                    let script = format!(
                        "set status [catch {{\n{program}}} result]\nputs stderr [list $status $result]\nexit $status\n"
                    );
                    tcl_test_support::run_script(&tclsh.path, script.as_bytes())
                        .expect("run the reference Tcl interpreter")
                };
                assert_eq!(
                    run(&fixed),
                    run(source),
                    "{}: {fixed:?}",
                    version.version_string()
                );
            }
            assert_eq!(fixed, source.replace("\"$x == 1\"", "{$x == 1}"));
        }
    }

    #[test]
    fn w126_accepts_a_standard_channel_name_held_in_a_variable() {
        let source = "proc p {} {set h stdout; puts $h hello}\np\n";
        assert!(!fires(source, D, "W126"), "{:?}", codes(source, D));

        let invalid = "proc p {} {set h not_a_channel; puts $h hello}\np\n";
        assert!(fires(invalid, D, "W126"), "{:?}", codes(invalid, D));
    }

    #[test]
    fn w210_switch_captures_are_set_before_the_selected_arm_runs() {
        let matched = "proc p {} {\n switch -regexp -matchvar m -- x {x {puts $m}}\n}\np\n";
        let sources = [
            (matched, false),
            (
                "proc p {} {switch -regexp -indexvar pos -- x {x {puts $pos}}}\np\n",
                false,
            ),
            (
                "proc p {} {switch -regexp -matchvar m -- y {x {} default {puts $m}}}\np\n",
                false,
            ),
            (
                "proc p {} {switch -regexp -matchvar m -- $m {x {puts $m}}}\np\n",
                true,
            ),
            (
                "proc p {} {switch -regexp -matchvar m -- y {x {}}; puts $m}\np\n",
                true,
            ),
            (
                "proc p {} {switch -regexp -matchvar first -matchvar second -- x {x {puts $first}}}\np\n",
                true,
            ),
        ];
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for (source, warns) in sources {
                assert_eq!(fires(source, dialect, "W210"), warns, "{dialect}: {source}");
            }
        }
    }

    #[test]
    fn w210_uses_runtime_argument_positions_after_literal_expansion() {
        let cases = [
            ("set {*}{x 1}; puts $x", false),
            ("lassign {1 2} {*}{x y}; puts [list $x $y]", false),
            ("set {*}{} x 1; puts $x", false),
            ("set {*}{x {$literal}}; puts $x", false),
            ("set {*}{x 1 2}; puts $x", true),
            ("set {*}{x 1}; puts $unrelated", true),
            ("set {*}{x}", true),
        ];
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            for (body, warns) in cases {
                let source = format!("proc p {{}} {{{body}}}\np\n");
                assert_eq!(fires(&source, dialect, "W210"), warns, "{dialect}: {body}");
            }
        }
    }

    #[test]
    fn array_queries_that_accept_an_absent_array_do_not_emit_w210() {
        let cases = [
            ("puts [array size a]", false),
            ("puts [array get a]", false),
            ("puts [array names a]", false),
            ("array size a; return ok", false),
            ("puts [::array si a]", false),
            ("array startsearch a", true),
            ("puts [list [array get a] $a]", true),
            ("puts [list [array get a] [set a]]", true),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for (body, warns) in cases {
                let source = format!("proc p {{}} {{{body}}}\np\n");
                assert_eq!(fires(&source, dialect, "W210"), warns, "{dialect}: {body}");
            }
        }
        for (body, warns) in cases {
            // Jim has no array startsearch subcommand.
            if body.contains("startsearch") {
                continue;
            }
            let source = format!("proc p {{}} {{{body}}}\np\n");
            assert_eq!(fires(&source, "jim", "W210"), warns, "jim: {body}");
        }
    }

    #[test]
    fn w210_tracks_deleted_array_elements() {
        let cases = [
            ("set a(x) 1; unset a(x)", true),
            ("set a(x) 1; array unset a x", true),
            ("set a(x) 1; array unset a x*", true),
            ("set a(x) 1; unset a", true),
            ("set a(x) 1; array unset a", true),
            ("set a(x) 1; set a(y) 2; unset a(y)", false),
            ("set a(x) 1; array unset a y*", false),
            ("set a(x) 1; unset a(x); set a(x) 3", false),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            for (body, warns) in cases {
                let source = format!("proc p {{}} {{{body}; puts $a(x)}}\np\n");
                assert_eq!(fires(&source, dialect, "W210"), warns, "{dialect}: {body}");
                assert!(!fires(&source, dialect, "W213"), "{dialect}: {body}");
            }
        }
        for dialect in ["tcl9.0", "tcl9.1"] {
            for configure in [
                "array default set a fallback",
                "puts [array default set a fallback]",
            ] {
                let source =
                    format!("proc p {{}} {{set a(x) 1; {configure}; unset a(x); puts $a(x)}}\np\n");
                assert!(!fires(&source, dialect, "W210"), "{dialect}: {source}");
            }
        }
        let source = "proc p {} {set a(x) 1; unset a(x); puts [array size a]; unset a}\np\n";
        let diagnostics = Analyser::new().analyse(source, "tcl8.6").diagnostics;
        assert!(
            !diagnostics
                .iter()
                .any(|d| matches!(d.code.as_str(), "W210" | "W213")),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn w210_tracks_string_class_failure_index_writes() {
        let cases = [
            ("string is integer -failindex at 123", true),
            ("string is integer -failindex at bad", false),
            ("string is int -fail at 123", true),
            ("string is integer -failindex at {}", true),
            ("string is integer -strict -failindex at {}", false),
            ("set at 17; string is integer -failindex at 123", false),
            (
                "set at 17; unset at; string is integer -failindex at 123",
                true,
            ),
            (
                "set at 17; unset at; string is integer -failindex at bad",
                false,
            ),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for (body, warns) in cases {
                let source = format!("proc p {{}} {{{body}; puts $at}}\np\n");
                assert_eq!(fires(&source, dialect, "W210"), warns, "{dialect}: {body}");
            }
        }
        for (dialect, class) in [
            ("tcl8.5", "list"),
            ("tcl8.6", "list"),
            ("tcl9.0", "list"),
            ("tcl9.1", "list"),
            ("tcl9.0", "dict"),
            ("tcl9.1", "dict"),
        ] {
            let source = format!(
                "proc p {{}} {{string is {class} -strict -failindex at {{}}; puts $at}}\np\n"
            );
            assert!(fires(&source, dialect, "W210"), "{dialect}: {class}");
        }
    }

    #[test]
    fn w210_and_w213_follow_same_frame_variable_links() {
        let cases = [
            ("upvar 0 x y; set y 1; puts $x", false),
            ("upvar 0 x y; set y 1; unset x; set y 2; puts $x", false),
            ("set x 1; upvar 0 x y; unset y; puts $x", true),
            ("upvar 0 a(k) y; set y 1; puts $a(k)", false),
            ("upvar 0 x y; set y 1; unset x; puts $y", true),
            ("set y 1; puts $x; upvar 0 x y", true),
            (
                "upvar 0 first y; set y 1; upvar 0 second y; set y 2; puts [list $first $second]",
                false,
            ),
            ("upvar 0 x y; upvar 0 y z; set z 1; puts $x", false),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            for (body, warns) in cases {
                let source = format!("proc p {{}} {{{body}}}\np\n");
                assert_eq!(fires(&source, dialect, "W210"), warns, "{dialect}: {body}");
                assert!(!fires(&source, dialect, "W213"), "{dialect}: {body}");
            }
        }
    }

    #[test]
    fn rebound_control_command_does_not_evaluate_literal_body() {
        let renamed = "rename if builtin_if\n";
        let rebound = format!("{renamed}proc if {{args}} {{puts ordinary}}\n");
        let cases = [
            (format!("{rebound}if 1 {{puts $unknown}}\n"), false, false),
            (format!("{rebound}if 1 $unknown\n"), true, false),
            ("if 1 {puts $unknown}\n".to_owned(), true, true),
            (
                format!("{renamed}builtin_if 1 {{puts $unknown}}\n"),
                true,
                false,
            ),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for (source, undefined, constant_condition) in &cases {
                let findings = codes(source, dialect);
                assert_eq!(
                    findings.iter().any(|code| code == "W210"),
                    *undefined,
                    "{dialect}: {source}"
                );
                assert_eq!(
                    findings.iter().any(|code| code == "I230"),
                    *constant_condition,
                    "{dialect}: {source}"
                );
            }
        }
    }

    #[test]
    fn catch_reports_reads_from_the_actual_uplevel_frame() {
        let witnesses = [
            ("uplevel 0 {set x 1}; puts $x", false),
            ("catch {uplevel 0 {set x 1}} rc; puts $x", false),
            ("catch {uplevel #0 {set x 1}} rc; puts $x", true),
            ("catch {uplevel 1 {set x 1}} rc; puts $x", true),
            ("catch {uplevel 0 {error fail; set x 1}} rc; puts $x", true),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            for (body, warns) in witnesses {
                let source = format!("proc p {{}} {{{body}}}\np\n");
                assert_eq!(fires(&source, dialect, "W210"), warns, "{dialect}: {body}");
            }
        }
    }

    #[test]
    fn protected_literal_store_only_has_an_error_edge_when_it_can_fail() {
        let catch_witnesses = [
            ("catch {set x 1} rc; puts $x", false),
            ("catch {set x 1; error fail} rc; puts $x", false),
            ("catch {error fail; set x never} rc; puts $x", true),
        ];
        let finally_witnesses = [
            ("try {set x yes} finally {puts $x}", false),
            ("try {error stop; set x never} finally {puts $x}", true),
            ("try {set x yes} finally {unset x}; puts $x", true),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let supports_try = !matches!(dialect, "tcl8.4" | "tcl8.5");
            for (body, warns) in catch_witnesses
                .into_iter()
                .chain(finally_witnesses.into_iter().filter(|_| supports_try))
            {
                let source = format!("proc p {{}} {{{body}}}\np\n");
                let findings = codes(&source, dialect);
                assert_eq!(
                    findings.iter().any(|code| code == "W210"),
                    warns,
                    "{dialect}: {body}"
                );
                assert!(
                    !findings.iter().any(|code| code == "W213"),
                    "{dialect}: {body}"
                );
            }
        }
    }

    #[test]
    fn step_execution_trace_can_stop_a_protected_store() {
        let source = concat!(
            "proc fail {command operation} {\n",
            "    if {[lindex $command 0] eq {set}} {error {blocked by step trace}}\n",
            "}\n",
            "proc p {} {\n",
            "    catch {set x 1}\n",
            "    puts $x\n",
            "}\n",
            "trace add execution p enterstep fail\n",
            "p\n",
        );
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            assert!(fires(source, dialect, "W210"), "{dialect}");
        }
    }

    #[test]
    fn execution_trace_can_stop_a_protected_store() {
        let source = concat!(
            "proc fail args {error trace}\n",
            "proc p {} {\n",
            "    trace add execution set enter fail\n",
            "    catch {set x 1}\n",
            "    trace remove execution set enter fail\n",
            "    puts $x\n",
            "}\n",
            "p\n",
        );
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            assert!(fires(source, dialect, "W210"), "{dialect}");
        }
    }

    #[test]
    fn namespace_eval_return_stops_the_caller_unless_intercepted() {
        let witnesses = [
            ("namespace eval n {return inner}\n puts $x", false),
            ("catch {namespace eval n {return inner}}; puts $x", true),
            ("namespace eval n {set v inner}; puts $x", true),
            (
                "namespace eval n {if {0} {return inner}; set v inner}; puts $x",
                true,
            ),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            for (body, warns) in witnesses {
                let source = format!("proc p {{}} {{\n {body}\n}}\nputs [p]\n");
                assert_eq!(fires(&source, dialect, "W210"), warns, "{dialect}: {body}");
            }
        }
    }

    #[test]
    fn namespace_body_return_respects_namespace_command_bindings() {
        let in_target_namespace = concat!(
            "namespace eval n {proc return args {}}\n",
            "proc p {} {namespace eval n {return inner}; puts $x}\n",
            "p\n",
        );
        let at_the_call_site = concat!(
            "proc p {} {namespace eval n {return inner}; puts $x}\n",
            "rename namespace real_namespace\n",
            "proc namespace args {}\n",
            "p\n",
        );
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            for source in [in_target_namespace, at_the_call_site] {
                assert!(fires(source, dialect, "W210"), "{dialect}: {source}");
            }
        }
    }

    #[test]
    fn namespace_body_return_can_be_intercepted_by_try_or_a_trace() {
        let caught =
            "proc p {} {try {namespace eval n {return inner}} on return {} {}; puts $x}\np\n";
        let traced = concat!(
            "proc convert {command operation} {rename return original_return; proc return args {}}\n",
            "trace add execution return enter convert\n",
            "proc p {} {namespace eval n {return inner}; puts $x}\n",
            "p\n",
        );
        for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            for source in [caught, traced] {
                assert!(fires(source, dialect, "W210"), "{dialect}: {source}");
            }
        }
    }

    #[test]
    fn w210_respects_expression_evaluation_order() {
        let sources = [
            ("puts [expr {1 || $missing}]", false),
            ("puts [expr {0 && $missing}]", false),
            ("puts [expr {0 ? $missing : 7}]", false),
            ("puts [expr {1 ? 7 : [set missing]}]", false),
            ("expr {0 && $missing}", false),
            ("set value [expr {0 && $missing}]; puts $value", false),
            ("if {0 && $missing} {puts reached}", false),
            ("expr {![info exists missing] || $missing > 0}", false),
            ("expr {[info exists missing] ? $missing : 0}", false),
            ("puts [expr {[info exists missing] && $missing > 0}]", false),
            (
                "return [expr {[info exists missing] ? $missing : 0}]",
                false,
            ),
            ("puts [expr 0 && {$missing}]", false),
            (
                "if {[info exists missing] && $missing > 0} {puts $missing}",
                false,
            ),
            ("puts [expr \"0 && $missing\"]", true),
            ("if \"0 && $missing\" {puts reached}", true),
            ("puts [expr {1 && $missing}]", true),
            ("puts [expr {1 && [expr {$missing}]}]", true),
            ("puts [expr {0 ? 7 : [set missing]}]", true),
            ("puts [expr {0 && $missing}] $missing", true),
            (
                "list [expr {[info exists missing] && $missing}] $missing",
                true,
            ),
            ("puts [expr {0 && [set missing 1]}]; puts $missing", true),
            ("if {0 && [set missing 1]} {}; puts $missing", true),
            (
                "if {[info exists missing] || $missing > 0} {puts $missing}",
                true,
            ),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for (body, warns) in sources {
                let source = format!("proc p {{}} {{{body}}}\np\n");
                assert_eq!(fires(&source, dialect, "W210"), warns, "{dialect}: {body}");
            }
        }
    }

    // Builtin arity (E001/E002/E003), all tclsh-observable `wrong # args`.

    #[test]
    fn too_few_args_set_fires_e002() {
        // tclsh8.6/9.0: `set` → wrong # args: should be "set varName ?newValue?".
        let ds = analyser_diags("set", D);
        let errs: Vec<_> = ds
            .iter()
            .filter(|(_, _, s)| *s == Severity::Error)
            .collect();
        assert!(!errs.is_empty());
        assert!(errs.iter().any(|(_, m, _)| m.contains("Too few")));
    }

    #[test]
    fn too_many_args_break_fires_e003() {
        // tclsh8.6/9.0: `break extra` → wrong # args: should be "break".
        let ds = analyser_diags("break extra", D);
        let errs: Vec<_> = ds
            .iter()
            .filter(|(_, _, s)| *s == Severity::Error)
            .collect();
        assert!(!errs.is_empty());
        assert!(errs.iter().any(|(_, m, _)| m.contains("Too many")));
    }

    #[test]
    fn correct_arity_no_error() {
        // `set x 42` is valid in tclsh; no Error-severity diagnostic.
        let ds = analyser_diags("set x 42", D);
        assert!(!ds.iter().any(|(_, _, s)| *s == Severity::Error));
    }

    #[test]
    fn puts_arity_options_not_counted() {
        // `puts -nonewline stderr hello` is valid (the switch is not a
        // positional); `puts a b c` is over-arity. tclsh agrees.
        assert!(!fires("puts -nonewline stderr hello", D, "E003"));
        assert!(fires("puts a b c", D, "E003"));
    }

    #[test]
    fn declared_switches_not_counted_as_positional() {
        // Declared option flags are skipped before counting.
        // These regsub switches exist in every supported dialect.
        for snippet in [
            "regsub -all -line {\\n} $args {} str",
            "regsub -all {a} $b {} c",
            "regsub -nocase -all -- $pat $s {} out",
        ] {
            assert!(
                !fires(snippet, D, "E003"),
                "unexpected E003 for {snippet:?}"
            );
        }
        // Genuine over-arity (5 positional, max 4) still fires.
        // tclsh: `regsub a b c d e` → wrong # args.
        assert!(fires("regsub a b c d e", D, "E003"));
    }

    #[test]
    fn while_too_few_args_is_error() {
        let ds = analyser_diags("while {1}", D);
        assert!(ds.iter().any(|(_, _, s)| *s == Severity::Error));
    }

    #[test]
    fn for_too_few_args_is_error() {
        let ds = analyser_diags("for {set i 0} {$i < 10}", D);
        assert!(ds.iter().any(|(_, _, s)| *s == Severity::Error));
    }

    #[test]
    fn missing_subcommand_namespace_fires_e001() {
        // tclsh: bare `namespace` → wrong # args: should be "namespace subcommand …".
        let ds = analyser_diags("namespace", D);
        let errs: Vec<_> = ds
            .iter()
            .filter(|(_, _, s)| *s == Severity::Error)
            .collect();
        assert!(!errs.is_empty());
        assert!(
            errs.iter()
                .any(|(_, m, _)| m.to_lowercase().contains("subcommand"))
        );
    }

    #[test]
    fn unknown_command_not_arity_checked() {
        // Unknown user commands get no arity error (W123 only, not E00x).
        let ds = analyser_diags("mycommand a b c d e", D);
        assert!(!ds.iter().any(|(_, _, s)| *s == Severity::Error));
    }

    // Unknown subcommand (W001), tclsh-observable `unknown … subcommand`.

    #[test]
    fn unknown_subcommand_warns_w001() {
        // tclsh: `string bogus hello` → unknown or ambiguous subcommand "bogus".
        let ds = analyser_diags("string bogus hello", D);
        assert!(
            ds.iter()
                .any(|(c, m, _)| c == "W001" && m.contains("Unknown subcommand"))
        );
    }

    #[test]
    fn widget_creation_pathname_is_not_a_subcommand_no_w001() {
        // A widget-creation command's first word is a window pathname
        // (`.e`), not a subcommand — even though the creator carries an
        // instance-command `subcommands` table. It must never trip W001.
        for src in [
            "entry .e -textvariable v",
            "canvas .c -background white",
            "menu .m -tearoff 0",
            "text .t -width 40",
            "listbox .lb -listvariable items",
            "ttk::treeview .tv",
            "ttk::notebook .nb",
        ] {
            assert!(
                !fires(src, D, "W001"),
                "widget creation `{src}` must not fire W001",
            );
        }
        // A genuine mistyped subcommand (no leading `.`) still fires.
        assert!(fires("string bogus hello", D, "W001"));
    }

    #[test]
    fn package_prefer_is_a_real_subcommand_no_w001() {
        // `package prefer` is real in every supported dialect — tclsh returns
        // "stable" and it must not be flagged "Unknown subcommand".
        let ds = analyser_diags("package prefer", D);
        assert!(!ds.iter().any(|(_, m, _)| m.contains("Unknown subcommand")));
    }

    #[test]
    fn package_files_is_disabled_under_tcl86_per_tclsh() {
        // Under tcl8.6 `package files` is NOT a subcommand — tclsh8.6 errors
        //   `bad option "files": must be forget, ifneeded, names, …`
        // (tclsh9.0 added `files`; this test pins 8.6.)  Because `files` *is* a
        // real subcommand in 9.0, this is W002 ("disabled in the active dialect
        // profile"), not W001 ("Unknown subcommand") which is reserved for a
        // name that exists in no dialect.
        assert!(fires("package files mypackage", D, "W002"));
        assert!(!fires("package files mypackage", D, "W001"));
    }

    #[test]
    fn zipfs_is_a_9_0_ensemble_gated_out_of_earlier_dialects() {
        // `zipfs` ships in Tcl 9.0 (TIP 430); the 8.x profiles have no such
        // command.  Under 9.0 a real subcommand resolves cleanly, and a bogus
        // one is W001 (unknown subcommand) — proving the subcommand set is
        // modelled.  Under 8.6 the whole command is dialect-gated, so it is
        // W002 ("disabled in the active dialect profile"), which points the
        // user at the version rather than a bare "unknown command".
        assert!(!fires("zipfs mount archive.zip /mnt", "tcl9.0", "W123"));
        assert!(!fires("zipfs mount archive.zip /mnt", "tcl9.0", "W001"));
        assert!(!fires("zipfs mount archive.zip /mnt", "tcl9.0", "W002"));
        assert!(fires("zipfs bogus x", "tcl9.0", "W001"));
        assert!(fires("zipfs mount archive.zip /mnt", "tcl8.6", "W002"));
    }

    #[test]
    fn namespace_which_command_probe_does_not_flag_unknown() {
        // `namespace which -command foo` is an existence PROBE — it returns ""
        // for an unknown command rather than failing, so probing a name no
        // command defines must NOT draw W123.  (Navigation to a command that
        // *does* exist still works; that's a separate reference.)
        let src = "namespace which -command no_such_command_xyz\n";
        assert!(
            !fires(src, D, "W123"),
            "namespace which probe must not W123: {:?}",
            analyser_diags(src, D),
        );
    }

    #[test]
    fn proc_shadowing_ensemble_command_suppresses_w001() {
        // tclsh8.6: `proc string {op args} {...}` completely replaces the
        // builtin `string` ensemble at the call site — `string reverse x`
        // dispatches to the user proc, not the registry subcommand set, so
        // it must not be flagged "Unknown subcommand".  See FP-STY-17.
        let src = "proc string {op args} { return $op }\nstring reverse x\n";
        assert!(!fires(src, D, "W001"), "got {:?}", analyser_diags(src, D));
    }

    #[test]
    fn ensemble_shadowing_does_not_hide_a_genuinely_unknown_subcommand() {
        // The proc-shadow suppression above is scoped to `string` only — a
        // different, unshadowed ensemble in the same file still fires.
        let src = "proc string {op args} { return $op }\ninfo bogus\n";
        assert!(fires(src, D, "W001"), "got {:?}", analyser_diags(src, D));
    }

    #[test]
    fn dynamically_mapped_dict_ensemble_subcommand_suppresses_w001() {
        // FP: the real tcllib `dicttool.tcl` idiom patches the `dict`
        // ensemble's `-map` at
        // runtime to add `getnull` (`namespace ensemble configure dict -map
        // [dict replace [namespace ensemble configure dict -map] getnull
        // ::tcl::dict::getnull]`), which a static `SUBCOMMANDS` table can't
        // reflect. Must not fire "Unknown subcommand 'getnull' for 'dict'"
        // once the backing proc exists at `::tcl::dict::getnull` — hover
        // and definition already resolve the same call site correctly, and
        // W001 must agree with them.
        let src = "proc ::tcl::dict::getnull {dictionary args} {\n\
             if {[exists $dictionary {*}$args]} { get $dictionary {*}$args }\n\
             }\n\
             namespace ensemble configure dict -map \
             [dict replace [namespace ensemble configure dict -map] \
             getnull ::tcl::dict::getnull]\n\
             proc demo {} {\n\
             set clay [dict create a 1 b 2]\n\
             return [dict getnull $clay a]\n\
             }\n";
        assert!(!fires(src, D, "W001"), "got {:?}", analyser_diags(src, D));
    }

    #[test]
    fn dynamically_mapped_dict_ensemble_fix_is_not_overfit_to_getnull() {
        // FP — a second, differently-named sibling from the same real
        // tcllib idiom (`is_dict`), proving the fix isn't hardcoded to one
        // subcommand name. This block never calls bare `exists`/`get`, so it
        // exercises Part B in isolation from Part A.
        let src = "proc ::tcl::dict::is_dict {d} {\n\
             if {[catch {dict size $d} err]} { return 0 }\n\
             return 1\n\
             }\n\
             namespace ensemble configure dict -map \
             [dict replace [namespace ensemble configure dict -map] \
             is_dict ::tcl::dict::is_dict]\n\
             dict is_dict [dict create a 1]\n";
        assert!(!fires(src, D, "W001"), "got {:?}", analyser_diags(src, D));
    }

    #[test]
    fn genuinely_unknown_dict_subcommand_still_fires_w001() {
        // TP — regression guard: a real, non-existent `dict` subcommand
        // (no proc named `zzzznotreal` anywhere, no ensemble patch) must
        // still fire — proves `dynamic_ensemble_subcommand_known` doesn't
        // over-suppress.
        let src = "proc demo {} {\n\
             set d [dict create a 1 b 2]\n\
             return [dict zzzznotreal $d a]\n\
             }\n";
        assert!(fires(src, D, "W001"), "got {:?}", analyser_diags(src, D));
    }

    #[test]
    fn dict_proc_at_conventional_location_without_ensemble_patch_is_an_accepted_false_negative() {
        // FN — deliberately ACCEPTED gap (the primary/simple design, chosen
        // over the more precise "observed an actual
        // `namespace ensemble configure -map` call" variant): a proc
        // defined at `::tcl::dict::<name>` is treated as "this ensemble
        // subcommand is known" even when the ensemble's `-map` was never
        // actually reconfigured to include it. Real tclsh would still error
        // `unknown or ambiguous subcommand "stray"` here. If this gap is
        // ever closed (tracking whether `-map` was truly reconfigured),
        // this test's assertion flips and documents the improvement.
        let src = "proc ::tcl::dict::stray {d} { return $d }\n\
             dict stray [dict create a 1]\n";
        assert!(
            !fires(src, D, "W001"),
            "documents the accepted FN gap; got {:?}",
            analyser_diags(src, D),
        );
    }

    #[test]
    fn namespace_ensemble_configure_on_tk_suppresses_w001_for_systray_and_sysnotify() {
        // FP: the real `tk/library/systray.tcl` (and `print.tcl`, `fileicon.tcl`,
        // `accessibility.tcl`) idiom splices `systray`/`sysnotify` into the
        // *pre-existing, registry-builtin* `tk` ensemble via `namespace
        // ensemble configure tk -map [dict merge [namespace ensemble
        // configure tk -map] {systray ::tk::systray sysnotify
        // ::tk::sysnotify::sysnotify}]` — a `CONFIGURE`, not `CREATE`, on an
        // ensemble this file never itself created. tclsh9.0/8.6 both
        // confirm `tk systray create`/`tk sysnotify ...` are correct,
        // documented calls; must not fire "Unknown subcommand".
        let src = "proc ::tk::systray {args} {}\n\
             proc ::tk::sysnotify::sysnotify {a b} {}\n\
             namespace ensemble configure tk -map \
             [dict merge [namespace ensemble configure tk -map] \
             {systray ::tk::systray sysnotify ::tk::sysnotify::sysnotify}]\n\
             tk systray create -image book\n\
             tk sysnotify Alert message\n";
        assert!(!fires(src, D, "W001"), "got {:?}", analyser_diags(src, D));
    }

    #[test]
    fn namespace_ensemble_configure_genuinely_unknown_tk_subcommand_still_fires_w001() {
        // TP — regression guard: a real, non-existent `tk` subcommand (no
        // splice recorded for it) must still fire — proves
        // `statically_mapped_ensemble_subcommand_known` doesn't over-suppress
        // the whole `tk` ensemble once *any* subcommand has been spliced in.
        let src = "namespace ensemble configure tk -map \
             [dict merge [namespace ensemble configure tk -map] \
             {systray ::tk::systray}]\n\
             tk zzznotreal\n";
        assert!(fires(src, D, "W001"), "got {:?}", analyser_diags(src, D));
    }

    #[test]
    fn ensemble_without_implementation_namespace_is_unaffected_by_dynamic_map_check() {
        // TN — regression guard: `dynamic_ensemble_subcommand_known` is
        // inert for every ensemble whose `CommandSpec` doesn't set
        // `implementation_namespace` (only `dict`, currently) — a
        // same-named proc existing elsewhere must not suppress an unrelated
        // ensemble's genuinely unknown subcommand.
        let src = "proc bogus {} {}\nstring bogus hello\n";
        assert!(fires(src, D, "W001"), "got {:?}", analyser_diags(src, D));
    }

    #[test]
    fn error_diagnostics_have_a_span() {
        // The error anchors at the start of the script. The diagnostic carries
        // a byte `span`; assert it starts at offset 0 (the `set` token).
        let r = Analyser::new().analyse("set", D);
        assert!(!r.diagnostics.is_empty());
        assert_eq!(r.diagnostics[0].span.start(), 0);
    }

    #[test]
    fn multiline_diagnostic_anchors_on_offending_line() {
        // `break extra` sits on line 1; its span starts after the first line's
        // newline. We check the byte offset lands within the second line.
        let src = "set x 1\nbreak extra\nset y 2";
        let r = Analyser::new().analyse(src, D);
        let err = r
            .diagnostics
            .iter()
            .find(|d| d.severity == Severity::Error)
            .expect("an error");
        let line_start = src.find("break").unwrap();
        assert!(
            (err.span.start() as usize) >= line_start,
            "error span should be on the `break` line"
        );
    }

    // Read-before-set (W210), tclsh `can't read "x"`.

    #[test]
    fn read_before_set_warns_w210() {
        // tclsh8.6/9.0: `puts $x` → can't read "x": no such variable.
        assert_eq!(count("puts $x", D, "W210"), 1);
        let ds = analyser_diags("puts $x", D);
        assert!(
            ds.iter()
                .any(|(c, _, s)| c == "W210" && *s == Severity::Warning)
        );
    }

    #[test]
    fn read_before_set_in_expr_warns_w210() {
        // tclsh: `if {$x > 0} …` with x unset → can't read "x".
        assert_eq!(count("if {$x > 0} { puts yes }", D, "W210"), 1);
    }

    #[test]
    fn read_before_set_cleared_after_assignment() {
        assert!(!fires("set x 1\nputs $x", D, "W210"));
    }

    #[test]
    fn array_read_uses_base_variable_no_w210() {
        assert!(!fires("set arr(key) 1\nputs $arr(key)", D, "W210"));
    }

    // Output-var writers suppress W210 on the written var.
    // (regexp/scan/lassign write their target vars; reading them is safe.)

    #[test]
    fn regexp_capture_vars_not_read_before_set() {
        // The `email` read still fires (it is genuinely unset), but the capture
        // targets `user`/`domain` do not.
        assert_eq!(
            w210_for(
                "regexp {^(\\w+)@(\\w+)$} $email -> user domain\nputs $user",
                "user"
            ),
            0
        );
    }

    #[test]
    fn regexp_match_var_not_read_before_set() {
        assert_eq!(
            w210_for("regexp {\\d+} $text match\nputs $match", "match"),
            0
        );
    }

    #[test]
    fn scan_capture_vars_not_read_before_set() {
        assert_eq!(
            w210_for("scan \"42 hello\" \"%d %s\" num word\nputs $num", "num"),
            0
        );
    }

    #[test]
    fn lassign_vars_not_read_before_set() {
        assert_eq!(w210_for("lassign {a b c} x y z\nputs \"$x $y $z\"", "x"), 0);
    }

    // `regsub … result` writes its trailing `result` variable (recognised via
    // the registry's `VarWrite` arg-role, like `set`/`lassign`/`scan`), so a
    // later `$result` read is NOT read-before-set.
    // The `$text` argument is still unset and fires its own W210 (tclsh would
    // error on that first at runtime).
    #[test]
    fn regsub_result_var_suppresses_w210_at_top_level() {
        assert_eq!(
            w210_for("regsub {old} $text new result\nputs $result", "result"),
            0
        );
        // The unset input `$text` still reports read-before-set.
        assert_eq!(
            w210_for("regsub {old} $text new result\nputs $result", "text"),
            1
        );
    }

    // Unused / dead-store / paste hints (pure static heuristics).

    #[test]
    fn unused_assigned_variable_hint_w211() {
        // Heuristic (no direct tclsh analogue): `set x 1` never read.
        let ds = analyser_diags("proc foo {} { set x 1 }", D);
        assert!(
            ds.iter()
                .any(|(c, _, s)| c == "W211" && *s == Severity::Hint)
        );
    }

    #[test]
    fn used_variable_no_unused_hint() {
        assert!(!fires("proc foo {} { set x 1; puts $x }", D, "W211"));
    }

    #[test]
    fn dead_assignment_detected_w220() {
        // Heuristic: `set x 1; set x 2; puts $x` — first store is dead.
        let ds = analyser_diags("proc foo {} { set x 1; set x 2; puts $x }", D);
        let dead: Vec<_> = ds.iter().filter(|(c, _, _)| c == "W220").collect();
        assert_eq!(dead.len(), 1);
        assert!(dead[0].1.contains('x'));
    }

    // The trace names `::g`, the top-level store is spelled
    // `g`, and both name the same global variable; the write trace observes
    // every store (tclsh prints `trace` on each `set`), so W220 must stay
    // suppressed for the unqualified spelling exactly as it already is for
    // `set ::g …`.
    #[test]
    fn traced_global_unqualified_store_suppresses_w220() {
        let unqualified = "proc onw {a b c} { puts trace }\ntrace add variable ::g write ::onw\nset g 1\nset g 2\nputs $g";
        assert!(!fires(unqualified, D, "W220"));
        let qualified = "proc onw {a b c} { puts trace }\ntrace add variable ::g write ::onw\nset ::g 1\nset ::g 2\nputs $::g";
        assert!(!fires(qualified, D, "W220"));
    }

    #[test]
    fn paste_error_hint_for_duplicate_static_assignment_h300() {
        // Heuristic: repeated assignment of the *same* literal value.
        let ds = analyser_diags("proc foo {} { set x 0; set x 0; puts $x }", D);
        let h: Vec<_> = ds.iter().filter(|(c, _, _)| c == "H300").collect();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].2, Severity::Hint);
        assert!(h[0].1.contains('x'));
    }

    #[test]
    fn paste_error_not_emitted_when_value_changes_or_dynamic() {
        assert!(!fires(
            "proc foo {} { set x 0; set x 1; puts $x }",
            D,
            "H300"
        ));
        assert!(!fires(
            "proc foo {} { set x $y; set x $y; puts $x }",
            D,
            "H300"
        ));
    }

    // Constant-branch family (I230).

    #[test]
    fn constant_if_unreachable_branch_i230() {
        assert!(fires("if {1} { set x 1 } else { set y 2 }", D, "I230"));
    }

    #[test]
    fn constant_string_eq_and_double_equals_fold_i230() {
        // With x provably "foo", `$x == "foo"` / `$x eq "foo"` is always true →
        // alternate branch unreachable. tclsh: expr {"foo" == "foo"} → 1.
        for op in ["==", "eq"] {
            let src = format!("set x foo\nif {{$x {op} \"foo\"}} {{ puts hi }}");
            assert_eq!(count(&src, D, "I230"), 1, "expected I230 for {op:?}");
        }
    }

    #[test]
    fn constant_string_ne_and_bang_equals_fold_i230() {
        // `$x != "foo"` with x=="foo" is always false → then-branch unreachable.
        for op in ["!=", "ne"] {
            let src = format!("set x foo\nif {{$x {op} \"foo\"}} {{ puts hi }}");
            assert_eq!(count(&src, D, "I230"), 1, "expected I230 for {op:?}");
        }
    }

    #[test]
    fn infinite_loop_idiom_not_flagged_i230() {
        // `while 1` / `for … 1 …` are intentional infinite loops (exit via
        // break/return); a constant-true loop condition must not be I230.
        for src in [
            "proc f {} { while 1 { if {[g]} break } }",
            "proc f {} { while true { if {[g]} break } }",
            "proc f {} { for {set i 0} 1 {incr i} { if {$i > 9} break } }",
        ] {
            assert!(!fires(src, D, "I230"), "unexpected I230 for {src:?}");
        }
    }

    #[test]
    fn dead_while_zero_still_flagged() {
        // A constant-*false* loop condition means the body never runs.
        // This is reported as W240 (loop-never-executes) rather than I230;
        // the dead-loop fact is still surfaced.
        assert!(fires("proc f {} { while 0 { puts dead } }", D, "W240"));
    }

    // NOTE — no I231 for a constant switch: `switch 1 {1 {…} …}` does not fire
    // I231. The analyser + run_all_checks surface does not fold a constant
    // switch subject into an unreachable-arm diagnostic.
}

// `set` dual-shape role resolution, observed through behaviour.
mod set_dual_shape {
    use super::*;

    #[test]
    fn set_two_arg_is_write_one_arg_is_read() {
        // 2-arg `set x 1` is a write: defines `x`, no W210.
        assert!(!fires("set x 1\nputs $x", D, "W210"));
        assert!(
            Analyser::new()
                .analyse("set x 1", D)
                .global_scope
                .variables
                .contains_key("x")
        );
        // 1-arg `set x` is a read: does NOT define `x`.
        assert!(
            !Analyser::new()
                .analyse("set x", D)
                .global_scope
                .variables
                .contains_key("x")
        );
    }
}

// `when` body recursion is dialect-gated (iRules-only builtin).
mod when_dialect_gating {
    use super::*;

    #[test]
    fn when_body_not_analysed_under_plain_tcl() {
        // Under tcl8.6 `when` is an unknown command; its braced arg is opaque
        // data, NOT a handler script — so the body command `boguscmd` must not
        // get its own W123, and no spurious W210 on the body read.
        let src = "when HTTP_REQUEST {\n    boguscmd $undefvar\n}\n";
        let ds = analyser_diags(src, D);
        assert!(
            !ds.iter()
                .any(|(c, m, _)| c == "W123" && m.contains("boguscmd")),
            "when body must not be analysed under tcl8.6"
        );
        assert!(
            !ds.iter().any(|(c, _, _)| c == "W210"),
            "no spurious W210 in opaque body"
        );
    }

    #[test]
    fn when_body_analysed_under_irules() {
        // Under f5-irules `when` IS a handler; the body is analysed and the
        // bogus inner command earns its own W123.
        let src = "when HTTP_REQUEST {\n    boguscmd $undefvar\n}\n";
        let ds = analyser_diags(src, "f5-irules");
        assert_eq!(
            ds.iter()
                .filter(|(c, m, _)| c == "W123" && m.contains("boguscmd"))
                .count(),
            1,
            "when body IS analysed under f5-irules"
        );
    }
}

// Bodies of if/while/for/foreach/dict-for are walked.
mod control_flow {
    use super::*;

    fn vars(src: &str) -> std::collections::HashSet<String> {
        Analyser::new()
            .analyse(src, D)
            .global_scope
            .variables
            .keys()
            .cloned()
            .collect()
    }

    #[test]
    fn if_while_for_bodies_analysed() {
        assert!(vars("if {1} { set x 42 }").contains("x"));
        assert!(vars("while {1} { set x 42; break }").contains("x"));
        let v = vars("for {set i 0} {$i < 10} {incr i} { set x $i }");
        assert!(v.contains("i") && v.contains("x"));
    }

    #[test]
    fn if_expr_records_var_reference() {
        let r = Analyser::new().analyse("set x 1\nif {$x > 0} { set y 1 }", D);
        let xv = r.global_scope.variables.get("x").expect("x defined");
        assert!(!xv.references.is_empty());
    }

    #[test]
    fn foreach_defines_loop_var() {
        assert!(vars("foreach item {a b c} { puts $item }").contains("item"));
    }

    #[test]
    fn foreach_multi_var_each_defined_with_distinct_ranges() {
        let r = Analyser::new().analyse("foreach {a b c} {1 2 3} { puts $a }", D);
        for v in ["a", "b", "c"] {
            assert!(r.global_scope.variables.contains_key(v), "{v} missing");
        }
        // Each binding gets its own span, not the whole varList token's.
        let ra = r.global_scope.variables["a"].definition_span;
        let rb = r.global_scope.variables["b"].definition_span;
        let rc = r.global_scope.variables["c"].definition_span;
        assert_ne!(ra.start(), rb.start());
        assert_ne!(rb.start(), rc.start());
    }

    #[test]
    fn if_elseif_else_all_bodies_analysed() {
        let v = vars("if {$x} { set a 1 } elseif {$y} { set b 2 } else { set c 3 }");
        assert!(v.contains("a") && v.contains("b") && v.contains("c"));
    }

    #[test]
    fn dict_for_body_analysed() {
        assert!(vars("dict for {k v} $d { set seen 1 }").contains("seen"));
    }

    #[test]
    fn command_subst_inside_expr_records_outer_var() {
        // The analyser records the outer `n` but does not hoist the nested
        // `[set y 1]` write (inside the `[expr {…}]` command-substitution) into
        // `global_scope.variables`.
        let v = vars("set n [expr {[set y 1] + 2}]");
        assert!(v.contains("n"), "outer assignment `n` is recorded");
    }

    #[test]
    fn nested_proc_and_if_records_proc() {
        let src = "proc check {x} {\n    if {== $x 0} {\n        set result zero\n    } else {\n        set result nonzero\n    }\n    return $result\n}\n";
        let r = Analyser::new().analyse(src, D);
        assert!(r.global_scope.procs.contains_key("check"));
    }

    #[test]
    fn tcloo_method_body_in_method_scope() {
        let src =
            "oo::class create Dog {\n    method bark {} {\n        set message woof\n    }\n}\n";
        let r = Analyser::new().analyse(src, D);
        assert!(r.all_classes.contains_key("::Dog"));
        // The method scope is named `::Dog::bark`.
        let scope = r
            .global_scope
            .children
            .iter()
            .find(|c| c.name.ends_with("Dog::bark"))
            .expect("bark method scope");
        assert!(scope.variables.contains_key("message"));
    }
}

// Recorded regex literals.
mod regex_patterns {
    use super::*;

    fn pats(src: &str) -> Vec<(String, String)> {
        Analyser::new()
            .analyse(src, D)
            .regex_patterns
            .iter()
            .map(|p| (p.pattern.clone(), p.command.clone()))
            .collect()
    }

    #[test]
    fn regexp_simple_records_pattern_and_command() {
        let p = pats("regexp {^[a-z]+$} $str");
        assert_eq!(p, [("^[a-z]+$".to_string(), "regexp".to_string())]);
    }

    #[test]
    fn regexp_with_options_and_terminator_and_start() {
        assert_eq!(pats("regexp -nocase -expanded {\\d+} $str")[0].0, "\\d+");
        assert_eq!(pats("regexp -nocase -- {^test} $str")[0].0, "^test");
        assert_eq!(pats("regexp -start 5 {pattern} $str")[0].0, "pattern");
    }

    #[test]
    fn regsub_simple_and_with_options() {
        let p = pats("regsub {\\d+} $str replacement result");
        assert_eq!(p, [("\\d+".to_string(), "regsub".to_string())]);
        assert_eq!(
            pats("regsub -all -nocase {foo} $str bar result")[0].0,
            "foo"
        );
    }

    #[test]
    fn switch_regexp_braced_and_inline_record_arms() {
        for src in [
            "switch -regexp $x { {^a} {puts a} {^b} {puts b} }",
            "switch -regexp $x {^a} {puts a} {^b} {puts b}",
        ] {
            let p = pats(src);
            assert_eq!(p.len(), 2, "for {src:?}");
            let pset: Vec<_> = p.iter().map(|(pat, _)| pat.as_str()).collect();
            assert!(pset.contains(&"^a") && pset.contains(&"^b"));
            assert!(p.iter().all(|(_, c)| c == "switch"));
        }
    }

    #[test]
    fn switch_regexp_excludes_default_arm() {
        let p = pats("switch -regexp $x { {^a} {puts a} default {puts other} }");
        assert_eq!(p, [("^a".to_string(), "switch".to_string())]);
    }

    #[test]
    fn switch_glob_exact_default_record_no_regex() {
        assert!(pats("switch -glob $x { a* {puts a} b* {puts b} }").is_empty());
        assert!(pats("switch -exact $x { hello {puts hi} }").is_empty());
        assert!(pats("switch $x { hello {puts hi} }").is_empty());
    }

    #[test]
    fn no_regex_in_other_commands() {
        assert!(pats("set x 1\nputs hello\nif {$x > 0} { puts yes }").is_empty());
    }

    #[test]
    fn multiple_regex_commands_in_one_file() {
        let p = pats("regexp {^a} $x\nregsub {^b} $y c result");
        assert_eq!(p.len(), 2);
        let cmds: std::collections::HashSet<_> = p.iter().map(|(_, c)| c.clone()).collect();
        assert_eq!(
            cmds,
            ["regexp".to_string(), "regsub".to_string()]
                .into_iter()
                .collect()
        );
    }

    #[test]
    fn regexp_inside_proc_recorded() {
        let p = pats("proc check {s} { regexp {^\\d+$} $s }");
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].1, "regexp");
    }

    // Variable propagation.

    #[test]
    fn set_then_regexp_and_regsub_propagate_constant_pattern() {
        // `set pat {re}; regexp $pat …` records two patterns (def + use site).
        let p = pats("set pat {^\\d+$}\nregexp $pat $str");
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|(pat, _)| pat == "^\\d+$"));
        let p2 = pats("set pat {foo}\nregsub $pat $str bar result");
        assert_eq!(p2.len(), 2);
        assert!(p2.iter().all(|(pat, _)| pat == "foo"));
    }

    /// A rooted `::set` still binds its constant as `set` does: the
    /// binding reads the `CellWrite` declaration of the command the head
    /// resolves to, never the
    /// spelling (tclsh 8.4.20 to 9.1b0: `::set pat {^\d+$}; regexp $pat 123`
    /// is 1).
    #[test]
    fn a_rooted_set_propagates_its_constant_pattern() {
        let p = pats("::set pat {^\\d+$}\nregexp $pat $str");
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|(pat, _)| pat == "^\\d+$"));
    }

    #[test]
    fn set_then_switch_regexp_propagates() {
        let p = pats("set pat {^hello}\nswitch -regexp $x $pat {puts matched}");
        assert!(p.iter().any(|(pat, _)| pat == "^hello"));
    }

    #[test]
    fn dynamic_or_interpolated_pattern_not_recorded() {
        assert!(pats("set pat $dynamic_value\nregexp $pat $str").is_empty());
        assert!(pats("set pat \"^$prefix\"\nregexp $pat $str").is_empty());
        // Reassigned to non-constant loses tracking.
        assert!(pats("set pat {^\\d+}\nset pat $other\nregexp $pat $str").is_empty());
    }

    #[test]
    fn variable_pattern_in_proc_scope() {
        let p = pats("proc check {s} { set pat {^\\w+$}; regexp $pat $s }");
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|(pat, _)| pat == "^\\w+$"));
    }

    #[test]
    fn literal_and_variable_patterns_mixed() {
        let p = pats("set pat {^a}\nregexp $pat $str\nregexp {^b} $str2");
        let pset: Vec<_> = p.iter().map(|(pat, _)| pat.as_str()).collect();
        assert!(pset.contains(&"^a") && pset.contains(&"^b"));
    }
}

// package require / provide records.
mod package_require {
    use super::*;

    #[test]
    fn simple_require_no_version() {
        let r = Analyser::new().analyse("package require http", D);
        assert_eq!(r.package_requires.len(), 1);
        assert_eq!(r.package_requires[0].name, "http");
        assert!(r.package_requires[0].version.is_none());
    }

    #[test]
    fn require_with_version_and_exact() {
        for src in [
            "package require http 2.9",
            "package require -exact http 2.9",
        ] {
            let r = Analyser::new().analyse(src, D);
            assert_eq!(r.package_requires.len(), 1, "for {src:?}");
            assert_eq!(r.package_requires[0].name, "http");
            assert_eq!(r.package_requires[0].version.as_deref(), Some("2.9"));
        }
    }

    #[test]
    fn multiple_requires() {
        let r = Analyser::new().analyse("package require http\npackage require tls", D);
        assert_eq!(r.package_requires.len(), 2);
        let names: std::collections::HashSet<_> =
            r.package_requires.iter().map(|p| p.name.clone()).collect();
        assert_eq!(
            names,
            ["http".to_string(), "tls".to_string()]
                .into_iter()
                .collect()
        );
    }

    #[test]
    fn provide_and_unrelated_not_recorded() {
        assert!(
            Analyser::new()
                .analyse("package provide mylib 1.0", D)
                .package_requires
                .is_empty()
        );
        assert!(
            Analyser::new()
                .analyse("set x 42", D)
                .package_requires
                .is_empty()
        );
    }
}

// Unused proc parameters (W214) — pure static heuristic.
mod unused_proc_parameters {
    use super::*;

    fn w214(src: &str) -> Vec<String> {
        analyser_diags(src, D)
            .into_iter()
            .filter(|(c, _, _)| c == "W214")
            .map(|(_, m, _)| m)
            .collect()
    }

    #[test]
    fn unused_param_detected() {
        let w = w214("proc foo {x y} { puts $x }");
        assert_eq!(w.len(), 1);
        assert!(w[0].contains('y'));
        // Severity is Hint.
        assert!(
            analyser_diags("proc foo {x y} { puts $x }", D)
                .iter()
                .any(|(c, _, s)| c == "W214" && *s == Severity::Hint)
        );
    }

    #[test]
    fn unterminated_proc_body_is_not_flagged_at_the_file_start() {
        // Lowering recovers this procedure, but the analyser reads it as a
        // partial command and records no `ProcDef`; W214 used to fall back to
        // the whole command's span, a squiggle at 1:1.
        let src = "proc p {a b} {\n    foreach v $a {\n        set x 1\n";
        assert!(w214(src).is_empty(), "{:?}", analyser_diags(src, D));
        assert!(fires(src, D, "E203"));
    }

    #[test]
    fn apply_lambda_unused_param_still_flagged() {
        assert_eq!(w214("apply {{a b} {return $a}} 1 2").len(), 1);
    }

    #[test]
    fn all_params_used_no_warning() {
        assert!(w214("proc foo {a b} { puts $a; puts $b }").is_empty());
    }

    #[test]
    fn args_param_not_flagged() {
        // `args` is the variadic catch-all and is never "unused".
        assert!(w214("proc foo {args} { puts hello }").is_empty());
    }

    #[test]
    fn underscore_prefixed_param_is_still_flagged_rust_behaviour() {
        // A leading `_` is not treated as a deliberate "unused" marker —
        // `_unused` still fires W214.
        let w = w214("proc foo {_unused x} { puts $x }");
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("_unused"));
    }

    #[test]
    fn multiple_unused_params_each_flagged() {
        assert_eq!(w214("proc foo {a b c} { puts hello }").len(), 3);
    }

    #[test]
    fn param_used_in_return_or_branch_condition() {
        assert!(w214("proc foo {x} { return $x }").is_empty());
        assert!(w214("proc foo {x} { if {$x > 0} { puts yes } }").is_empty());
    }

    #[test]
    fn param_used_in_expr_alias_counts_as_read() {
        // interp alias for expr — refs inside the aliased expr arg are reads.
        let src = "interp alias {} = {} expr\nproc foo {x y} {\n    set result [= {$x + $y}]\n    return $result\n}\n";
        assert!(w214(src).is_empty());
    }

    #[test]
    fn param_used_in_dict_for_and_dict_map_bodies() {
        // dict for/map bodies are lowered into real CFG blocks in the analysis
        // build, so a param read nested in the body is a first-class SSA
        // use, with the deep body scan / text fallback as belt-and-braces.
        let used = [
            "proc f {but} {\n    dict for {k v} $d {\n        if {$but ne \"\"} { puts $but }\n    }\n}\n",
            "proc f {scale} {\n    dict map {k v} $d { expr {$v * $scale} }\n}\n",
            "proc foo {targetKey} {\n    set d [dict create]\n    dict for {k v} $d {\n        if {[dict exists $v $targetKey]} { puts hi }\n    }\n}\n",
        ];
        for src in used {
            assert!(w214(src).is_empty(), "unexpected W214 for {src:?}");
        }
    }

    #[test]
    fn unused_param_alongside_used_in_dict_for_still_flagged() {
        let src = "proc f {{count 0} other} {\n    dict for {k v} $d {\n        if {$count>0} { incr count }\n    }\n}\n";
        let w = w214(src);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("other"));
    }

    #[test]
    fn param_read_inside_catch_body() {
        assert!(w214("proc f {x} {\n    catch { puts $x }\n}\n").is_empty());
    }

    #[test]
    fn param_used_only_by_dict_with_or_update() {
        // dict with / dict update mark the dict var VAR_READ+VAR_WRITE; the read
        // must survive the defs filter.
        assert!(w214("proc f {pdata} {\n    dict with pdata {}\n}\n").is_empty());
        assert!(w214("proc f {d} {\n    dict update d k v {}\n}\n").is_empty());
    }

    #[test]
    fn pure_write_to_param_inside_opaque_body_still_flags() {
        let src = "proc f {x} {\n    dict for {k v} $d { set x 1 }\n}\n";
        let w = w214(src);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains('x'));
    }

    #[test]
    fn unrelated_namespaced_for_does_not_get_dict_body_fallback() {
        // Only ::tcl::dict::for|map get the synthetic body-arg fallback.
        let src = "proc f {x} {\n    ::my::for a b { set x 1 }\n}\n";
        let w = w214(src);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains('x'));
    }

    #[test]
    fn return_expr_and_cmd_subst_do_not_false_flag() {
        for src in [
            "proc foo {x} { return [expr {$x + 1}] }",
            "proc foo {x} { return [string length $x] }",
        ] {
            assert!(w214(src).is_empty(), "unexpected W214 for {src:?}");
        }
        // …but a genuinely-unused param still warns alongside.
        let w = w214("proc foo {x y} { return [expr {$x + 1}] }");
        assert_eq!(w.len(), 1);
        assert!(w[0].contains('y'));
    }

    #[test]
    fn dict_for_braced_data_word_use_divergence() {
        // `{$unused}` is a braced literal (braces inhibit substitution), so it
        // would not count as a use. The deep-body scan over the opaque
        // ::tcl::dict::for barrier does NOT flag `unused` here (it does not
        // exclude the braced data word), so no W214 fires.
        let src = "proc foo {used unused} {\n    set d [dict create]\n    dict for {k v} $d {\n        set msg {$unused}\n        puts $used\n    }\n}\n";
        assert!(
            w214(src).is_empty(),
            "Rust does not flag `unused` in this shape"
        );
    }

    // NOTE — trace-callback W214 (see `trace_callbacks` module): the analyser +
    // run_all_checks surface does NOT special-case trace callbacks, so W214
    // fires on a `trace add variable … watcher` callback's `name1 name2 op`
    // params. The control test `unrelated_proc_unused_param_still_flagged`
    // (which fires either way) covers this.
}

// Trace callbacks.
mod trace_callbacks {
    use super::*;

    #[test]
    fn unrelated_proc_unused_param_still_flagged() {
        // Whatever the trace-callback handling, an *unrelated* proc's unused
        // param must still fire W214.
        let src = "proc watcher {name1 name2 op} { puts hello }\nproc other {a b} { puts $a }\ntrace add variable x write watcher\n";
        // Message shape: `Parameter 'b' of proc '::other' is unused`.
        let w214: Vec<_> = analyser_diags(src, D)
            .into_iter()
            .filter(|(c, m, _)| c == "W214" && m.contains("'b'") && m.contains("::other"))
            .collect();
        assert_eq!(
            w214.len(),
            1,
            "unrelated `other`'s unused `b` must fire W214"
        );
    }
}

// interp alias records in `command_aliases`.
mod interp_alias {
    use super::*;

    fn alias(src: &str, name: &str) -> Option<(String, Vec<String>)> {
        Analyser::new()
            .analyse(src, D)
            .command_aliases
            .get(name)
            .map(|a| (a.target.clone(), a.extras.clone()))
    }

    #[test]
    fn alias_recorded_with_target() {
        assert_eq!(
            alias("interp alias {} = {} expr", "::="),
            Some(("expr".to_string(), vec![]))
        );
    }

    #[test]
    fn alias_with_prepended_args() {
        assert_eq!(
            alias("interp alias {} myput {} puts stdout", "::myput"),
            Some(("puts".to_string(), vec!["stdout".to_string()]))
        );
    }

    #[test]
    fn alias_non_current_interp_not_recorded() {
        assert!(alias("interp alias child = {} expr", "::=").is_none());
    }

    #[test]
    fn alias_qualified_name_normalised() {
        assert!(
            Analyser::new()
                .analyse("interp alias {} ::myexpr {} expr", D)
                .command_aliases
                .contains_key("::myexpr")
        );
    }

    #[test]
    fn alias_chain_not_resolved_transitively() {
        let src = "interp alias {} a {} b\ninterp alias {} b {} expr\n";
        assert_eq!(alias(src, "::a"), Some(("b".to_string(), vec![])));
        assert_eq!(alias(src, "::b"), Some(("expr".to_string(), vec![])));
    }

    #[test]
    fn alias_dynamic_name_not_recorded() {
        assert!(alias("set n \"=\"\ninterp alias {} $n {} expr", "::=").is_none());
    }

    #[test]
    fn alias_redefinition_overwrites() {
        let src = "interp alias {} myop {} expr\ninterp alias {} myop {} puts\n";
        assert_eq!(alias(src, "::myop"), Some(("puts".to_string(), vec![])));
    }

    #[test]
    fn alias_too_few_args_no_crash() {
        assert!(alias("interp alias {} = {}", "::=").is_none());
    }

    #[test]
    fn alias_target_in_child_interp_is_domain_qualified_945() {
        // A cross-domain alias deliberately crosses interpreter domains:
        // the current-interp `myexpr` runs the *child's* `expr`, so the
        // recorded target is qualified into the child's `@interp@` domain
        // — never treated as the parent's own `expr` — since skipping the
        // record entirely would lose the cross-domain link.
        assert_eq!(
            alias("interp alias {} myexpr child expr", "::myexpr"),
            Some(("::@interp@child::expr".to_string(), vec![])),
        );
    }

    #[test]
    fn alias_query_form_no_crash() {
        assert!(alias("interp alias {} myexpr", "::myexpr").is_none());
    }

    #[test]
    fn alias_for_expr_and_body_taking_commands_no_w214() {
        // Aliases for expr / eval / foreach route the role analysis through the
        // alias target, so params used via the alias are not W214.
        let cases = [
            "interp alias {} = {} expr\nproc foo {x y} {\n    set result [= {$x + $y}]\n    return $result\n}\n",
            "interp alias {} myeval {} eval\nproc foo {x} {\n    myeval { set y 1 }\n    return $x\n}\n",
            "interp alias {} myforeach {} foreach\nproc foo {items} {\n    myforeach item $items { puts $item }\n    return $item\n}\n",
        ];
        for src in cases {
            assert!(!fires(src, D, "W214"), "unexpected W214 for {src:?}");
        }
    }

    #[test]
    fn alias_resolved_from_namespace_and_global_fallback_no_w214() {
        let cases = [
            "interp alias {} ::math::= {} expr\nnamespace eval math {\n    proc calc {x y} {\n        set result [= {$x + $y}]\n        return $result\n    }\n}\n",
            "interp alias {} = {} expr\nnamespace eval utils {\n    proc calc {x y} {\n        set result [= {$x + $y}]\n        return $result\n    }\n}\n",
            "interp alias {} = {} expr\nproc calc {x y} {\n    set result [::= {$x + $y}]\n    return $result\n}\n",
        ];
        for src in cases {
            assert!(!fires(src, D, "W214"), "unexpected W214 for {src:?}");
        }
    }

    #[test]
    fn alias_standalone_expr_call_has_no_error() {
        let src = "interp alias {} = {} expr\n= {1 + 2}\n";
        assert!(
            !analyser_diags(src, D)
                .iter()
                .any(|(_, _, s)| *s == Severity::Error)
        );
    }

    #[test]
    fn real_world_file_shortcuts_record_extras() {
        let src = "interp alias {} cp {} file copy -force\ninterp alias {} mkdir {} file mkdir\ninterp alias {} rm {} file delete -force\n";
        assert_eq!(
            alias(src, "::cp"),
            Some((
                "file".to_string(),
                vec!["copy".to_string(), "-force".to_string()]
            ))
        );
        assert_eq!(
            alias(src, "::mkdir"),
            Some(("file".to_string(), vec!["mkdir".to_string()]))
        );
        assert_eq!(
            alias(src, "::rm"),
            Some((
                "file".to_string(),
                vec!["delete".to_string(), "-force".to_string()]
            ))
        );
    }

    #[test]
    fn real_world_safe_and_cross_interp_aliases_945() {
        // A dynamic source path bound by a tracked `set i [interp create
        // ...]` resolves through that binding rather
        // than aborting: `add` is defined *inside* `$i`'s domain (calling
        // `::api::add` back in the parent), so it homes under `$i`'s
        // synthetic `@interp@@autoname@<offset>` domain — never under the
        // bare `::add` a plain top-level alias would use.
        let safe = "set i [interp create -safe]\ninterp alias $i add {} ::api::add\nproc ::api::add {a b} {\n    return [expr {$a + $b}]\n}\n";
        assert!(alias(safe, "::add").is_none());
        assert_eq!(
            alias(safe, "::@interp@@autoname@6::add"),
            Some(("::api::add".to_string(), vec![])),
        );
        // A literal parent-side alias into a live child is tracked with a
        // domain-qualified target: `localGreet` runs
        // the child's `greet`, so navigation follows the alias link into
        // the child's `@interp@` domain, where `interp eval` homed the
        // proc's definition.
        let cross = "interp create child\ninterp eval child { proc greet {} { return hello } }\ninterp alias {} localGreet child greet\nlocalGreet\ninterp delete child\n";
        assert_eq!(
            alias(cross, "::localGreet"),
            Some(("::@interp@child::greet".to_string(), vec![])),
        );
    }

    #[test]
    fn real_world_dynamic_html_tag_aliases_not_tracked() {
        let src = "proc html_tag {tag args} { return \"<$tag>$args</$tag>\" }\nforeach tag {h1 h2 h3 p div span} {\n    interp alias {} $tag {} html_tag $tag\n}\n";
        assert!(alias(src, "::h1").is_none());
    }

    #[test]
    fn alias_deletion_form_keeps_prior_definition() {
        // `interp alias {} name {}` (4 args) deletes; not recorded as a new
        // alias, and the prior definition survives (we don't track deletions).
        let src = "interp alias {} myalias {} list\ninterp alias {} myalias {}\n";
        assert_eq!(alias(src, "::myalias"), Some(("list".to_string(), vec![])));
    }

    #[test]
    fn return_expr_alias_and_braced_no_w214() {
        let cases = [
            "proc foo {x} { return [expr {$x + 1}] }",
            "interp alias {} = {} expr\nproc pdPsCalc {width length} {\n    return [= {2*$width+2*$length}]\n}\n",
        ];
        for src in cases {
            assert!(!fires(src, D, "W214"), "unexpected W214 for {src:?}");
        }
    }

    #[test]
    fn issue_42_examples_no_w214() {
        let original = "interp alias {} = {} expr\nproc moveKeyInDict {dict key relPos} {\n    set keys [dkeys $dict]\n    set index [lsearch -exact $keys $key]\n    set newIndex [= {$index+$relPos}]\n    set prevKey [@ $keys $newIndex]\n    set newKeysOrder [lreplace [lreplace $keys $index $index $prevKey] $newIndex $newIndex $key]\n    foreach key $newKeysOrder {\n        dict append newDict $key [dget $dict $key]\n    }\n    return $newDict\n}\n";
        assert!(!fires(original, D, "W214"));
        let reopened = "interp alias {} = {} expr\nset scriptPath [file dirname [file normalize [info script]]]\nproc pdPsCalc {width length} {\n    return [= {2*$width+2*$length}]\n}\nset vSupply 2.0\nset inpFreq 850e6\n";
        assert!(!fires(reopened, D, "W214"));
    }
}

// interp_value_flow — `set VAR [interp create ...]`
// binds VAR to an interpreter-domain key, so a later dynamic `$VAR` operand
// to `interp alias` / `interp eval` / the handle's own object command can
// resolve through the tracked binding instead of abstaining outright.
mod interp_value_flow {
    use super::*;

    fn command_alias_targets(src: &str) -> std::collections::HashMap<String, String> {
        Analyser::new()
            .analyse(src, D)
            .command_aliases
            .iter()
            .map(|(k, v)| (k.clone(), v.target.clone()))
            .collect()
    }

    #[test]
    fn primary_repro_cross_domain_alias_through_tracked_binding_resolves() {
        // TP: tclsh9.0-verified, prints 42. `set s [interp create -safe]`
        // binds `s`; `interp alias $s greet {} ::app::Helper` must resolve
        // through that binding rather than abstaining outright because the
        // source path is dynamic text — otherwise `greet` is left
        // unresolved inside the child's eval body (spurious W123 + 0
        // definition locations).
        let src = "namespace eval ::app {}\nproc ::app::Helper {} { return 42 }\nset s [interp create -safe]\ninterp alias $s greet {} ::app::Helper\ninterp eval $s { greet }\n";
        assert!(codes(src, D).is_empty(), "{:?}", codes(src, D));
    }

    #[test]
    fn object_command_handle_eval_form_resolves_through_tracked_binding() {
        // TP — the object-command spelling (`$mpip eval { ... }`) doctools.tcl
        // actually uses, exercising `handle_interp_handle_eval_command` rather
        // than the literal `interp eval PATH` form. `$mpip eval {...}` is
        // itself a non-literal command dispatch — `mpip` is tracked only as
        // an interpreter handle, not a known TclOO object
        // (`var_command.rs`'s separate, unrelated dispatch-suppression
        // system), so it legitimately still draws W307 the same as any
        // other untracked `$var subcommand` call. What this fix controls is
        // narrower: `greet` must resolve *inside* the eval body — no W123
        // (unknown command) and no W140 (never-created interpreter).
        let src = "namespace eval ::app {}\nproc ::app::Helper {} { return 42 }\nset mpip [interp create -safe]\ninterp alias $mpip greet {} ::app::Helper\n$mpip eval { greet }\n";
        let diags = analyser_diags(src, D);
        assert!(
            diags.iter().all(|(c, _, _)| c != "W123" && c != "W140"),
            "{diags:?}"
        );
    }

    #[test]
    fn explicit_literal_name_variant_records_no_spurious_w140() {
        // TP — `set s [interp create -safe literalName]` must record
        // `literalName` in the interpreter map via the value-flow path, so a
        // later literal `interp eval literalName {...}` does not see an
        // apparently-uncreated interpreter, even though the path never
        // reaches `handle_interp_create_command` directly (it's nested
        // inside a `set`, not a bare top-level statement).
        let src = "namespace eval ::app {}\nproc ::app::Helper {} { return 42 }\nset s [interp create -safe literalName]\ninterp alias literalName greet {} ::app::Helper\ninterp eval literalName { greet }\n";
        assert!(!fires(src, D, "W140"), "{:?}", codes(src, D));
    }

    #[test]
    fn two_procs_sharing_a_variable_name_never_collide() {
        // TP — cross-contamination guard: each proc's
        // `set s [interp create -safe]` must get its own per-call-site
        // `@autoname@<offset>` domain, not one shared domain keyed off the
        // raw variable text `s` — sharing one domain would let makeA's
        // `helper` call resolve into makeB's definition.
        let src = "proc makeA {} {\n    set s [interp create -safe]\n    interp eval $s {\n        proc helper {} { return A }\n        helper\n    }\n}\nproc makeB {} {\n    set s [interp create -safe]\n    interp eval $s {\n        proc helper {} { return B }\n        helper\n    }\n}\n";
        let r = Analyser::new().analyse(src, D);
        let helper_keys: Vec<&String> = r
            .all_procs
            .keys()
            .filter(|k| k.ends_with("::helper"))
            .collect();
        assert_eq!(
            helper_keys.len(),
            2,
            "expected 2 distinct helper domains: {:?}",
            r.all_procs.keys().collect::<Vec<_>>()
        );
        assert_ne!(helper_keys[0], helper_keys[1]);
    }

    #[test]
    fn untracked_dynamic_interp_path_stays_conservative() {
        // FP guard — a `$VAR` never bound by `set VAR [interp create ...]`
        // (here a bare proc parameter) must stay exactly as conservative as
        // before this fix: no crash, no spurious W140 (existence stays
        // unknowable for a genuinely untracked dynamic path).
        let src = "proc useEval {ip} {\n    interp eval $ip { someCmd }\n}\n";
        assert!(!fires(src, D, "W140"), "{:?}", codes(src, D));
    }

    #[test]
    fn reassigning_the_variable_clears_the_stale_interp_binding() {
        // FP guard — a later plain-string `set` of the same variable must
        // clear the interp binding, so a stale domain is never resolved and
        // the cross-domain alias falls through exactly as it does today for
        // a genuinely-unresolvable dynamic src_path.
        let src = "namespace eval ::app {}\nproc ::app::Helper {} { return 42 }\nset mpip [interp create -safe]\nset mpip \"not an interpreter\"\ninterp alias $mpip greet {} ::app::Helper\n";
        assert!(
            command_alias_targets(src).is_empty(),
            "{:?}",
            command_alias_targets(src)
        );
    }

    #[test]
    fn existing_literal_top_level_behaviour_is_unchanged() {
        // TN — byte-for-byte unchanged control (scratchpad/audit/a): the
        // same shape as the primary repro, but with a literal path
        // throughout instead of a tracked variable binding.
        let src = "namespace eval ::app {}\nproc ::app::Helper {} { return 42 }\ninterp create -safe s\ninterp alias s greet {} ::app::Helper\ninterp eval s { greet }\n";
        assert!(codes(src, D).is_empty(), "{:?}", codes(src, D));
    }

    #[test]
    fn builtins_only_dynamic_interp_eval_body_stays_silent() {
        // TN — a tracked dynamic-path eval body containing only builtins
        // must stay diagnostic-free, confirming the fix doesn't newly
        // over-fire (scratchpad/audit/c).
        let src = "set s [interp create -safe]\ninterp eval $s {\n    set x 1\n    expr {$x + 1}\n    puts \"hi\"\n}\n";
        assert!(codes(src, D).is_empty(), "{:?}", codes(src, D));
    }

    #[test]
    fn builtins_only_literal_interp_eval_body_stays_silent() {
        // TN — the same false-fire (W210 on `x`) reproduced with a *literal*
        // interpreter path, no dynamic tracking involved at all: `interp
        // eval`'s script argument is a `Plain`-body-kind `ArgRole::Body`
        // (unlike an `if`/`while`/`catch` body, never flattened into its
        // own CFG since the target interpreter is opaque to static
        // analysis), so it was scanned as ordinary value text with no
        // notion of its own `set x 1` write before the later `$x` read.
        let src = "interp create child\ninterp eval child {\n    set x 1\n    expr {$x + 1}\n}\n";
        assert!(codes(src, D).is_empty(), "{:?}", codes(src, D));
    }

    /// The `@interp@<key>` synthetic namespaces a source's definitions
    /// land in — the observable projection of the interpreter-domain key.
    fn interp_domains(src: &str) -> Vec<String> {
        let mut keys: Vec<String> = Analyser::new()
            .analyse(src, D)
            .all_procs
            .keys()
            .filter_map(|k| k.split("::").find(|s| s.starts_with("@interp@")))
            .map(str::to_owned)
            .collect();
        keys.sort();
        keys.dedup();
        keys
    }

    #[test]
    fn braced_path_value_flow_key_matches_the_direct_handler_issue_1025() {
        // TP — `interp create {child}` names interpreter `child`
        // (tclsh8.6/9.0: `interp exists child` → 1, `interp slaves` →
        // `child`). The value-flow path must not `split_whitespace` the raw
        // substitution text: doing so would bind `$i` to `"{child}"`, a
        // domain the direct handler never records.
        let via_value = "set i [interp create {child}]\n$i eval { proc helper {} {} }\n";
        let direct = "interp create {child}\ninterp eval child { proc helper {} {} }\n";
        assert_eq!(
            interp_domains(via_value),
            interp_domains(direct),
            "value-flow and direct keys must agree"
        );
        assert_eq!(interp_domains(via_value), vec!["@interp@child".to_string()]);
    }

    #[test]
    fn nested_path_value_flow_key_matches_the_direct_handler_issue_1025() {
        // TP — `{parent child}` is one word: a descent path (tclsh8.6/9.0:
        // `interp create {parent child}` returns `parent child` and
        // `interp slaves parent` → `child`). `split_whitespace` must not
        // split it into `"{parent"` + `"child}"` and bind the first
        // fragment.
        let via_value = "interp create parent\nset i [interp create {parent child}]\n$i eval { proc helper {} {} }\n";
        let direct = "interp create parent\ninterp create {parent child}\ninterp eval {parent child} { proc helper {} {} }\n";
        assert_eq!(interp_domains(via_value), interp_domains(direct));
        assert!(
            interp_domains(via_value).contains(&"@interp@parent child".to_string()),
            "{:?}",
            interp_domains(via_value)
        );
    }

    #[test]
    fn braced_path_binding_links_a_later_literal_eval_issue_1025() {
        // TP — the linkage the diverging key broke: a proc defined through
        // the tracked `$i eval` handle must resolve for a later literal
        // `interp eval child` call, with no W123.
        let src = "set i [interp create {child}]\n$i eval { proc helper {} { return 1 } }\ninterp eval child { helper }\n";
        assert!(!fires(src, D, "W123"), "{:?}", codes(src, D));
        assert!(!fires(src, D, "W140"), "{:?}", codes(src, D));
    }

    #[test]
    fn synthetic_autoname_key_used_for_pathless_interp_create() {
        // TP — pins the synthetic per-call-site key convention (mirrors
        // `handle_namespace_eval_dynamic_target_gets_a_synthetic_span_keyed_name`'s
        // `@dynns@15` pin): a pathless `interp create` inside `set` gets an
        // `@autoname@<offset-of-the-substitution's-opening-bracket>` key,
        // not the variable's raw text, so `foo`'s definition homes under a
        // synthetic, call-site-unique domain rather than one keyed on `s`.
        let src = "set s [interp create -safe]\ninterp eval $s { proc foo {} {} }\n";
        let r = Analyser::new().analyse(src, D);
        assert!(
            r.all_procs.keys().any(|k| k.contains("@autoname@6")),
            "{:?}",
            r.all_procs.keys().collect::<Vec<_>>()
        );
    }
}

// rename — constant-folding a dynamic-but-resolvable
// `rename OLD NEW` argument instead of unconditionally giving up.
mod rename {
    use super::*;

    fn renamed_commands(src: &str) -> std::collections::HashMap<String, String> {
        Analyser::new().analyse(src, D).renamed_commands.clone()
    }

    #[test]
    fn static_rename_recorded_unchanged() {
        // TN — control check: a fully literal rename never even reaches
        // the new constant-folding resolver and must keep working
        // byte-for-byte as before.
        let src = "proc ::foo_impl {} { return impl }\nrename ::foo_impl ::foo\n";
        assert_eq!(
            renamed_commands(src).get("::foo"),
            Some(&"::foo_impl".to_string())
        );
    }

    #[test]
    fn single_var_old_name_resolves_via_constant_folding() {
        // TP — finding's own simplest repro #1: a single whole-word
        // `$var` holding a known-constant command name.
        let src = "proc ::foo_impl {} { return impl }\nset old ::foo_impl\nrename $old ::foo\n";
        assert_eq!(
            renamed_commands(src).get("::foo"),
            Some(&"::foo_impl".to_string())
        );
    }

    #[test]
    fn concatenated_var_new_name_resolves_via_constant_folding() {
        // TP — finding's own simplest repro #2: a literal-plus-`$var`
        // concatenation.
        let src = "proc ::foo_impl {} { return impl }\nset key impl\nrename ::foo_$key ::foo\n";
        assert_eq!(
            renamed_commands(src).get("::foo"),
            Some(&"::foo_impl".to_string())
        );
    }

    #[test]
    fn two_concatenated_vars_in_same_straight_line_scope_resolve() {
        // TP — both OLD and NEW built from resolvable variables in the
        // same straight-line proc scope, the closest Tier-1-fixable
        // approximation of the tcllib `json::SwitchTo` idiom (which
        // additionally needs a `foreach` var and a proc parameter — see
        // the two FN tests below, deliberately out of scope for Tier 1).
        let src = "namespace eval ::mypkg {}\n\
             proc ::mypkg::greet_tcl {name} { return \"hi $name\" }\n\
             proc ::mypkg::activate {} {\n    \
                 set c greet\n    \
                 set key tcl\n    \
                 rename ::mypkg::${c}_$key ::mypkg::${c}\n\
             }\n";
        assert_eq!(
            renamed_commands(src).get("::mypkg::greet"),
            Some(&"::mypkg::greet_tcl".to_string())
        );
    }

    #[test]
    fn genuinely_dynamic_value_stays_unresolved() {
        // TN — regression guard against over-eager folding: a value
        // that's never a compile-time constant (piped through `gets`)
        // must still be reported dynamic (no entry recorded).
        let src = "proc ::foo_impl {} { return impl }\nset old [gets stdin]\nrename $old ::foo\n";
        assert!(!renamed_commands(src).contains_key("::foo"));
    }

    #[test]
    fn foreach_loop_variable_over_a_literal_list_is_constant_folded() {
        // A `foreach VAR {literal list} { ... }` loop over a fully
        // literal list must bind `VAR` to each element in turn before
        // simulating the body's own `rename`/`proc` sub-commands (the two
        // constant-fold-sensitive callers go-to-definition/references/
        // rename care about), rather than leaving the loop variable out of
        // the constant-string lattice entirely. `renamed_commands` is
        // populated the same as if `c` had been a plain top-level `set`
        // constant.
        let src =
            "proc ::foo_impl {} { return impl }\nforeach c {foo} { rename ::${c}_impl ::${c} }\n";
        assert_eq!(
            renamed_commands(src).get("::foo"),
            Some(&"::foo_impl".to_string())
        );
    }

    #[test]
    fn foreach_over_a_braced_list_element_is_not_mis_split_on_whitespace() {
        // The literal-`foreach` simulation must parse its value as a real
        // Tcl list, not with `split_whitespace`: a braced element
        // `{bar baz}` in `foreach c {a {bar baz}} { proc ::$c {} {} }` is
        // exactly two elements — `a` and `bar baz` — never `{bar` + `baz}`,
        // so the re-dispatched `proc` never creates bogus commands
        // `::{bar` / `::baz}` and no brace-fragment proc is ever recorded.
        let procs = Analyser::new()
            .analyse("foreach c {a {bar baz}} { proc ::$c {} {} }\n", D)
            .all_procs;
        assert!(
            !procs.keys().any(|k| k.contains('{') || k.contains('}')),
            "no brace-fragment proc from a mis-split braced element: {:?}",
            procs.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn rename_target_set_only_in_a_conditional_branch_does_not_resolve() {
        // A `rename`/`source` target read from the last-write-wins const map
        // is unsound across an `if` join. Here `t`
        // is `::foo` straight-line but reassigned `::bar` inside an `if`
        // body, so at the `rename` it could be either — the analyser must
        // abstain (leave the rename dynamic), never pin it to the branch
        // value `::bar` the lexical map happens to hold last.
        let renamed = renamed_commands(
            "proc ::foo_impl {} {}\nset t ::foo\nif {$cond} { set t ::bar }\nrename ::foo_impl $t\n",
        );
        assert!(
            !renamed.contains_key("::bar") && !renamed.contains_key("::foo"),
            "a branch-dependent rename target must not resolve to either branch: {renamed:?}"
        );
    }

    #[test]
    fn rename_target_set_straight_line_still_resolves() {
        // Control for the above: without the conditional, the single
        // straight-line `set` dominates the `rename`, so it still resolves.
        let renamed =
            renamed_commands("proc ::foo_impl {} {}\nset t ::foo\nrename ::foo_impl $t\n");
        assert_eq!(renamed.get("::foo"), Some(&"::foo_impl".to_string()));
    }

    #[test]
    fn proc_parameter_is_not_constant_folded() {
        // FN (expected, documented — explicitly out of scope: closing this
        // needs interprocedural single-call-site literal-argument
        // propagation, a materially larger, separate feature).
        let src = "proc ::foo_impl {} { return impl }\n\
             proc activate {key} { rename ::foo_$key ::foo }\n\
             activate impl\n";
        assert!(!renamed_commands(src).contains_key("::foo"));
    }

    #[test]
    fn resolvable_dynamic_rename_no_longer_widens_has_dynamic_providers() {
        // TN: a dynamic-*looking* rename that resolves statically must not
        // set `has_dynamic_providers` — which otherwise blanket-suppresses
        // W123 for the whole file (diagnostics/unresolved.rs) — so W123
        // keeps firing on genuinely unknown commands elsewhere in the file.
        let src = "proc ::foo_impl {} { return impl }\nset old ::foo_impl\nrename $old ::foo\n";
        assert!(!Analyser::new().analyse(src, D).has_dynamic_providers);
    }

    #[test]
    fn unresolvable_rename_still_widens_has_dynamic_providers() {
        // TN — control check for the above: a genuinely unresolvable
        // dynamic rename must still widen `has_dynamic_providers`.
        let src = "proc ::foo_impl {} { return impl }\nset old [gets stdin]\nrename $old ::foo\n";
        assert!(Analyser::new().analyse(src, D).has_dynamic_providers);
    }
}

// EvalUplevelIndirectDispatch — a bare `$var` body of an
// `ArgRole::Body`-marked argument (`eval $cmd`, `uplevel #0 $cmd …`)
// dynamically evaluates $var's value as a script at runtime, whose first
// word is the command actually dispatched. `command_invocations` must
// record it: hover/go-to-definition reach it via an independent
// cursor-token walk, but references/rename read `command_invocations`
// directly, so it must appear there too.
mod eval_uplevel_indirect_dispatch {
    use super::*;

    fn invocations(
        src: &str,
    ) -> Vec<tcl_compiler::signature_scan::types::SignatureCommandInvocation> {
        Analyser::new().analyse(src, D).command_invocations.clone()
    }

    #[test]
    fn eval_of_a_list_computed_var_resolves_the_real_head() {
        // TP — the finding's own minimal repro: `eval $cmdD` where `$cmdD`
        // is built via `[list greetD World]` — a computed value, not a
        // simple lexical literal the *lowering*-phase's simpler const-map
        // can fold (see `try_lower_eval_static`'s `const_map_lookup`), so
        // only the analyser's own flow-sensitive SSA-based
        // `settle_const_dispatches` can resolve it. Real tclsh9.0/8.6-
        // verified: `eval $cmdD` dispatches to `greetD World`.
        let src = "proc greetD {n} {puts \"D $n\"}\nset cmdD [list greetD World]\neval $cmdD\n";
        let invs = invocations(src);
        assert!(
            invs.iter()
                .any(|i| i.indirect && i.resolved_qualified_name.as_deref() == Some("::greetD")),
            "expected an indirect invocation resolving to ::greetD: {invs:?}"
        );
        // The `greetD` word inside `[list greetD World]` is also a
        // separate, *direct*, rename-writable invocation at its own span
        // (byte 45..51, `&src[45..51] == "greetD"`) — the actual command
        // name as written, not just the `$cmdD` dispatch anchor.
        assert!(
            invs.iter().any(|i| !i.indirect
                && i.rename_safe
                && i.range == tcl_lexer::Span::new(45, 51)
                && i.resolved_qualified_name.as_deref() == Some("::greetD")),
            "expected a direct, rename-safe invocation anchored on greetD's own word: {invs:?}"
        );
    }

    #[test]
    fn uplevel_hash_zero_of_a_var_headed_script_resolves_the_real_head() {
        // TP — the real `tk/library/tearoff.tcl` `MenuDup`-analogue shape:
        // `uplevel #0 $cmd [list $w $newMenu]`. `$cmd`'s own value is the
        // command name; the trailing `[list …]` argument supplies its
        // arguments (uplevel concatenates all its post-level arguments into
        // one script). tclsh9.0/8.6-verified: dispatches to `target`.
        let src =
            "proc target {a b} {puts \"$a-$b\"}\nset cmd target\nuplevel #0 $cmd [list x y]\n";
        let invs = invocations(src);
        assert!(
            invs.iter()
                .any(|i| i.indirect && i.resolved_qualified_name.as_deref() == Some("::target")),
            "expected an indirect invocation resolving to ::target: {invs:?}"
        );
    }

    #[test]
    fn plain_eval_of_a_braced_literal_body_is_unaffected() {
        // TN — control check: the ordinary literal-body `eval {…}` shape
        // (handled entirely by `analyse_body`'s existing `Str`-token path)
        // must keep resolving exactly as before; the new `Var`-token branch
        // is additive, not a replacement.
        let src = "proc target {} { return hi }\neval { target }\n";
        let invs = invocations(src);
        assert!(
            invs.iter()
                .any(|i| !i.indirect && i.resolved_qualified_name.as_deref() == Some("::target")),
            "expected a direct (non-indirect) invocation resolving to ::target: {invs:?}"
        );
    }

    #[test]
    fn genuinely_dynamic_eval_body_stays_unresolved() {
        // TN — regression guard: a value with no provable constant origin
        // (piped through `gets`) must still abstain — no invocation
        // recorded, matching the analyser's existing conservative default.
        let src = "proc target {} { return hi }\nset cmd [gets stdin]\neval $cmd\n";
        let invs = invocations(src);
        assert!(
            !invs
                .iter()
                .any(|i| i.resolved_qualified_name.as_deref() == Some("::target")),
            "a genuinely dynamic eval body must not resolve: {invs:?}"
        );
    }

    #[test]
    fn resolves_identically_inside_a_proc_body() {
        // TN (confirms a hypothesis in the finding's own root-cause hint is
        // moot): the auditor flagged "worth checking whether per-proc
        // FunctionUnits reach settle_one_site with usable SSA/def-use data
        // the same way the top-level unit does" as a second, compounding
        // gap. Empirically it isn't one — `function_unit_at`/
        // `const_contributors` have no top-level-vs-proc special-casing,
        // and this resolves identically to the top-level repro above.
        let src = "proc greetD {n} {puts \"D $n\"}\nproc caller {} {\n    set cmdD [list greetD World]\n    eval $cmdD\n}\n";
        let invs = invocations(src);
        assert!(
            invs.iter()
                .any(|i| i.indirect && i.resolved_qualified_name.as_deref() == Some("::greetD")),
            "expected an indirect invocation resolving to ::greetD even inside a proc body: {invs:?}"
        );
    }
}

// `apply [list {params} {body} ns]` — the list-constructor lambda idiom.
// Each list element must reach the body walk with its list delimiters
// removed, exactly as a literal braced lambda does.
mod apply_list_lambda {
    use super::*;

    #[test]
    fn apply_list_constructor_body_element_is_delimiter_stripped() {
        // `resolve_dynamic_apply_lambda`'s `[list …]` path must strip each
        // element's list delimiters (zipped from the segmenter's `texts`,
        // the same shape the literal-lambda path uses) rather than slicing
        // raw source spans — otherwise a `{frobnicate arg}` body element
        // keeps its braces, the body re-segments as a single braced word,
        // and the real `frobnicate` call is never seen. With delimiters
        // stripped, the body walks as `frobnicate arg` and records
        // `frobnicate` as its own command invocation.
        let invs = Analyser::new()
            .analyse("apply [list {} {frobnicate arg} ::myns]\n", D)
            .command_invocations;
        assert!(
            invs.iter().any(|i| i.name == "frobnicate"),
            "apply [list ...] body must segment to the real `frobnicate` call: {:?}",
            invs.iter().map(|i| &i.name).collect::<Vec<_>>()
        );
    }
}

// `::tcl::dict::*` standalone spellings must carry the same analysis
// contract as the `dict` subcommands they mirror, not a
// `CommandSpec::DEFAULT` stub.
mod dict_qualified_specs {
    use super::*;

    #[test]
    fn qualified_dict_for_binds_loop_vars_and_walks_body() {
        // The standalone `::tcl::dict::for` must carry `dict for`'s arg-roles
        // (`LoopVarList` + `Body`) and its `DictFor` analyser hook, so its
        // body is analysed and `k`/`v` are bound — `CommandSpec::DEFAULT`
        // left it inert, so a call inside the body was never seen.
        let invs = Analyser::new()
            .analyse(
                "set d {a 1 b 2}\n::tcl::dict::for {k v} $d { frobnicate $k $v }\n",
                D,
            )
            .command_invocations;
        assert!(
            invs.iter().any(|i| i.name == "frobnicate"),
            "::tcl::dict::for body must be analysed like dict for: {:?}",
            invs.iter().map(|i| &i.name).collect::<Vec<_>>()
        );
    }

    #[test]
    fn qualified_dict_set_body_walks_a_nested_dict_for() {
        // A `::tcl::dict::for` nested inside another command's body still
        // carries its analysis contract, so the inner body's own call is
        // seen — a stronger check than a top-level call that the generic
        // walk would reach anyway.
        let invs = Analyser::new()
            .analyse(
                "proc p {d} { ::tcl::dict::for {k v} $d { frobnicate $k } }\n",
                D,
            )
            .command_invocations;
        assert!(
            invs.iter().any(|i| i.name == "frobnicate"),
            "nested ::tcl::dict::for body must be analysed: {:?}",
            invs.iter().map(|i| &i.name).collect::<Vec<_>>()
        );
    }
}

// TestW123UnresolvedCommand — unknown-command detection.
mod unresolved_command {
    use super::*;

    fn w123(src: &str) -> Vec<String> {
        analyser_diags(src, D)
            .into_iter()
            .filter(|(c, _, _)| c == "W123")
            .map(|(_, m, _)| m)
            .collect()
    }

    #[test]
    fn unknown_command_emits_w123() {
        let d = w123("mycommand a b c");
        assert_eq!(d.len(), 1);
        assert!(d[0].contains("mycommand"));
    }

    #[test]
    fn known_builtin_and_user_proc_no_w123() {
        assert!(w123("set x 1").is_empty());
        assert!(w123("proc mycommand {x} { puts $x }\nmycommand hello").is_empty());
        // Forward-defined proc still suppresses.
        assert!(w123("mycommand hello\nproc mycommand {x} { puts $x }").is_empty());
    }

    #[test]
    fn namespace_qualified_and_variable_command_skipped() {
        assert!(w123("::myns::cmd arg1").is_empty());
        // `$cmd hello` — the head starts with `$`, not a literal command name.
        assert!(
            w123("set cmd puts\n$cmd hello")
                .iter()
                .all(|m| !m.contains("$cmd"))
        );
    }

    #[test]
    fn package_require_suppresses_w123() {
        // A `package require` may register the missing command at runtime →
        // suppressed (e.g. `package require Tk` provides `button`).
        assert!(w123("package require Tk\nbutton .b -text hi").is_empty());
    }

    #[test]
    fn dynamic_providers_suppress_w123() {
        // `has_dynamic_providers` gates W123 exactly as it gates W120: a
        // `load` / `auto_path` mutation / dynamic import may register
        // commands at runtime the analyser can't see, so the resolvable
        // command set is unknowable and W123 must abstain file-wide.
        for src in [
            "load mylib.so\nmycommand arg1",
            "lappend auto_path /opt/mylib\nmycmd arg",
            "namespace import ::foo::[computed]::*\nbar arg",
        ] {
            assert!(w123(src).is_empty(), "expected no W123 for {src:?}");
        }
    }

    #[test]
    fn glob_namespace_import_suppresses_matching_tail_only() {
        // A literal glob import provides every source command matching the
        // pattern's tail — `render_box` matches `render_*` (silent), while an
        // unrelated name matches nothing and still fires.
        let src = "namespace import ::acme::widgets::render_*\nrender_box 10 20\nfrobnicate 1\n";
        let d = w123(src);
        assert_eq!(d.len(), 1, "only the unrelated name fires; got {d:?}");
        assert!(d[0].contains("frobnicate"));
        // A full `*` tail conservatively resolves every bare name (the
        // imported namespace's export set is unknowable single-file).
        assert!(w123("namespace import ::foo::*\nbar arg").is_empty());
    }

    #[test]
    fn literal_namespace_import_suppresses_exactly_that_name() {
        let src =
            "namespace import ::acme::widgets::render_box\nrender_box 10 20\nrender_circle 5\n";
        let d = w123(src);
        assert_eq!(d.len(), 1, "only the un-imported name fires; got {d:?}");
        assert!(d[0].contains("render_circle"));
    }

    #[test]
    fn bare_dict_ensemble_builtin_resolves_from_inside_tcl_dict_namespace() {
        // FP: `exists`/`get` are real,
        // separately-callable commands (`::tcl::dict::exists`,
        // `::tcl::dict::get`), backing the `dict` ensemble's own
        // subcommands (confirmed against tclsh9.0.4/8.6.14: `info commands
        // ::tcl::dict::*` lists them). A proc lexically defined *inside*
        // `::tcl::dict` (the real tcllib `dicttool.tcl` idiom) resolves a
        // bare call to them via ordinary current-namespace-then-global
        // lookup, so it must not fire W123 — isolated from any
        // `namespace ensemble configure` patching (tested separately) to
        // prove this half is a pure namespace-resolution fact.
        let src = "proc ::tcl::dict::myhelper {d k} {\n\
             if {[exists $d $k]} { return [get $d $k] }\n\
             return MISSING\n\
             }\n\
             ::tcl::dict::myhelper [dict create a 1 b 2] a\n";
        assert!(w123(src).is_empty(), "got {:?}", w123(src));
    }

    #[test]
    fn bare_dict_ensemble_builtin_outside_tcl_dict_namespace_still_fires_w123() {
        // TP — regression guard: `exists`/`get` called bare *outside*
        // `::tcl::dict` must still fire (tclsh-confirmed real error:
        // "invalid command name \"exists\"") — proves the fix is properly
        // namespace-scoped, not a blanket allow-list for these two names.
        let d = w123("proc foo {} { return [exists bar] }\n");
        assert_eq!(d.len(), 1, "got {d:?}");
        assert!(d[0].contains("exists"));
    }

    #[test]
    fn fully_qualified_tcl_dict_builtin_calls_are_unaffected() {
        // TN — regression guard: the qualified spelling already worked via
        // the pre-existing `name.contains("::")` conservative skip; the new
        // resolution-candidate check must not change that.
        let src = "proc demo {} {\n\
             set d [dict create a 1 b 2]\n\
             if {[::tcl::dict::exists $d a]} { return [::tcl::dict::get $d a] }\n\
             }\n";
        assert!(w123(src).is_empty(), "got {:?}", w123(src));
    }

    #[test]
    fn ordinary_namespace_bare_name_resolution_is_unaffected_by_dict_fix() {
        // TN — regression guard: the common case (a bare call resolving to
        // an ordinary user proc via its own namespace) must be unaffected by
        // the new resolution-candidate check, which is a no-op there (the
        // bare-name check above it already resolves it).
        assert!(
            w123(
                "namespace eval ::foo {\n\
                 proc helper {} { return 42 }\n\
                 proc bar {} { return [helper] }\n\
                 }\n"
            )
            .is_empty()
        );
    }

    // tcllib `textutil::adjust` submodule commands must be registered
    // under their real 3-segment name, not the umbrella-only 2-segment
    // name, so calls through the common `package require textutil::adjust;
    // namespace import textutil::adjust::*` idiom (georgtree_argparse's
    // `argparse.tcl:380-382`) resolve. Ground truth (tclsh 9.0.4 + real
    // tcllib-2.0): `package require
    // textutil::adjust` creates `::textutil::adjust::adjust` /
    // `::textutil::adjust::indent`, never a bare `::textutil::adjust`.
    mod textutil_adjust_idx3_idx4 {
        use super::*;

        #[test]
        fn qualified_submodule_calls_resolve_after_package_require() {
            // A call to the real, canonical name resolves once the
            // submodule package is required. Note `package require` (any
            // package, this file's
            // included) blanket-suppresses W123 file-wide (`emit_unresolved_
            // command_diagnostics`'s conservative "package may define
            // anything at runtime" gate) — so this pins that the call
            // resolves under the real-world idiom, while the two tests below
            // isolate the registry-data fact itself (no `package require` in
            // scope, so the file-wide suppression gate does not mask it).
            let src = "package require textutil::adjust\n\
                       namespace import textutil::adjust::*\n\
                       set a [adjust hello -length 20]\n\
                       set b [indent $a \"  \"]\n";
            assert!(w123(src).is_empty(), "got {:?}", w123(src));
        }

        #[test]
        fn qualified_submodule_names_are_directly_registry_known() {
            // TP, isolating the registry-data fact with no `package require`
            // in scope (so the blanket suppression gate above cannot mask
            // it): the literal, fully-qualified 3-segment names must be
            // directly known to W123's registry-name set.
            let src = "textutil::adjust::adjust hello -length 20\n\
                       textutil::adjust::indent hello \"  \"\n";
            assert!(w123(src).is_empty(), "got {:?}", w123(src));
        }

        #[test]
        fn a_bare_unimported_flat_name_still_unresolved() {
            // TN/FN contrast: with no `package require`, no `namespace
            // import`, and no umbrella alias in play, the *bare* flattened
            // names (`adjust`/`indent` with no qualification at all) are
            // correctly still unknown — the fix adds the submodule's real
            // names, it does not fabricate a global bare alias that only
            // the `textutil` umbrella actually provides.
            let d = w123("adjust hello -length 20\n");
            assert_eq!(d.len(), 1, "got {d:?}");
            assert!(d[0].contains("adjust"));
        }
    }

    #[test]
    fn coroutine_name_is_a_known_command() {
        // `coroutine NAME cmd ?arg …?` creates the command NAME
        // (`TclNRCoroutineObjCmd`) — calling it is not an unknown command,
        // while a typo'd name in the same file still fires.
        let src = "proc gen {} { while 1 { yield 1 } }\ncoroutine nextNum gen\nnextNum\n";
        assert!(w123(src).is_empty(), "got {:?}", w123(src));
        let typo = "proc gen {} { while 1 { yield 1 } }\ncoroutine nextNum gen\nnextNun\n";
        let d = w123(typo);
        assert_eq!(d.len(), 1, "the typo'd name fires; got {d:?}");
        assert!(d[0].contains("nextNun"));
    }

    #[test]
    fn interp_create_name_is_a_known_command() {
        // `interp create NAME` binds NAME as the child interpreter's
        // command — `NAME eval {…}` dispatches on it.
        assert!(w123("interp create child\nchild eval { puts hi }\n").is_empty());
        // The `-safe` flag at the name index is an option, never a name; a
        // missing name is auto-generated — nothing to record, nothing fires.
        assert!(w123("interp create -safe\n").is_empty());
        let r = Analyser::new().analyse("interp create -safe\n", D);
        assert!(
            !r.created_instance_commands.contains("-safe"),
            "an option flag must not be recorded as a created command"
        );
    }

    #[test]
    fn renamed_away_builtin_call_fires_w123() {
        // `rename puts {}` (or a rename-away) deletes the builtin — a later
        // call fails "invalid command name" (tclsh 9.0.4), so W123 fires.
        let d = w123("rename puts {}\nputs x\n");
        assert_eq!(d.len(), 1, "deleted builtin fires; got {d:?}");
        assert!(d[0].contains("'puts'"));
        assert_eq!(w123("rename puts myputs\nputs x\n").len(), 1);
        // The rename target stays known, and calls lexically BEFORE the
        // rename still resolve to the builtin.
        assert!(w123("rename puts myputs\nmyputs x\n").is_empty());
        assert!(w123("puts before\nrename puts myputs\n").is_empty());
        // A re-binding after the deletion makes the name callable again.
        assert!(w123("rename puts {}\nproc puts {args} {}\nputs x\n").is_empty());
        // A rename buried in a proc body is conditional — it runs only if
        // the proc is ever called — so the builtin stays known at top level.
        assert!(w123("proc hook {} { rename puts _p }\nputs hi\n").is_empty());
    }

    #[test]
    fn namespace_unknown_handler_suppresses_w123() {
        // Installing a per-namespace unknown handler (TIP 181) makes command
        // resolution unknowable — file-wide suppression, like a dynamic
        // `proc unknown`.
        let src = "proc handler {args} { puts $args }\nnamespace unknown handler\nmystery_cmd 1\n";
        assert!(w123(src).is_empty(), "got {:?}", w123(src));
        // The bare query form installs nothing; an empty handler resets to
        // the default — neither suppresses.
        assert_eq!(w123("namespace unknown\nmystery_cmd 1\n").len(), 1);
        assert_eq!(w123("namespace unknown {}\nmystery_cmd 1\n").len(), 1);
    }

    #[test]
    fn list_wrapped_namespace_unknown_installer_suppresses_w123() {
        // FP: `namespace eval $ns [list namespace
        // unknown $handler]` (tcllib's `namespacex::hook::Set` idiom) is
        // a `Cmd`-kind body — `analyse_body`'s literal-`{...}`-only gate
        // never walks it, and the generic nested-substitution scan
        // resolves the head to `list`, never `namespace unknown` — so
        // this installer shape must be recognised separately, or it stays
        // invisible to every path.
        let src = "proc handler {args} { puts $args }\nnamespace eval ::target [list namespace unknown handler]\nmystery_cmd 1\n";
        assert!(w123(src).is_empty(), "got {:?}", w123(src));
    }

    #[test]
    fn list_wrapped_namespace_unknown_full_tcllib_idiom_suppresses_w123() {
        // FP — the full attested shape (mirrors tcllib
        // modules/namespacex/namespacex.tcl:157-162's `hook::Set`, and
        // the finding's own repro): the installer is itself wrapped in
        // another proc, and the handler is installed from inside a
        // namespace body.
        let src = "proc ::hooklib::Set {ns handler} {\n    namespace eval $ns [list namespace unknown $handler]\n}\nnamespace eval ::target {\n    proc fallbackHandler {args} { return \"handled:$args\" }\n    ::hooklib::Set ::target [namespace code fallbackHandler]\n    proc run {} { return [mystery arg1 arg2] }\n}\n";
        assert!(w123(src).is_empty(), "got {:?}", w123(src));
    }

    #[test]
    fn list_wrapped_namespace_unknown_via_namespace_inscope_suppresses_w123() {
        // FP — `namespace inscope` shares the same
        // `AnalyserHookId::NamespaceEval` hook as `namespace eval`, so
        // one fix covers both call forms.
        let src = "proc handler {args} { puts $args }\nnamespace inscope ::target [list namespace unknown handler]\nmystery_cmd 1\n";
        assert!(w123(src).is_empty(), "got {:?}", w123(src));
    }

    #[test]
    fn list_wrapped_namespace_unknown_requires_the_exact_shape() {
        // TP — over-suppression guards: each of these must still fire
        // W123, proving the recogniser requires the literal `list
        // namespace unknown` head with a non-empty handler, not "any
        // list-wrapped namespace eval body".
        assert_eq!(
            w123("namespace eval ::target [list puts hello]\nmystery_cmd 1\n").len(),
            1,
            "an unrelated list-wrapped body must not suppress W123"
        );
        assert_eq!(
            w123("namespace eval ::target [list namespace export foo]\nmystery_cmd 1\n").len(),
            1,
            "a different namespace subcommand must not suppress W123"
        );
        assert_eq!(
            w123("namespace eval ::target [list namespace unknown]\nmystery_cmd 1\n").len(),
            1,
            "the bare query form installs nothing"
        );
        assert_eq!(
            w123("namespace eval ::target [list namespace unknown {}]\nmystery_cmd 1\n").len(),
            1,
            "an empty handler resets to the default, installs nothing"
        );
    }

    #[test]
    fn list_wrapped_namespace_unknown_does_not_blanket_suppress_the_namespace() {
        // TP — negative control: with no `namespace unknown` installer
        // anywhere, a genuinely unknown command inside the namespace
        // body must still be flagged.
        let src = "namespace eval ::target {\n    proc run {} { return [mystery arg1 arg2] }\n}\n";
        assert_eq!(w123(src).len(), 1);
    }

    #[test]
    fn list_wrapped_namespace_unknown_via_concat_is_a_known_remaining_gap() {
        // FP (documented, intentionally not covered) — the same idiom
        // built via `concat` instead of a literal `list` call is out of
        // scope: the recogniser is narrow to the exact attested
        // `list namespace unknown` shape. Pinned so nobody mistakes the
        // narrow fix for a full generalisation.
        let src = "proc handler {args} { puts $args }\nnamespace eval ::target [concat namespace unknown handler]\nmystery_cmd 1\n";
        assert_eq!(
            w123(src).len(),
            1,
            "concat-built installers are a documented, out-of-scope gap"
        );
    }

    #[test]
    fn static_rename_target_is_a_known_command() {
        // A static `rename OLD NEW` *defines* NEW (confirmed against tclsh
        // 9.0.4: `rename puts myputs; info commands myputs` lists it), so a
        // call to the renamed name must not draw W123 — while a genuinely
        // unknown name in the same file still does.
        assert!(w123("rename puts myputs\nmyputs hello").is_empty());
        assert_eq!(w123("rename puts myputs\nmyputz hello").len(), 1);
    }

    #[test]
    fn stub_directive_suppresses_w123() {
        let src = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub mycommand {arg1 arg2}\n# tcl-lsp: stubs-end\nmycommand x y\n";
        assert!(w123(src).is_empty());
    }

    #[test]
    fn alias_command_no_w123_and_alias_in_did_you_mean() {
        assert!(w123("interp alias {} = {} expr\n= {1 + 2}").is_empty());
        let d = w123("interp alias {} myput {} puts stdout\nmyptu hello");
        assert_eq!(d.len(), 1);
        assert!(d[0].contains("myput"));
    }

    // Did you mean?

    #[test]
    fn did_you_mean_suggestion_for_near_name() {
        // `putz` is one edit from `puts` (a real builtin).
        let r = Analyser::new().analyse("putz hello", D);
        let d: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.code.to_string() == "W123")
            .collect();
        assert_eq!(d.len(), 1);
        assert!(d[0].message.contains("puts"));
        assert!(!d[0].fixes.is_empty());
        assert_eq!(d[0].fixes[0].new_text, "puts");
    }

    #[test]
    fn no_suggestion_for_distant_name() {
        let d = w123("xyzzyplugh arg1");
        assert_eq!(d.len(), 1);
        assert!(!d[0].contains("did you mean"));
    }

    // Unknown-proc dispatch analysis.

    #[test]
    fn unknown_proc_switch_dispatch_covers_targets() {
        let handled = "proc unknown {cmd args} {\n    switch $cmd {\n        foo { puts foo }\n        bar { puts bar }\n    }\n}\nfoo x\nbar y\n";
        assert!(w123(handled).is_empty());
        let unhandled = "proc unknown {cmd args} {\n    switch $cmd {\n        foo { puts foo }\n    }\n}\nfoo x\nbaz y\n";
        let d = w123(unhandled);
        assert_eq!(d.len(), 1);
        assert!(d[0].contains("baz"));
    }

    #[test]
    fn unknown_proc_empty_stub_does_not_suppress() {
        let d = w123("proc unknown {args} {}\nmycommand arg1");
        assert_eq!(d.len(), 1);
        assert!(d[0].contains("mycommand"));
    }

    #[test]
    fn unknown_proc_opaque_dispatch_suppresses() {
        // chains-original / auto_load / exec / glob-switch make dispatch opaque.
        for src in [
            "proc unknown {cmd args} {\n    _original_unknown $cmd {*}$args\n}\nmycommand arg1\n",
            "proc unknown {cmd args} {\n    auto_load $cmd\n}\nmycommand arg1\n",
            "proc unknown {cmd args} {\n    exec $cmd {*}$args\n}\nmycommand arg1\n",
            "proc unknown {cmd args} {\n    switch -glob $cmd {\n        fo* { puts foo }\n    }\n}\nfoobar x\n",
        ] {
            assert!(w123(src).is_empty(), "unexpected W123 for {src:?}");
        }
    }

    #[test]
    fn unknown_if_else_chains_original_suppresses() {
        let src = "proc unknown {cmd args} {\n    if {$cmd eq \"foo\"} {\n        puts foo\n    } else {\n        _original_unknown $cmd {*}$args\n    }\n}\nbaz x\n";
        assert!(w123(src).is_empty());
        let r = Analyser::new().analyse(src, D);
        let upi = r.unknown_proc_info.as_ref().expect("upi");
        assert!(upi.chains_original);
    }

    #[test]
    fn multiple_unknown_procs_last_wins() {
        let src = "proc unknown {cmd args} {\n    _original_unknown $cmd {*}$args\n}\nproc unknown {cmd args} {\n    switch $cmd {\n        foo { puts foo }\n    }\n}\nfoo x\nbaz y\n";
        let r = Analyser::new().analyse(src, D);
        let upi = r.unknown_proc_info.as_ref().expect("upi");
        assert!(!upi.chains_original);
        assert!(upi.dispatch_targets.contains("foo"));
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code.to_string() == "W123" && d.message.contains("baz"))
        );
    }

    // Unknown_proc_info population.

    #[test]
    fn unknown_proc_info_populated_for_switch_dispatch() {
        let src = "proc unknown {cmd args} {\n    switch $cmd {\n        foo { puts foo }\n        bar { puts bar }\n    }\n}\n";
        let r = Analyser::new().analyse(src, D);
        let upi = r.unknown_proc_info.as_ref().expect("upi");
        assert!(upi.dispatch_targets.contains("foo"));
        assert!(upi.dispatch_targets.contains("bar"));
        assert!(!upi.empty_stub);
        assert!(!upi.chains_original);
    }

    #[test]
    fn unknown_proc_info_empty_stub_flag() {
        let r = Analyser::new().analyse("proc unknown {args} {}", D);
        assert!(r.unknown_proc_info.as_ref().expect("upi").empty_stub);
    }

    #[test]
    fn no_unknown_proc_info_by_default() {
        assert!(
            Analyser::new()
                .analyse("set x 1", D)
                .unknown_proc_info
                .is_none()
        );
    }

    #[test]
    fn unknown_glob_switch_sets_pattern_dispatch_flag() {
        let src = "proc unknown {cmd args} {\n    switch -glob $cmd {\n        fo* { puts foo }\n    }\n}\nfoobar x\n";
        let r = Analyser::new().analyse(src, D);
        let upi = r.unknown_proc_info.as_ref().expect("upi");
        assert!(upi.has_pattern_dispatch);
        assert!(!r.diagnostics.iter().any(|d| d.code.to_string() == "W123"));
    }

    #[test]
    fn tcl_unknown_qualified_recognised() {
        let src = "proc ::tcl::unknown {cmd args} {\n    switch $cmd {\n        foo { puts foo }\n    }\n}\n";
        let r = Analyser::new().analyse(src, D);
        let upi = r.unknown_proc_info.as_ref().expect("upi");
        assert!(upi.dispatch_targets.contains("foo"));
    }

    // Dead/live short-circuit arms.
    // The analyser surfaces W123 for an unknown command like `[missingCommand]`
    // even inside a provably-dead `&&`/`||`/`?:` arm (which tclsh never
    // executes). The *live*-arm control — where tclsh genuinely errors — is
    // below.

    #[test]
    fn live_short_circuit_arm_command_still_w123() {
        // tclsh: `expr {1 && [missingCommand]}` runs the right arm and errors.
        assert_eq!(w123("expr {1 && [missingCommand]}").len(), 1);
        assert_eq!(w123("expr {[missingCommand] && 1}").len(), 1);
        assert_eq!(
            w123("proc f {c} { expr {$c && [missingCommand]} }").len(),
            1
        );
    }
}

// `source` command extraction.
mod source_targets {
    use super::*;

    #[test]
    fn literal_source_recorded() {
        let r = Analyser::new().analyse("source lib/utils.tcl", D);
        assert_eq!(r.source_targets.len(), 1);
        assert_eq!(r.source_targets[0].raw_path, "lib/utils.tcl");
        assert!(r.source_targets[0].is_literal);
    }

    #[test]
    fn variable_and_cmd_subst_sources_not_literal() {
        let r = Analyser::new().analyse("source $dir/utils.tcl", D);
        assert_eq!(r.source_targets.len(), 1);
        assert!(!r.source_targets[0].is_literal);
        let r2 = Analyser::new().analyse(
            "source [file join [file dirname [info script]] helper.tcl]",
            D,
        );
        assert_eq!(r2.source_targets.len(), 1);
        assert!(!r2.source_targets[0].is_literal);
    }

    #[test]
    fn source_with_encoding_option() {
        let r = Analyser::new().analyse("source -encoding utf-8 myfile.tcl", D);
        assert_eq!(r.source_targets.len(), 1);
        assert_eq!(r.source_targets[0].raw_path, "myfile.tcl");
        assert!(r.source_targets[0].is_literal);
    }

    #[test]
    fn multiple_sources_mixed_literal() {
        let r = Analyser::new().analyse("source a.tcl\nsource b.tcl\nsource $c", D);
        assert_eq!(r.source_targets.len(), 3);
        assert!(r.source_targets[0].is_literal);
        assert!(r.source_targets[1].is_literal);
        assert!(!r.source_targets[2].is_literal);
    }
}

// TclOO class definition extraction.
mod tcloo_classes {
    use super::*;
    use tcl_compiler::analyser::ClassDef;

    fn class(src: &str, qn: &str) -> ClassDef {
        class_in(src, qn, D)
    }

    /// [`class`] under an explicit dialect — for the members `TclOO` only
    /// gained in 9.0 (`classmethod`, `private`, `initialise`/`initialize`,
    /// `definitionnamespace`), which the 8.6 grammar rejects.
    fn class_in(src: &str, qn: &str, dialect: &str) -> ClassDef {
        Analyser::new()
            .analyse(src, dialect)
            .all_classes
            .get(qn)
            .cloned()
            .expect("class recorded")
    }

    #[test]
    fn class_create_basic() {
        let cd = class(
            "oo::class create Dog {\n    method bark {} { return \"woof\" }\n}\n",
            "::Dog",
        );
        assert_eq!(cd.name, "Dog");
        assert_eq!(cd.metaclass, "oo::class");
        assert!(cd.methods.contains_key("bark"));
        assert_eq!(cd.methods["bark"].kind, "method");
    }

    #[test]
    fn class_superclass() {
        let src = "oo::class create Animal {\n    method speak {} { error \"abstract\" }\n}\noo::class create Dog {\n    superclass Animal\n    method bark {} { return \"woof\" }\n}\n";
        assert_eq!(class(src, "::Dog").superclasses, ["Animal"]);
    }

    /// Integration (full analyse → resolved hierarchy): a bare
    /// `superclass Base` in a deeply-nested `::a::b::Sub`, where `Base` exists
    /// only in an *ancestor* namespace (`::a::Base`) and the tail is ambiguous
    /// (a second `::x::Base`), must NOT resolve — real Tcl errors there.  The
    /// former ancestor walk manufactured a `Sub ⊂ ::a::Base` edge.
    #[test]
    fn class_superclass_no_ancestor_namespace_walk() {
        let src = "namespace eval ::a {\n    oo::class create Base {}\n}\nnamespace eval ::x {\n    oo::class create Base {}\n}\nnamespace eval ::a::b {\n    oo::class create Sub {\n        superclass Base\n    }\n}\n";
        let analysis = Analyser::new().analyse(src, D).clone();
        let h = analysis.class_hierarchy();
        assert!(
            !h.is_subtype("::a::b::Sub", "::a::Base"),
            "must not manufacture an ancestor-namespace inheritance edge"
        );
    }

    /// TP: a base in the class's own namespace resolves, so
    /// the inheritance edge is real.
    #[test]
    fn class_superclass_same_namespace_resolves() {
        let src = "namespace eval ::a {\n    oo::class create Base {}\n    oo::class create Sub {\n        superclass Base\n    }\n}\n";
        let analysis = Analyser::new().analyse(src, D).clone();
        assert!(
            analysis
                .class_hierarchy()
                .is_subtype("::a::Sub", "::a::Base"),
            "a same-namespace superclass must resolve"
        );
    }

    #[test]
    fn class_variables_and_constructor() {
        let src = "oo::class create Dog {\n    variable name breed\n    constructor {n b} { set name $n; set breed $b }\n}\n";
        let cd = class(src, "::Dog");
        assert_eq!(cd.variables, ["name", "breed"]);
        assert_eq!(cd.constructors.len(), 1);
        assert_eq!(cd.constructors[0].kind, "constructor");
        assert_eq!(
            cd.constructors[0]
                .params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["n", "b"]
        );
    }

    #[test]
    fn class_method_params() {
        let src = "oo::class create Calc {\n    method add {a b} { expr {$a + $b} }\n}\n";
        let cd = class(src, "::Calc");
        assert_eq!(
            cd.methods["add"]
                .params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    #[test]
    fn class_destructor() {
        let cd = class(
            "oo::class create Conn {\n    destructor { close $fd }\n}\n",
            "::Conn",
        );
        let d = cd.destructor.as_ref().expect("destructor");
        assert_eq!(d.kind, "destructor");
    }

    #[test]
    fn class_mixins() {
        let cd = class(
            "oo::class create Dog {\n    mixin Serializable Comparable\n}\n",
            "::Dog",
        );
        assert_eq!(cd.mixins, ["Serializable", "Comparable"]);
    }

    #[test]
    fn class_forward() {
        let cd = class(
            "oo::class create Dog {\n    forward run ::dog::run_impl\n}\n",
            "::Dog",
        );
        assert_eq!(cd.methods["run"].kind, "forward");
    }

    #[test]
    fn class_filter_export_unexport() {
        let src = "oo::class create Dog {\n    method bark {} {}\n    method internal {} {}\n    filter myfilter\n    export bark\n    unexport internal\n}\n";
        let cd = class(src, "::Dog");
        assert_eq!(cd.filters, ["myfilter"]);
        assert!(cd.exports.contains("bark"));
        assert!(cd.unexports.contains("internal"));
    }

    #[test]
    fn oo_define_body_merges_methods() {
        // `classmethod` is 9.0-only, so this merge case runs under tcl9.0.
        let src = "oo::class create Dog {\n    method bark {} { return \"woof\" }\n}\noo::define Dog {\n    method fetch {item} { return $item }\n    classmethod count {} { return 0 }\n}\n";
        let cd = class_in(src, "::Dog", "tcl9.0");
        assert!(cd.methods.contains_key("bark"));
        assert!(cd.methods.contains_key("fetch"));
        assert!(cd.class_methods.contains_key("count"));
    }

    #[test]
    fn oo_define_inline_and_partial_class() {
        let cd = class(
            "oo::define Dog method sit {} { return \"sitting\" }",
            "::Dog",
        );
        assert!(cd.methods.contains_key("sit"));
        // oo::define on an unseen class creates a partial ClassDef.
        let cd2 = class(
            "oo::define MyClass {\n    method foo {} {}\n}\n",
            "::MyClass",
        );
        assert!(cd2.methods.contains_key("foo"));
    }

    #[test]
    fn metaclass_variants() {
        let cfg = class(
            "oo::configurable create Point {\n    property x y\n}\n",
            "::Point",
        );
        assert_eq!(cfg.metaclass, "oo::configurable");
        assert!(cfg.properties.contains_key("x") && cfg.properties.contains_key("y"));
        assert_eq!(
            class(
                "oo::abstract create Shape {\n    method area {} { error \"abstract\" }\n}\n",
                "::Shape"
            )
            .metaclass,
            "oo::abstract"
        );
        assert_eq!(
            class(
                "oo::singleton create Logger {\n    method log {msg} { puts $msg }\n}\n",
                "::Logger"
            )
            .metaclass,
            "oo::singleton"
        );
    }

    #[test]
    fn fully_qualified_oo_class_head_normalised() {
        let cd = class(
            "::oo::class create ::Dog {\n    method bark {} { return woof }\n}\n",
            "::Dog",
        );
        assert_eq!(cd.metaclass, "oo::class");
    }

    #[test]
    fn method_body_instance_variables_in_scope() {
        let src = "oo::class create Dog {\n    variable name\n    constructor {n} { set name $n }\n    method bark {} { return $name }\n}\n";
        let r = Analyser::new().analyse(src, D);
        let bark = r
            .global_scope
            .children
            .iter()
            .find(|s| s.name.ends_with("Dog::bark"))
            .expect("bark scope");
        assert!(bark.variables.contains_key("name"));
    }

    #[test]
    fn classmethod_and_private_method() {
        // Both members are 9.0-only (TIP 478); under 8.6 they draw W002
        // instead, which `oo_90_only_members_*` below pins.
        let cd = class_in(
            "oo::class create Counter {\n    classmethod instances {} { return 0 }\n}\n",
            "::Counter",
            "tcl9.0",
        );
        assert_eq!(cd.class_methods["instances"].kind, "classmethod");
        let cd2 = class_in(
            "oo::class create Foo {\n    private method helper {} { return 1 }\n}\n",
            "::Foo",
            "tcl9.0",
        );
        assert_eq!(cd2.methods["helper"].visibility, "private");
    }

    #[test]
    fn class_in_namespace_and_registered_on_scope() {
        let src = "namespace eval shapes {\n    oo::class create Circle {\n        variable radius\n        method area {} { expr {3.14 * $radius * $radius} }\n    }\n}\n";
        let r = Analyser::new().analyse(src, D);
        assert!(r.all_classes.contains_key("::shapes::Circle"));
        let cd = &r.all_classes["::shapes::Circle"];
        assert_eq!(cd.variables, ["radius"]);
        assert!(cd.methods.contains_key("area"));
        // ClassDef registered on the enclosing scope by simple name.
        let r2 = Analyser::new().analyse("oo::class create Dog {\n    method bark {} {}\n}\n", D);
        assert!(r2.global_scope.classes.contains_key("Dog"));
    }

    #[test]
    fn self_method_body_is_walked_for_internal_diagnostics() {
        // TP: a wrong-arity call inside a `self method`/`private method`
        // body must draw a diagnostic — the body itself must be walked,
        // not just the literal keywords
        // "method"/"classmethod"/"constructor"/"destructor", with
        // "self"/"private" falling through untouched. `string length`
        // takes exactly one argument.
        let src = "oo::class create Widget {\n    self method make {n} {\n        string length a b c d\n        return \"made $n\"\n    }\n}\n";
        assert_eq!(
            count(src, D, "E003"),
            1,
            "the wrong-arity call inside a self-method body must now be walked: {:?}",
            codes(src, D)
        );
    }

    #[test]
    fn private_method_body_is_also_walked_for_internal_diagnostics() {
        // TP — the sibling gap `private method` shared with `self method`
        // (both go through the same `unwrap_wrapper_member`-based
        // `collect_method_body`), confirming the fix isn't scoped to
        // `self` alone.
        // `private` is 9.0-only, so the body walk is exercised under tcl9.0.
        let src = "oo::class create Widget {\n    private method helper {} {\n        string length a b c d\n    }\n}\n";
        assert_eq!(
            count(src, "tcl9.0", "E003"),
            1,
            "the wrong-arity call inside a private-method body must now be walked: {:?}",
            codes(src, "tcl9.0")
        );
    }

    /// The `TclOO` definition members Tcl added in 9.0 — `classmethod`
    /// (TIP 478), `private`, `initialise`/`initialize`, and
    /// `definitionnamespace` (TIP 524) — do not exist in the 8.6 grammar.
    ///
    /// Oracle: each of the three call shapes below fails on real tclsh8.6
    /// with `invalid command name "<member>"` and succeeds on tclsh9.0
    /// (probes cm2 / cm3 / cm4). The registry's hover text already said
    /// "Tcl 9.0 also added the classmethod, private, initialise/initialize,
    /// and definitionnamespace subcommands (none exist under Tcl 8.6)"
    /// while the analyser accepted them silently.
    #[test]
    fn oo_90_only_members_are_flagged_under_86() {
        // Shape 1 — a member inside the metaclass's own `create` body.
        for member in [
            "classmethod count {} { return 0 }",
            "private { method secret {} { return s } }",
            "initialise { set n 1 }",
            "initialize { set n 1 }",
            "definitionnamespace ::mydefs",
        ] {
            let src =
                format!("oo::class create Dog {{\n    method bark {{}} {{}}\n    {member}\n}}\n");
            assert!(
                fires(&src, D, "W002"),
                "[create body] {member:?} must draw W002 under tcl8.6; got {:?}",
                codes(&src, D)
            );
            // Shape 2 — the same member inside an `oo::define Cls { … }` block.
            let block = format!(
                "oo::class create Dog {{ method bark {{}} {{}} }}\noo::define Dog {{\n    {member}\n}}\n"
            );
            assert!(
                fires(&block, D, "W002"),
                "[oo::define block] {member:?} must draw W002 under tcl8.6; got {:?}",
                codes(&block, D)
            );
            // Shape 3 — the single-command `oo::define Cls <member> …` form.
            let single = format!(
                "oo::class create Dog {{ method bark {{}} {{}} }}\noo::define Dog {member}\n"
            );
            assert!(
                fires(&single, D, "W002"),
                "[oo::define single] {member:?} must draw W002 under tcl8.6; got {:?}",
                codes(&single, D)
            );
        }
    }

    /// TN — the same three shapes are clean under tcl9.0, where the members
    /// exist.
    #[test]
    fn oo_90_only_members_are_clean_under_90() {
        for member in [
            "classmethod count {} { return 0 }",
            "private { method secret {} { return s } }",
            "initialise { set n 1 }",
            "definitionnamespace ::mydefs",
        ] {
            for src in [
                format!("oo::class create Dog {{\n    method bark {{}} {{}}\n    {member}\n}}\n"),
                format!(
                    "oo::class create Dog {{ method bark {{}} {{}} }}\noo::define Dog {{\n    {member}\n}}\n"
                ),
                format!(
                    "oo::class create Dog {{ method bark {{}} {{}} }}\noo::define Dog {member}\n"
                ),
            ] {
                assert!(
                    !fires(&src, "tcl9.0", "W002"),
                    "{member:?} exists in 9.0 and must be clean; got {:?}",
                    codes(&src, "tcl9.0")
                );
            }
        }
    }

    /// Reporting a 9.0-only member must not *erase* it: the analyser still
    /// records the member under 8.6, so go-to-definition, references,
    /// rename, document symbols, and code lenses keep working over the code
    /// the user actually wrote. Same contract as the whole-command W002,
    /// which reports a dialect-unavailable command while the analyser goes
    /// on modelling the call.
    #[test]
    fn a_gated_oo_member_is_reported_but_still_recorded() {
        let cd = class_in(
            "oo::class create Counter {\n    classmethod instances {} { return 0 }\n}\n",
            "::Counter",
            D,
        );
        assert!(
            cd.class_methods.contains_key("instances"),
            "the classmethod must still be recorded under tcl8.6; got {:?}",
            cd.class_methods.keys().collect::<Vec<_>>()
        );
        let cd2 = class_in(
            "oo::class create Dog { }\noo::define Dog classmethod count {} { return 0 }\n",
            "::Dog",
            D,
        );
        assert!(
            cd2.class_methods.contains_key("count"),
            "the single-command form's member must still be recorded; got {:?}",
            cd2.class_methods.keys().collect::<Vec<_>>()
        );
    }

    /// TN — the members that have existed since `TclOO` shipped in 8.6 are
    /// never gated, in any of the three shapes.
    #[test]
    fn always_available_oo_members_are_clean_under_86() {
        for member in [
            "method bark {} { return \"woof\" }",
            "constructor {n} { set n $n }",
            "destructor { return }",
            "variable name",
            "forward run puts",
        ] {
            for src in [
                format!("oo::class create Dog {{\n    {member}\n}}\n"),
                format!("oo::class create Dog {{ }}\noo::define Dog {{\n    {member}\n}}\n"),
                format!("oo::class create Dog {{ }}\noo::define Dog {member}\n"),
            ] {
                assert!(
                    !fires(&src, D, "W002"),
                    "{member:?} is 8.6 `TclOO` and must be clean; got {:?}",
                    codes(&src, D)
                );
            }
        }
    }

    #[test]
    fn self_method_declaration_site_recorded_as_a_classmethod() {
        // TP — proves Part 1 alone (record shape + span), independent of
        // the definition.rs-side call-site receiver-resolution bug Part 2
        // fixes.
        let cd = class(
            "oo::class create Widget {\n    self method make {n} { return \"made $n\" }\n}\n",
            "::Widget",
        );
        assert!(!cd.methods.contains_key("make"));
        let md = cd
            .class_methods
            .get("make")
            .expect("recorded as a classmethod");
        assert_eq!(md.kind, "classmethod");
        assert!(md.is_self_method);
    }
}

// oo::Helpers::link — ClassDef::linked_members population.
// Consumer-side (definition/hover resolution) is covered in
// tcl-lsp-core; this module is about `collect_oo_links` itself.
mod oo_link {
    use super::*;
    use tcl_compiler::analyser::ClassDef;

    fn class(src: &str, qn: &str) -> ClassDef {
        Analyser::new()
            .analyse(src, D)
            .all_classes
            .get(qn)
            .cloned()
            .expect("class recorded")
    }

    #[test]
    fn single_name_link_records_alias_to_itself() {
        let cd = class(
            "oo::class create C {\n    constructor {} { link foo }\n    method foo {x} { return $x }\n}\n",
            "::C",
        );
        assert_eq!(
            cd.linked_members.get("foo").map(String::as_str),
            Some("foo")
        );
    }

    #[test]
    fn two_element_link_records_alias_to_a_different_target() {
        let cd = class(
            "oo::class create C {\n    constructor {} { link {shortcut realMethod} }\n    method realMethod {x} { return $x }\n}\n",
            "::C",
        );
        assert_eq!(
            cd.linked_members.get("shortcut").map(String::as_str),
            Some("realMethod")
        );
    }

    #[test]
    fn link_called_from_destructor_is_recorded() {
        // TP — `collect_method_body` covers constructor/method/destructor
        // uniformly, and the link scan must too.
        let cd = class(
            "oo::class create C {\n    method foo {x} {return $x}\n    destructor { link foo }\n}\n",
            "::C",
        );
        assert_eq!(
            cd.linked_members.get("foo").map(String::as_str),
            Some("foo")
        );
    }

    #[test]
    fn multiple_single_name_aliases_in_one_link_call_all_record() {
        // `link foo bar` is TWO independent one-element arguments, not a
        // single two-element pair — both must be recorded.
        let cd = class(
            "oo::class create C {\n    constructor {} { link foo bar }\n    method foo {x} {return $x}\n    method bar {y} {return $y}\n}\n",
            "::C",
        );
        assert_eq!(
            cd.linked_members.get("foo").map(String::as_str),
            Some("foo")
        );
        assert_eq!(
            cd.linked_members.get("bar").map(String::as_str),
            Some("bar")
        );
    }

    #[test]
    fn links_from_different_method_bodies_all_accumulate() {
        // Links recorded from different member bodies (not just the
        // constructor) must all accumulate onto the same ClassDef.
        let cd = class(
            "oo::class create C {\n    constructor {} { link foo }\n    method setup {} { link bar }\n    method foo {x} {return $x}\n    method bar {y} {return $y}\n}\n",
            "::C",
        );
        assert_eq!(
            cd.linked_members.get("foo").map(String::as_str),
            Some("foo")
        );
        assert_eq!(
            cd.linked_members.get("bar").map(String::as_str),
            Some("bar")
        );
    }

    #[test]
    fn dynamic_link_target_is_not_recorded() {
        // TN — a dynamic `link $which` is skipped (mirrors
        // `detect_interp_alias`'s literal-only requirement): no
        // fabricated alias, conservative fallback to "not reachable".
        let cd = class(
            "oo::class create C {\n    variable which\n    constructor {w} { set which $w; link $which }\n    method foo {x} {return $x}\n}\n",
            "::C",
        );
        assert!(cd.linked_members.is_empty(), "{:?}", cd.linked_members);
    }

    #[test]
    fn link_for_one_name_does_not_blanket_legitimize_others() {
        // Precision guard — a link for a DIFFERENT name must not
        // blanket-legitimise every bareword in the class.
        let cd = class(
            "oo::class create C {\n    constructor {} { link foo }\n    method foo {x} {return $x}\n    method other {y} {return $y}\n}\n",
            "::C",
        );
        assert!(cd.linked_members.contains_key("foo"));
        assert!(!cd.linked_members.contains_key("other"));
    }

    #[test]
    fn link_nested_inside_a_conditional_is_not_recorded() {
        // Deliberately shallow — only a top-level `link` call is
        // recognised, not one nested inside an `if`/`catch`/… body
        // argument (matches `scan_my_method_region`'s own accepted
        // scope boundary for this class of problem).
        let cd = class(
            "oo::class create C {\n    constructor {} { if {1} { link foo } }\n    method foo {x} {return $x}\n}\n",
            "::C",
        );
        assert!(cd.linked_members.is_empty(), "{:?}", cd.linked_members);
    }

    #[test]
    fn link_is_not_recorded_under_a_dialect_without_it() {
        // The head is recognised through the registry's
        // `TCLOO_BINDS_METHOD_ALIAS` trait, not by its spelling, so an 8.5
        // dialect — which has no TclOO at all, let alone `oo::Helpers::link`
        // — records nothing. (tclsh 8.6.14 without `ooutil` likewise:
        // `invalid command name "link"` even inside a method.)
        let cd = class(
            "oo::class create C {\n    constructor {} { link foo }\n    method foo {x} { return $x }\n}\n",
            "::C",
        );
        assert!(cd.linked_members.contains_key("foo"));
        let cd85 = Analyser::new()
            .analyse(
                "oo::class create C {\n    constructor {} { link foo }\n    method foo {x} { return $x }\n}\n",
                "tcl8.5",
            )
            .all_classes
            .get("::C")
            .cloned();
        assert!(
            cd85.is_none_or(|c| c.linked_members.is_empty()),
            "no `link` in the 8.5 registry, so no aliases",
        );
    }
}

// The `oo::Helpers` family is method-context-scoped.
//
// tclsh 9.0.4, at the top level:
//     link foo          -> invalid command name "link"
//     my foo            -> invalid command name "my"
//     next / nextto     -> invalid command name "next" / "nextto"
//     self              -> invalid command name "self"
//     classvariable v   -> invalid command name "classvariable"
//     info commands ::link  -> {}   (empty)
// and inside `oo::class create C { method m {} { … } }`:
//     namespace current -> ::oo::Obj22       namespace path -> ::oo::Helpers
//     namespace which -command link -> ::oo::Helpers::link
//     namespace which -command my   -> ::oo::Obj22::my   (NOT a helper)
// while an `apply` lambda written inside that same method body loses the
// context entirely (`invalid command name "link"` / `"my"` / `"self"`).
//
// tclsh 8.6.14 agrees for the four members it has (`next`/`nextto`/`self`
// are `::oo::Helpers::*`, `my` is `::oo::ObjN::my`), and adding
// `::oo::Helpers::link` the way Tcllib's `ooutil` does still leaves the
// top-level bare `link` an `invalid command name`.
mod oo_helpers_scoping {
    use super::*;

    /// Every family member, with the dialect that has it.
    const FAMILY: &[(&str, &str)] = &[
        ("link", "tcl9.0"),
        ("my", "tcl8.6"),
        ("next", "tcl8.6"),
        ("nextto", "tcl8.6"),
        ("self", "tcl8.6"),
        ("classvariable", "tcl9.0"),
    ];

    #[test]
    fn top_level_use_draws_w123() {
        for (word, dialect) in FAMILY {
            let src = format!("{word} foo\n");
            assert!(
                fires(&src, dialect, "W123"),
                "top-level `{word}` is `invalid command name` in real Tcl",
            );
        }
    }

    #[test]
    fn method_body_use_is_clean() {
        for (word, dialect) in FAMILY {
            let src = format!(
                "oo::class create C {{\n    method foo {{}} {{ return 1 }}\n    method m {{}} {{ {word} foo }}\n}}\n"
            );
            assert!(
                !fires(&src, dialect, "W123"),
                "`{word}` resolves inside a method body: {:?}",
                codes(&src, dialect),
            );
        }
    }

    #[test]
    fn constructor_destructor_and_class_side_bodies_are_clean() {
        // tclsh 9.0.4: `link`/`self`/`my` all work in a constructor, a
        // destructor, a `self method` body, and an `oo::objdefine method`
        // body.
        for (word, dialect) in FAMILY {
            for body in [
                format!(
                    "oo::class create C {{\n    method foo {{}} {{ return 1 }}\n    constructor {{}} {{ {word} foo }}\n}}\n"
                ),
                format!(
                    "oo::class create C {{\n    method foo {{}} {{ return 1 }}\n    destructor {{ {word} foo }}\n}}\n"
                ),
                format!(
                    "oo::class create C {{\n    method foo {{}} {{ return 1 }}\n    self method cm {{}} {{ {word} foo }}\n}}\n"
                ),
                format!(
                    "oo::class create C {{}}\nC create c1\noo::objdefine c1 {{\n    method om {{}} {{ {word} foo }}\n}}\n"
                ),
            ] {
                assert!(
                    !fires(&body, dialect, "W123"),
                    "`{word}` resolves in every method context: {:?}\n{body}",
                    codes(&body, dialect),
                );
            }
        }
    }

    #[test]
    fn apply_lambda_inside_a_method_body_draws_w123() {
        // TP — `apply` runs its body in the global namespace, so the object
        // context is gone (tclsh 9.0.4, inside a method:
        // `apply {{} { link Helper }}` -> `invalid command name "link"`).
        for (word, dialect) in FAMILY {
            let src = format!(
                "oo::class create C {{\n    method foo {{}} {{ return 1 }}\n    method m {{}} {{ apply {{{{}} {{ {word} foo }}}} }}\n}}\n"
            );
            assert!(
                fires(&src, dialect, "W123"),
                "an apply lambda loses the method context: {:?}",
                codes(&src, dialect),
            );
        }
    }

    #[test]
    fn a_linked_bareword_resolves_inside_the_objects_method_bodies() {
        // TN — `link foo` installs a real command `foo` in the object's own
        // namespace that dispatches `my foo` (tclsh 9.0.4: after `link
        // Helper` in a constructor, `namespace which -command Helper`
        // answers `::oo::ObjN::Helper` from every method body), so a later
        // bare `foo 1` is not an unknown command.
        let src = "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} {\n        link foo\n        return [foo 1]\n    }\n}\n";
        assert!(!fires(src, "tcl9.0", "W123"), "{:?}", codes(src, "tcl9.0"));
    }

    #[test]
    fn an_unlinked_sibling_method_bareword_still_draws_w123() {
        // TP — `link` for one name must not blanket-legitimise every
        // bareword in the class: tclsh 9.0.4 raises `invalid command name
        // "other"` for an un-linked sibling method called bare.
        let src = "oo::class create Widget {\n    method foo {x} { return $x }\n    method other {} { return 2 }\n    method bar {} {\n        link foo\n        return [other]\n    }\n}\n";
        assert!(fires(src, "tcl9.0", "W123"), "{:?}", codes(src, "tcl9.0"));
    }

    #[test]
    fn a_linked_bareword_still_draws_w123_at_the_top_level() {
        // TP — the alias lives in the object's namespace, so it is not
        // callable from outside a method body.
        let src = "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} { link foo }\n}\nfoo 1\n";
        assert!(fires(src, "tcl9.0", "W123"), "{:?}", codes(src, "tcl9.0"));
    }

    #[test]
    fn proc_body_draws_w123() {
        // TP — an ordinary proc is not a method context, however it is
        // nested.
        for (word, dialect) in FAMILY {
            let src = format!("proc helper {{}} {{ {word} foo }}\n");
            assert!(fires(&src, dialect, "W123"), "`{word}` in a plain proc");
        }
    }

    #[test]
    fn qualified_spelling_resolves_anywhere() {
        // TN — `::oo::Helpers::link` is a genuine global command
        // (`info commands ::oo::Helpers::link` answers it under tclsh
        // 9.0.4); calling it outside a method is a *runtime* error, not an
        // unknown command.
        for spelling in [
            "::oo::Helpers::link foo",
            "oo::Helpers::link foo",
            "::oo::Helpers::self",
            "::oo::Helpers::classvariable v",
        ] {
            let src = format!("{spelling}\n");
            assert!(
                !fires(&src, "tcl9.0", "W123"),
                "{spelling}: {:?}",
                codes(&src, "tcl9.0"),
            );
        }
    }

    #[test]
    fn a_user_proc_of_the_same_name_still_resolves_at_the_top_level() {
        // FP guard — the scope rule must not swallow a real, user-defined
        // global command that happens to share the name.
        let src = "proc link {args} { return $args }\nlink foo\n";
        assert!(!fires(src, "tcl9.0", "W123"), "{:?}", codes(src, "tcl9.0"));
    }

    /// A class-level `initialise` / `initialize` body, both spellings.
    fn init_body(word: &str, spelling: &str) -> String {
        format!(
            "oo::class create C {{\n    {spelling} {{\n        {word} foo\n    }}\n    method m {{}} {{ return 1 }}\n}}\n"
        )
    }

    /// **W123 keys on resolution, and the family genuinely resolves in a
    /// class `initialise` body** — so it must stay silent there.
    ///
    /// tclsh 9.0.4, inside `oo::class create ::P { initialize { … } }`:
    /// `namespace current` is `::oo::Obj20`, `namespace path` is
    /// `::oo::Helpers ::oo`, and `namespace which -command link` answers
    /// `::oo::Helpers::link` — exactly as it does in a method body. Warning
    /// "unknown command" here would be a plain false positive.
    #[test]
    fn init_body_use_draws_no_w123() {
        for (word, _) in FAMILY {
            for spelling in ["initialize", "initialise"] {
                let src = init_body(word, spelling);
                assert!(
                    !fires(&src, "tcl9.0", "W123"),
                    "`{word}` resolves in an `{spelling}` body: {:?}",
                    codes(&src, "tcl9.0"),
                );
            }
        }
    }

    /// ...but **callability** is a different fact, and the two diverge in
    /// exactly this body.
    ///
    /// Same interpreter, same frame: every `::oo::Helpers` member raises
    /// `… may only be called from inside a method` when actually called,
    /// while `my` runs — it is `::oo::Obj20::my`, the *class object's* own
    /// dispatch command, and `my new` there really does make an instance.
    /// So the scope tree must mark the init frame as "resolves, but not a
    /// method frame".
    #[test]
    fn init_body_is_not_a_method_frame_but_still_reaches_oo_helpers() {
        use tcl_compiler::analyser::{
            innermost_scope_is_oo_method_frame, innermost_scope_reaches_oo_helpers,
        };
        let src = init_body("link", "initialize");
        let mut a = Analyser::new();
        let result = a.analyse(&src, "tcl9.0").clone();
        let init_off = u32::try_from(src.find("link foo").expect("the init-body call")).unwrap();
        let method_off = u32::try_from(src.find("return 1").expect("the method body")).unwrap();
        assert!(
            innermost_scope_reaches_oo_helpers(&result.global_scope, init_off),
            "an `initialize` body has ::oo::Helpers on its namespace path",
        );
        assert!(
            !innermost_scope_is_oo_method_frame(&result.global_scope, init_off),
            "an `initialize` body is not a method invocation",
        );
        // A real method body answers `true` to both, and the top level to
        // neither — the two predicates must not have collapsed into one.
        assert!(innermost_scope_reaches_oo_helpers(
            &result.global_scope,
            method_off
        ));
        assert!(innermost_scope_is_oo_method_frame(
            &result.global_scope,
            method_off
        ));
        assert!(!innermost_scope_reaches_oo_helpers(&result.global_scope, 0));
        assert!(!innermost_scope_is_oo_method_frame(&result.global_scope, 0));
    }

    /// The per-class `initialise` scoping must
    /// survive being marked "not a method frame": two sibling classes'
    /// same-named class variables stay independent.
    #[test]
    fn init_body_scoping_still_separates_sibling_classes() {
        let src = "oo::class create A {\n    initialize { variable Colours {red} }\n}\noo::class create B {\n    initialize { variable Colours {blue} }\n}\n";
        assert!(!fires(src, "tcl9.0", "W123"), "{:?}", codes(src, "tcl9.0"));
    }
}

// Diagnostics keyed on command name must hit identically across bare /
// qualified / aliased spellings.
//
// Several of these equalities hold (W211 set, W215/W216, the W210
// variable/upvar/global suppressions); others do NOT — qualified `::unset` and
// aliased `unset` do not currently canonicalise to the W213 path. Each arm is
// asserted against the actual verdict, with the exceptions flagged inline.
mod canonicalisation_matrix {
    use super::*;

    // W215 (unreachable variable name).

    #[test]
    fn w215_brace_in_var_name() {
        // `set "weird}name" 1` makes a var no $-form can read. Heuristic, but the
        // unreachability is verified against tclsh's ${...} parser semantics.
        let ds = analyser_diags("set \"weird}name\" 1", D);
        let w215: Vec<_> = ds.iter().filter(|(c, _, _)| c == "W215").collect();
        assert_eq!(w215.len(), 1);
        assert!(w215[0].1.contains("weird}name"));
        assert!(w215[0].1.contains('}'));
    }

    #[test]
    fn w215_trailing_backslash_in_var_name() {
        // `set "back\\" 1` creates `back\`. Under the Tcl 9 nesting rule
        // `${back\}` reads the `\}` as an inert pair and runs out of input
        // (missing close-brace) — unreachable, W215 fires (verified against
        // tclsh 9.0.3). Under the 8.x first-`}` rule there is no backslash
        // processing: `${back\}` simply names `back\` — reachable, silent.
        let ds = analyser_diags("set \"back\\\\\" 1", "tcl9.0");
        let w215: Vec<_> = ds.iter().filter(|(c, _, _)| c == "W215").collect();
        assert_eq!(w215.len(), 1);
        assert!(w215[0].1.contains("trailing") || w215[0].1.contains("missing close-brace"));

        assert!(
            !fires("set \"back\\\\\" 1", D, "W215"),
            "8.x reads ${{back\\}} as the name back\\ — reachable, no W215"
        );
    }

    #[test]
    fn w215_does_not_fire_when_brace_form_reaches_the_name() {
        // Names reachable via ${...} under BOTH `${…}` delimiting rules
        // (Tcl 9 nesting and the 8.x first-`}` scan): mid-name backslash
        // (no `}` involved) and ordinary names.
        for src in [
            "set \"back\\\\slash\" 1",
            "set \"foo-bar\" 1\nset normal 2\nset ::globalvar 3\nset arr(name) 4",
        ] {
            for dialect in [D, "tcl9.0"] {
                assert!(
                    !fires(src, dialect, "W215"),
                    "unexpected W215 for {src:?} under {dialect}"
                );
            }
        }
    }

    #[test]
    fn w215_balanced_inner_braces_are_dialect_dependent() {
        // A name with balanced inner braces is reachable only under the Tcl 9
        // nesting rule. tclsh8.6-verified: `set "a{b}c" 1; set ${a{b}c}` →
        // can't read "a{b" (the 8.x form ends at the FIRST `}`), while tclsh
        // 9.0.3 reads it fine.
        let src = "set \"a{b}c\" 1";
        assert!(
            !fires(src, "tcl9.0", "W215"),
            "Tcl 9 nesting reaches a{{b}}c — no W215"
        );
        assert!(
            fires(src, D, "W215"),
            "the 8.x first-close rule cannot reach a{{b}}c — W215 must fire"
        );
    }

    #[test]
    fn w215_close_paren_in_array_index() {
        let ds = analyser_diags("set \"arr(weird)stuff)\" 1", D);
        let w215: Vec<_> = ds.iter().filter(|(c, _, _)| c == "W215").collect();
        assert_eq!(w215.len(), 1);
        assert!(w215[0].1.contains("array element index contains ')'"));
    }

    // W216 (brace-then-paren array misuse).

    #[test]
    fn w216_brace_then_paren_with_fix() {
        let r = Analyser::new().analyse("set arr(name) hello\nputs ${arr}(name)", D);
        let w216: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.code.to_string() == "W216")
            .collect();
        assert_eq!(w216.len(), 1);
        assert!(!w216[0].fixes.is_empty());
        assert_eq!(w216[0].fixes[0].new_text, "$arr(name)");
    }

    #[test]
    fn w216_brace_array_with_dollar_index() {
        let r = Analyser::new().analyse("set foo bar\nputs ${arr($foo)}", D);
        let w216: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.code.to_string() == "W216")
            .collect();
        assert_eq!(w216.len(), 1);
        assert_eq!(w216[0].fixes[0].new_text, "$arr($foo)");
    }

    #[test]
    fn w216_funny_name_falls_back_to_set_indirection() {
        let r = Analyser::new().analyse("set \"funny name\" 1\nputs ${funny name($foo)}", D);
        let w216: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.code.to_string() == "W216")
            .collect();
        assert_eq!(w216.len(), 1);
        assert_eq!(w216[0].fixes[0].new_text, "[set \"funny name($foo)\"]");
    }

    #[test]
    fn w216_does_not_fire_on_correct_forms() {
        for src in [
            "puts ${arr(name)}",
            "puts $arr($foo)",
            "puts ${arr}",
            "set foo bar\nputs $arr($foo)",
        ] {
            assert!(!fires(src, D, "W216"), "unexpected W216 for {src:?}");
        }
    }

    // W213 (unset of possibly-undefined var).

    #[test]
    fn w213_unset_bare_fires() {
        // tclsh: `unset x` on undefined x → can't unset "x": no such variable.
        assert_eq!(count("proc f {} { unset x }", D, "W213"), 1);
    }

    #[test]
    fn w213_nocomplain_silenced() {
        // `-nocomplain` opts out (tclsh suppresses the error too).
        assert_eq!(count("proc f {} { unset -nocomplain x }", D, "W213"), 0);
    }

    // Qualified `::unset x` and aliased `myunset x` do NOT fire W213 — the
    // qualified / aliased spelling is not canonicalised onto the W213 path on
    // this surface.
    #[test]
    fn w213_qualified_and_aliased_do_not_fire_rust_behaviour() {
        // The qualified / aliased spellings stay silent:
        assert_eq!(count("proc f {} { ::unset x }", D, "W213"), 0);
        assert_eq!(
            count(
                "interp alias {} myunset {} unset\nproc f {} { myunset x }",
                D,
                "W213"
            ),
            0
        );
        // The qualified+nocomplain combination is likewise silent.
        assert_eq!(count("proc f {} { ::unset -nocomplain x }", D, "W213"), 0);
    }

    // W211 (set but never used) canonicalisation.

    #[test]
    fn w211_set_bare_and_qualified_both_fire() {
        // Both bare `set y 1` and qualified `::set y 1` canonicalise to the W211
        // path.
        assert_eq!(count("proc f {} { set y 1 }", D, "W211"), 1);
        assert_eq!(count("proc f {} { ::set y 1 }", D, "W211"), 1);
    }

    // An aliased `s y 1` (→ set) does not fire W211 on this surface.
    #[test]
    fn w211_aliased_set_rust_behaviour() {
        let n = count("interp alias {} s {} set\nproc f {} { s y 1 }", D, "W211");
        // Record the actual count; the alias-rewrite-to-`set` W211 path is not
        // reproduced here.
        assert_eq!(
            n, 0,
            "aliased-set W211 not reproduced on this surface (divergence)"
        );
    }

    // W210 suppression by variable/upvar/global declarations.

    #[test]
    fn w210_variable_decl_silences_bare_and_qualified() {
        // `variable v` introduces v from the namespace → reading it is not W210.
        for decl in ["variable v", "::variable v"] {
            let src =
                format!("namespace eval ns {{ variable v; proc f {{}} {{ {decl}; puts $v }} }}");
            assert_eq!(w210_for(&src, "'v'"), 0, "for {decl:?}");
        }
    }

    #[test]
    fn w210_upvar_decl_silences_bare_and_qualified() {
        // `upvar 1 caller_v local` aliases `local`; reads are not W210. Both the
        // bare and `::upvar` qualified spellings canonicalise onto this path.
        assert_eq!(
            w210_for(
                "proc f {} { upvar 1 caller_v local; puts $local }",
                "'local'"
            ),
            0
        );
        assert_eq!(
            w210_for(
                "proc f {} { ::upvar 1 caller_v local; puts $local }",
                "'local'"
            ),
            0
        );
    }

    #[test]
    fn w210_upvar_aliased_silences_the_name_it_links() {
        // An aliased `upvar` (`interp alias {} link {} upvar` then
        // `link 1 caller_v local`) reaches `upvar` through another binding,
        // a registry command whose traits say it raises a barrier, so the
        // flow graph lowers no frame effect for it and marks the call as one
        // to code the module cannot see. Such a callee may create the caller's
        // names it is handed, and `local` is one: reading it draws no W210.
        // tclsh 8.4 to 9.1 print `5` for the procedure called after
        // `set caller_v 5`.
        assert_eq!(
            w210_for(
                "interp alias {} link {} upvar\nproc f {} { link 1 caller_v local; puts $local }",
                "'local'"
            ),
            0
        );
    }

    #[test]
    fn w210_global_decl_silences_bare_qualified_aliased() {
        // `global g` recognises g as a global alias → no W210 on g.
        for src in [
            "set g 0\nproc f {} { global g; set g 1 }",
            "set g 0\nproc f {} { ::global g; set g 1 }",
            "set g 0\ninterp alias {} mkglobal {} global\nproc f {} { mkglobal g; set g 1 }",
        ] {
            assert_eq!(w210_for(src, "'g'"), 0, "unexpected W210 'g' for {src:?}");
        }
    }

    // NOTE — IRULE4005 / W120 canonicalisation: these poke iRules-flow /
    // global-write internals. The IRULE4005 case asserts a *negative*
    // (bare/qualified/aliased `unset` does NOT fire IRULE4005); the W120 case
    // asserts the global-alias suppression already covered by
    // `w210_global_decl_silences_*` above. The IRULE4005 negative is covered
    // here for the bare spelling under the iRules dialect.

    #[test]
    fn irule4005_not_fired_by_bare_unset_under_irules() {
        // A bare `unset static::z` is not a "real write" → no IRULE4005.
        assert!(!fires(
            "when CLIENT_ACCEPTED { unset static::z }",
            "f5-irules",
            "IRULE4005"
        ));
    }
}

// report::defstyle scoped command environment.
//
// The style script exposes the report configuration methods (`top`, `data`,
// `columns`, …) as commands available only inside the body.  The registry-
// driven scoped environment resolves them there (no W123 / arity false
// positives) while still catching genuine typos and misuse (TP), and keeps
// them unknown outside the body (correct scoping).  Organised as a
// TP / FP / TN / FN matrix.
mod report_scoped_commands {
    use super::*;

    fn codes_of(src: &str) -> Vec<String> {
        codes(src, D)
    }
    fn w123(src: &str) -> Vec<String> {
        analyser_diags(src, D)
            .into_iter()
            .filter(|(c, _, _)| c == "W123")
            .map(|(_, m, _)| m)
            .collect()
    }

    // TN: valid scoped usage draws no unknown-command / arity error.

    #[test]
    fn tn_valid_body_no_w123() {
        // A representative shape: line codes + operations.
        let src = "::report::defstyle simpletable {} {\n\
                   \x20 top set [split \"x\"]\n\
                   \x20 data set [split \"y\"]\n\
                   \x20 bottom enable\n\
                   \x20 topdatasep enable\n\
                   \x20 columns\n\
                   }\n";
        assert!(
            w123(src).is_empty(),
            "no W123 inside a valid style body: {:?}",
            w123(src)
        );
        assert!(!fires(src, D, "E001"));
        assert!(!fires(src, D, "E002"));
        assert!(!fires(src, D, "E003"));
        assert!(!fires(src, D, "W001"));
    }

    #[test]
    fn tn_nested_substitution_scoped_command_resolves() {
        // `[columns]` nested inside a `set` value is still a scoped command.
        let src = "::report::defstyle st {} {\n\
                   \x20 top set [string repeat \"= \" [columns]]\n\
                   }\n";
        assert!(
            w123(src).is_empty(),
            "columns in a substitution resolves: {:?}",
            w123(src)
        );
    }

    #[test]
    fn tn_sibling_style_resolves() {
        // A later style body may invoke a previously-defined style by name.
        let src = "::report::defstyle simpletable {} {\n\
                   \x20 top enable\n\
                   }\n\
                   ::report::defstyle captionedtable {n} {\n\
                   \x20 simpletable\n\
                   \x20 tcaption $n\n\
                   }\n";
        assert!(
            w123(src).is_empty(),
            "sibling style resolves: {:?}",
            w123(src)
        );
    }

    #[test]
    fn tn_config_methods_valid_arity() {
        let src = "::report::defstyle st {} {\n\
                   \x20 size 0 10\n\
                   \x20 size 1 dyn\n\
                   \x20 pad 0 both { }\n\
                   \x20 justify 0 center\n\
                   \x20 tcaption 1\n\
                   \x20 top get\n\
                   }\n";
        for code in ["W123", "E001", "E002", "E003", "W001"] {
            assert!(
                !fires(src, D, code),
                "{code} should not fire: {:?}",
                codes_of(src)
            );
        }
    }

    // TP: genuine errors inside the body are still reported.

    #[test]
    fn tp_typo_command_flagged() {
        // `toop` / `dataa` are not scoped commands → still W123.
        let src = "::report::defstyle st {} {\n  toop set x\n  dataa set y\n}\n";
        let w = w123(src);
        assert!(
            w.iter().any(|m| m.contains("toop")),
            "typo `toop` flagged: {w:?}"
        );
        assert!(
            w.iter().any(|m| m.contains("dataa")),
            "typo `dataa` flagged: {w:?}"
        );
    }

    #[test]
    fn tp_unknown_operation_flagged_w001() {
        let src = "::report::defstyle st {} {\n  top bogus\n}\n";
        assert!(
            fires(src, D, "W001"),
            "unknown op `top bogus` → W001: {:?}",
            codes_of(src)
        );
    }

    #[test]
    fn tp_bare_ensemble_requires_operation_e001() {
        let src = "::report::defstyle st {} {\n  top\n}\n";
        assert!(
            fires(src, D, "E001"),
            "bare `top` → E001: {:?}",
            codes_of(src)
        );
    }

    #[test]
    fn tp_operation_too_few_args_e002() {
        // `top set` needs the template value.
        let src = "::report::defstyle st {} {\n  top set\n}\n";
        assert!(
            fires(src, D, "E002"),
            "`top set` (no value) → E002: {:?}",
            codes_of(src)
        );
    }

    #[test]
    fn tp_plain_command_too_many_args_e003() {
        // `columns` takes no arguments.
        let src = "::report::defstyle st {} {\n  columns extra\n}\n";
        assert!(
            fires(src, D, "E003"),
            "`columns extra` → E003: {:?}",
            codes_of(src)
        );
    }

    // FP guard: the scoped env must not wrongly suppress real code.

    #[test]
    fn fp_core_commands_still_checked_in_body() {
        // Core commands inside the body keep their normal arity checks — a
        // scoped env must not swallow them.  `set` with one arg is fine; a
        // genuinely unknown core-looking head is still W123.
        let src = "::report::defstyle st {} {\n  set x 1\n  frobnicate a b\n}\n";
        assert!(
            w123(src).iter().any(|m| m.contains("frobnicate")),
            "unknown non-scoped head still W123: {:?}",
            w123(src)
        );
    }

    // FN guard / scoping: scoped commands are unknown OUTSIDE the body.

    #[test]
    fn fn_scoped_command_unknown_outside_body() {
        // `top` / `columns` at top level are not real commands.
        let src = "top set x\ncolumns\n";
        let w = w123(src);
        assert!(
            w.iter().any(|m| m.contains("top")),
            "`top` unknown outside body: {w:?}"
        );
        assert!(
            w.iter().any(|m| m.contains("columns")),
            "`columns` unknown outside body: {w:?}"
        );
    }

    // Report namespace + object commands.

    #[test]
    fn report_namespace_commands_known() {
        // The dedicated specs make the introspection commands resolvable
        // (only W120 missing-require remains, which is correct).
        let src = "::report::styles\n::report::rmstyle foo\n::report::stylebody foo\n\
                   ::report::stylearguments foo\n";
        assert!(
            w123(src).is_empty(),
            "report namespace commands known: {:?}",
            w123(src)
        );
    }

    #[test]
    fn report_object_methods_resolve() {
        // `report::report` binds `r` as an object command; `r <method>` resolves
        // through the registry object class — no W123 on `r`.
        let src = "package require report\n::report::report r 3\nr data set x\nr printmatrix m\n";
        assert!(
            w123(src).is_empty(),
            "report object methods resolve: {:?}",
            w123(src)
        );
    }
}

// Class factories and dynamically-installed members.
//
// C-Tcl ground truth for every case below comes from tclsh 9.0.4 and
// tclsh 8.6.16, which agree on all of them:
//
// * `oo::class create Megawidget { superclass oo::class; self method create
//   {name superclasses body} { next $name [list superclass MegawidgetClass
//   {*}$superclasses]\;$body } }` then `Megawidget create SimpleWidget {}
//   {…}` / `Megawidget create FocusableWidget SimpleWidget {…}` /
//   `Megawidget create IconList FocusableWidget {…}` report
//   `info class superclasses` = `::MegawidgetClass`,
//   `::MegawidgetClass ::SimpleWidget`, and
//   `::MegawidgetClass ::FocusableWidget` respectively, and `my CreateHull`
//   from an `IconList` instance really runs `FocusableWidget`'s override.
// * `oo::define S { method {*}{foo {} {return foo-ran}} }` defines a real,
//   callable `foo`; so does the same `{*}` form inside an `oo::class create`
//   body.  `constructor {*}[info class constructor ::Base]` /
//   `method $m {*}[info class definition ::Base $m]` are equally real but
//   carry no statically-knowable element list.
// * `set ns tc; ${ns}::setdef …` dispatches to `::tc::setdef`.
mod class_factories {
    use super::*;
    use tcl_compiler::analyser::{AnalysisResult, ClassDef, MetaclassProvenance};

    fn analysis(src: &str, dialect: &str) -> AnalysisResult {
        Analyser::new().analyse(src, dialect)
    }

    fn class(src: &str, qn: &str) -> ClassDef {
        analysis(src, "tcl9.0")
            .all_classes
            .get(qn)
            .cloned()
            .unwrap_or_else(|| panic!("class {qn} recorded"))
    }

    /// The Tk `library/megawidget.tcl` factory, reduced to its mechanism.
    const MEGAWIDGET: &str = concat!(
        "oo::class create Megawidget {\n",
        "    superclass oo::class\n",
        "    self method create {name superclasses body} {\n",
        "        next $name [list superclass MegawidgetClass {*}$superclasses]\\;$body\n",
        "    }\n",
        "}\n",
        "oo::class create MegawidgetClass {\n",
        "    method TraceOption {a b} { return traced }\n",
        "}\n",
        "Megawidget create SimpleWidget {} {\n",
        "    method CreateHull {} { my TraceOption a b }\n",
        "}\n",
        "Megawidget create FocusableWidget SimpleWidget {\n",
        "    method CreateHull {} { my TraceOption c d }\n",
        "}\n",
        "Megawidget create IconList FocusableWidget {\n",
        "    method GetSpecs {} { return iconlist }\n",
        "}\n",
    );

    #[test]
    fn user_metaclass_creates_real_classes() {
        // TP: a class whose own superclass chain reaches `oo::class` is a
        // class factory, so its `create` calls must introduce real
        // classes — entering `all_classes` with an outline entry,
        // references, and `next` resolution.
        let r = analysis(MEGAWIDGET, "tcl9.0");
        for name in ["::SimpleWidget", "::FocusableWidget", "::IconList"] {
            assert!(
                r.all_classes.contains_key(name),
                "{name} recorded: {:?}",
                r.all_classes.keys().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn user_metaclass_body_argument_is_read_from_the_create_override() {
        // TP — the override's signature is `{name superclasses body}`, so
        // the body is argument 3, not the builtin `create Name Body`
        // argument 2.  Reading the builtin position would walk the
        // superclass word as a script and lose every member.
        assert!(
            class(MEGAWIDGET, "::SimpleWidget")
                .methods
                .contains_key("CreateHull")
        );
        assert!(
            class(MEGAWIDGET, "::IconList")
                .methods
                .contains_key("GetSpecs")
        );
    }

    #[test]
    fn user_metaclass_splices_its_own_and_the_callers_superclasses() {
        // TP — matches `info class superclasses` on tclsh 9.0.4 / 8.6.16
        // exactly, including the implicit `MegawidgetClass` the factory
        // injects and the caller-supplied list spliced by `{*}$superclasses`.
        assert_eq!(
            class(MEGAWIDGET, "::SimpleWidget").superclasses,
            ["MegawidgetClass"]
        );
        assert_eq!(
            class(MEGAWIDGET, "::FocusableWidget").superclasses,
            ["MegawidgetClass", "SimpleWidget"]
        );
        assert_eq!(
            class(MEGAWIDGET, "::IconList").superclasses,
            ["MegawidgetClass", "FocusableWidget"]
        );
    }

    #[test]
    fn a_factory_made_class_with_a_readable_override_is_not_opaque() {
        // TN — inheritance is fully known here, so method checks stay live
        // rather than being blanket-suppressed.
        assert!(!class(MEGAWIDGET, "::FocusableWidget").inheritance_unknown);
    }

    #[test]
    fn an_unreadable_manufacturer_override_marks_inheritance_unknown() {
        // Abstention — the override builds its prologue from a runtime
        // value, so the superclass list cannot be known.  The class is
        // still recorded (it exists), but its inheritance is flagged
        // opaque so no method-existence check fires against a guess.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    self method create {name extra body} {\n",
            "        next $name [list superclass [pickBase $extra]]\\;$body\n",
            "    }\n",
            "}\n",
            "Meta create Widget somewhere {\n",
            "    method m {} { return 1 }\n",
            "}\n",
        );
        let cd = class(src, "::Widget");
        assert!(cd.inheritance_unknown, "{cd:?}");
        assert!(cd.superclasses.is_empty(), "{cd:?}");
        assert!(cd.methods.contains_key("m"), "{cd:?}");
    }

    /// A factory whose `create` override composes the definition body as a
    /// **string** — no nested command anywhere — yet really does inject a
    /// superclass.  tclsh 9.0.4 and 8.6.16 both report `StrWidget supers:
    /// ::StrBase` for this and run `[[StrWidget new] inherited]`.
    const STRING_PROLOGUE_META: &str = concat!(
        "oo::class create StrBase {\n",
        "    method inherited {} { return inherited-ran }\n",
        "}\n",
        "oo::class create StrMeta {\n",
        "    superclass oo::class\n",
        "    self method create {name body} {\n",
        "        next $name \"superclass StrBase\\n$body\"\n",
        "    }\n",
        "}\n",
        "StrMeta create StrWidget {\n",
        "    method own {} { return own-ran }\n",
        "}\n",
    );

    /// The same shape with the override passing `$body` straight through —
    /// nothing composed, nothing injected.  tclsh 9.0.4 / 8.6.16 report
    /// only the implicit `::oo::object` for it, i.e. a genuinely empty
    /// injection.
    const DIRECT_BODY_META: &str = concat!(
        "oo::class create PlainMeta {\n",
        "    superclass oo::class\n",
        "    self method create {name body} {\n",
        "        next $name $body\n",
        "    }\n",
        "}\n",
        "PlainMeta create PlainWidget {\n",
        "    method own {} { return plain-own }\n",
        "}\n",
    );

    #[test]
    fn a_string_built_prologue_is_opaque_not_empty() {
        // TP — the prologue injects `superclass StrBase` with no command
        // substitution at all, so the scan finds nothing to read.  Claiming
        // a *known-empty* injection would assert the class has no
        // superclass and let W308 fire on every inherited method; the only
        // sound answer is opaque.
        let cd = class(STRING_PROLOGUE_META, "::StrWidget");
        assert!(cd.inheritance_unknown, "{cd:?}");
        assert!(
            cd.methods.contains_key("own"),
            "the class is still real: {cd:?}"
        );
    }

    #[test]
    fn an_opaque_prologue_suppresses_w308_on_inherited_methods() {
        // TP (consumer) — `inherited` really runs on both interpreters, so
        // no unknown-method warning may fire for it.
        let src = concat!(
            "oo::class create StrBase {\n",
            "    method inherited {} { return inherited-ran }\n",
            "}\n",
            "oo::class create StrMeta {\n",
            "    superclass oo::class\n",
            "    self method create {name body} {\n",
            "        next $name \"superclass StrBase\\n$body\"\n",
            "    }\n",
            "}\n",
            "StrMeta create StrWidget {\n",
            "    method own {} { return own-ran }\n",
            "}\n",
            "set w [StrWidget new]\n",
            "$w inherited\n",
        );
        assert!(
            !fires(src, "tcl9.0", "W308"),
            "an unreadable prologue must abstain: {:?}",
            codes(src, "tcl9.0")
        );
    }

    #[test]
    fn a_provably_direct_body_still_yields_a_known_empty_injection() {
        // TN — `next $name $body` composes nothing, so the injection is
        // known-empty and the class's inheritance is fully known.  This is
        // the half that must *not* become opaque, or the abstention above
        // would cost every precise diagnostic on a factory-made class.
        let cd = class(DIRECT_BODY_META, "::PlainWidget");
        assert!(!cd.inheritance_unknown, "{cd:?}");
        assert!(cd.superclasses.is_empty(), "{cd:?}");
        assert!(cd.methods.contains_key("own"), "{cd:?}");
    }

    #[test]
    fn a_provably_direct_body_keeps_method_checks_live() {
        // FN guard — the known-empty case must stay precise: a method that
        // exists nowhere on the class still warns.
        let src = concat!(
            "oo::class create PlainMeta {\n",
            "    superclass oo::class\n",
            "    self method create {name body} {\n",
            "        next $name $body\n",
            "    }\n",
            "}\n",
            "PlainMeta create PlainWidget {\n",
            "    method own {} { return plain-own }\n",
            "}\n",
            "set w [PlainWidget new]\n",
            "$w nosuchmethod\n",
        );
        assert!(
            fires(src, "tcl9.0", "W308"),
            "a known-empty injection keeps method checks live: {:?}",
            codes(src, "tcl9.0")
        );
    }

    #[test]
    fn a_relative_superclass_reaches_the_metaclass_in_its_own_namespace() {
        // TP — `::n::DerivedMeta` declares `superclass Meta`, which Tcl
        // resolves in the declaring class's own namespace: tclsh 9.0.4 /
        // 8.6.16 both report `info class superclasses ::n::DerivedMeta` =
        // `::n::Meta`, and `::n::DerivedMeta create ::NsWidget {…}` really
        // makes a class.  Looking only at `Meta` / `::Meta` missed it.
        let src = concat!(
            "namespace eval ::n {\n",
            "    oo::class create Meta {\n",
            "        superclass oo::class\n",
            "        self method create {name body} { next $name $body }\n",
            "    }\n",
            "    oo::class create DerivedMeta {\n",
            "        superclass Meta\n",
            "    }\n",
            "}\n",
            "::n::DerivedMeta create ::NsWidget {\n",
            "    method nsown {} { return ns-own }\n",
            "}\n",
        );
        let cd = class(src, "::NsWidget");
        assert!(cd.methods.contains_key("nsown"), "{cd:?}");
    }

    #[test]
    fn a_relative_superclass_prefers_its_own_namespace_over_a_decoy() {
        // TN (cross-link guard) — a same-tailed class
        // in an unrelated namespace must not be picked when the declaring
        // namespace has its own.  Here `::other::Meta` is a plain class and
        // `::n::Meta` is the real metaclass; picking the decoy would leave
        // `::NsWidget` unrecorded.
        let src = concat!(
            "namespace eval ::other {\n",
            "    oo::class create Meta {\n",
            "        method notafactory {} { return 1 }\n",
            "    }\n",
            "}\n",
            "namespace eval ::n {\n",
            "    oo::class create Meta {\n",
            "        superclass oo::class\n",
            "        self method create {name body} { next $name $body }\n",
            "    }\n",
            "    oo::class create DerivedMeta {\n",
            "        superclass Meta\n",
            "    }\n",
            "}\n",
            "::n::DerivedMeta create ::NsWidget {\n",
            "    method nsown {} { return ns-own }\n",
            "}\n",
        );
        assert!(class(src, "::NsWidget").methods.contains_key("nsown"));
    }

    #[test]
    fn a_relative_superclass_does_not_cross_link_to_another_namespace() {
        // TN — the declaring namespace's own `Meta` is an ordinary class,
        // so the chain ends there.  Reaching sideways into `::other::Meta`
        // (which *is* a metaclass) would manufacture a class creation real
        // Tcl never performs — `::n::Meta` shadows it from `::n`.
        let src = concat!(
            "namespace eval ::other {\n",
            "    oo::class create Meta {\n",
            "        superclass oo::class\n",
            "        self method create {name body} { next $name $body }\n",
            "    }\n",
            "}\n",
            "namespace eval ::n {\n",
            "    oo::class create Meta {\n",
            "        method notafactory {} { return 1 }\n",
            "    }\n",
            "    oo::class create DerivedMeta {\n",
            "        superclass Meta\n",
            "    }\n",
            "}\n",
            "::n::DerivedMeta create ::NsWidget {\n",
            "    method nsown {} { return ns-own }\n",
            "}\n",
        );
        assert!(
            !analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::NsWidget"),
            "a non-factory chain must not manufacture a class: {:?}",
            analysis(src, "tcl9.0")
                .all_classes
                .keys()
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn an_ordinary_class_is_not_treated_as_a_factory() {
        // TN — `Dog` is a plain class, so `Dog create rex` makes an
        // *instance*, never a class.  Only a chain that reaches
        // `oo::class` manufactures classes.
        let src = concat!(
            "oo::class create Dog {\n",
            "    method bark {} { return woof }\n",
            "}\n",
            "Dog create rex\n",
        );
        assert!(
            !analysis(src, "tcl9.0").all_classes.contains_key("::rex"),
            "an instance is not a class"
        );
    }

    #[test]
    fn a_factory_without_a_create_override_keeps_the_builtin_layout() {
        // TP — no override means the inherited `oo::class` manufacturer
        // runs, so `Meta create Name Body` has its body at argument 2 and
        // splices no extra superclass.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "}\n",
            "Meta create Plain {\n",
            "    method m {} { return 1 }\n",
            "}\n",
        );
        let cd = class(src, "::Plain");
        assert!(cd.methods.contains_key("m"), "{cd:?}");
        assert!(cd.superclasses.is_empty(), "{cd:?}");
        assert!(!cd.inheritance_unknown, "{cd:?}");
    }

    #[test]
    fn anonymous_derived_metaclass_new_does_not_invent_a_class_name_from_its_body() {
        // FP guard: `new` on Tcl 9's derived metaclasses generates the class
        // command name. Its first word is the definition body, not a name, so
        // the static class index must not create a nonsense source key.
        let result = analysis(
            "set cls [oo::abstract new { method probe {} { return ok } }]\n",
            "tcl9.0",
        );
        assert!(
            result.all_classes.is_empty(),
            "an anonymous class has no statically nameable index key: {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn unexported_create_with_namespace_does_not_manufacture_a_class() {
        // TN pinned against C Tcl 9.0.4 and 8.6: the structural method exists
        // but is unexported, so ordinary command dispatch on oo::class fails.
        // The analyser must not index a class that the interpreter never made.
        let result = analysis(
            "oo::class createWithNamespace ::WithNs ::objns { method probe {} {} }\n",
            "tcl9.0",
        );
        assert!(!result.all_classes.contains_key("::WithNs"));
    }

    /// The Tk `library/megawidget.tcl` unknown-dispatch constructor, reduced
    /// to its mechanism: an unrecognised first word is a widget path, so the
    /// metaclass constructs the object and hands the path straight back.
    ///
    /// tclsh 9.0.4 confirms the return value really is the word — with the
    /// construction made globally (`[self] create ::$w`, which is what makes
    /// the created command reachable from the caller's namespace rather than
    /// the method's own), `set w [::D::Widget .w]; $w go` answers `went`.
    const UNKNOWN_CTOR: &str = concat!(
        "oo::class create Meta {\n",
        "    superclass oo::class\n",
        "    method unknown {w args} {\n",
        "        if {[string match .* $w]} {\n",
        "            [self] create ::$w {*}$args\n",
        "            return $w\n",
        "        }\n",
        "        next $w {*}$args\n",
        "    }\n",
        "    unexport new unknown\n",
        "}\n",
    );

    fn factory_of(src: &str, qn: &str) -> tcl_compiler::analyser::ClassFactory {
        class(src, qn)
            .factory
            .unwrap_or_else(|| panic!("{qn} is a class factory"))
    }

    #[test]
    fn unknown_dispatch_that_constructs_and_returns_the_word_is_proved() {
        // TP — the Tk idiom. The metaclass declares `unknown`, that
        // body constructs an object named from its first parameter, and it
        // returns exactly that parameter, so a bare `Widget .w` call binds an
        // instance.
        assert!(
            factory_of(UNKNOWN_CTOR, "::Meta").unknown_binds_instance,
            "the Tk megawidget unknown-dispatch constructor must be proved"
        );
    }

    #[test]
    fn unknown_dispatch_cannot_construct_after_return_completion() {
        // FP guard: Tcl stops the path at `return`; a later construction is
        // unreachable and cannot prove that the returned word names an
        // object.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        return $w\n",
            "        [self] create ::$w {*}$args\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_ignores_an_unselected_construction_arm() {
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        if {0} { [self] create ::$w; return $w }\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_requires_construction_on_every_dynamic_return_path() {
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        if {$runtime} { [self] create ::$w }\n",
            "        return $w\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_dynamic_arm_cannot_leave_a_normal_fallthrough_path() {
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        if {$runtime} { [self] create ::$w; return $w }\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_next_to_a_normally_returning_provider_abstains() {
        let src = concat!(
            "oo::class create ParentMeta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} { return inherited }\n",
            "}\n",
            "oo::class create Meta {\n",
            "    superclass ParentMeta\n",
            "    method unknown {w args} {\n",
            "        if {[string match .* $w]} {\n",
            "            [self] create ::$w {*}$args\n",
            "            return $w\n",
            "        }\n",
            "        next $w {*}$args\n",
            "    }\n",
            "}\n",
        );
        assert!(
            !factory_of(src, "::Meta").unknown_binds_instance,
            "a normal inherited fallback result prevents a handle proof"
        );
    }

    #[test]
    fn unknown_dispatch_nextto_uses_its_registry_declared_anchor() {
        let src = concat!(
            "oo::class create ParentMeta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} { return inherited }\n",
            "}\n",
            "oo::class create Meta {\n",
            "    superclass ParentMeta\n",
            "    method unknown {w args} {\n",
            "        if {[string match .* $w]} {\n",
            "            [self] create ::$w {*}$args\n",
            "            return $w\n",
            "        }\n",
            "        nextto ParentMeta $w {*}$args\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_next_abstains_on_a_cyclic_hierarchy() {
        // Malformed-input conservatism: C Tcl 9.0.4 rejects the forward
        // mixin names below, and also rejects an equivalent post-definition
        // CycleA <-> CycleB update with "may not mix a class into itself".
        // The analyser still records enough partial structure to encounter
        // the relation cycle, but must never treat its truncated MRO as a
        // proved route to the terminal builtin fallback.
        let src = concat!(
            "oo::class create CycleA { mixin CycleB }\n",
            "oo::class create CycleB { mixin CycleA }\n",
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    mixin CycleA\n",
            "    method unknown {w args} {\n",
            "        if {[string match .* $w]} {\n",
            "            [self] create ::$w {*}$args\n",
            "            return $w\n",
            "        }\n",
            "        next $w {*}$args\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_next_abstains_on_an_incomplete_hierarchy() {
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class ::External\n",
            "    method unknown {w args} {\n",
            "        if {[string match .* $w]} {\n",
            "            [self] create ::$w {*}$args\n",
            "            return $w\n",
            "        }\n",
            "        next $w {*}$args\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_rejects_a_malformed_if_path() {
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        if {1}\n",
            "        [self] create ::$w\n",
            "        return $w\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_non_normal_return_does_not_prove_a_handle() {
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        [self] create ::$w\n",
            "        return -code error $w\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_stops_at_an_earlier_terminating_command() {
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        error stopped\n",
            "        [self] create ::$w\n",
            "        return $w\n",
            "    }\n",
            "}\n",
        );
        assert!(!factory_of(src, "::Meta").unknown_binds_instance);
    }

    #[test]
    fn unknown_dispatch_returning_something_else_abstains() {
        // TN — it constructs, but hands back the *class*, so the
        // caller's variable is not the new object's name. Guessing here would
        // type a handle that does not exist.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        [self] create ::$w {*}$args\n",
            "        return [self]\n",
            "    }\n",
            "}\n",
        );
        assert!(
            !factory_of(src, "::Meta").unknown_binds_instance,
            "an unknown that returns the class must not be read as returning the object"
        );
    }

    #[test]
    fn unknown_dispatch_that_does_not_construct_abstains() {
        // TN — an `unknown` that merely echoes its argument creates
        // no object at all, so binding a handle to it would be a fabrication.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} { return $w }\n",
            "}\n",
        );
        assert!(
            !factory_of(src, "::Meta").unknown_binds_instance,
            "an unknown that constructs nothing must abstain"
        );
    }

    #[test]
    fn unknown_dispatch_with_no_return_abstains() {
        // TN — a pure delegation to `next` proves nothing about the
        // value the call yields.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} { next $w {*}$args }\n",
            "}\n",
        );
        assert!(
            !factory_of(src, "::Meta").unknown_binds_instance,
            "an unknown with no proved result must abstain"
        );
    }

    #[test]
    fn unknown_dispatch_returning_a_derived_word_abstains() {
        // TN — `return $w.hull` is not the caller's word, and a
        // consumer binding the caller's variable to the class would be wrong.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        [self] create ::$w {*}$args\n",
            "        return $w.hull\n",
            "    }\n",
            "}\n",
        );
        assert!(
            !factory_of(src, "::Meta").unknown_binds_instance,
            "a derived return word must abstain"
        );
    }

    #[test]
    fn unknown_dispatch_constructing_a_derived_word_abstains() {
        // FP guard — the returned value is exactly the caller's word,
        // but the constructed command has a suffix. Seeing the parameter
        // somewhere in the name word is not proof that the returned handle
        // names that object.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        [self] create $w.hull {*}$args\n",
            "        return $w\n",
            "    }\n",
            "}\n",
        );
        assert!(
            !factory_of(src, "::Meta").unknown_binds_instance,
            "constructing a derived name must not type the returned word"
        );
    }

    #[test]
    fn unknown_dispatch_cannot_combine_evidence_from_different_branches() {
        // FP guard: One branch constructs but does not return the
        // handle; the other returns the requested word without constructing
        // it. No successful path proves both facts, so flattening nested
        // scripts and combining their evidence would invent an object type.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "    method unknown {w args} {\n",
            "        if {$w eq .construct} { [self] create ::$w }\n",
            "        if {$w eq .echo} { return $w }\n",
            "        next $w {*}$args\n",
            "    }\n",
            "}\n",
        );
        assert!(
            !factory_of(src, "::Meta").unknown_binds_instance,
            "construction and return evidence from disjoint branches must not be joined"
        );
    }

    #[test]
    fn a_metaclass_without_unknown_dispatch_abstains() {
        // TN: the ordinary metaclass shape must keep answering `false` —
        // without the constructor idiom, a bare word must not silently
        // bind to an instance.
        let src = concat!(
            "oo::class create Meta {\n",
            "    superclass oo::class\n",
            "}\n",
        );
        assert!(
            !factory_of(src, "::Meta").unknown_binds_instance,
            "a metaclass with no unknown member must abstain"
        );
    }

    #[test]
    fn unknown_dispatch_proof_survives_the_cross_document_rehome() {
        // The fact is a property of the metaclass's body and carries no
        // token, so it must cross a document boundary unchanged — otherwise
        // the Tk shape would resolve only in the file that declares the
        // metaclass.
        let elsewhere =
            tcl_lexer::Token::new(tcl_lexer::TokenType::Esc, tcl_lexer::Span::new(0, 1));
        assert!(
            factory_of(UNKNOWN_CTOR, "::Meta")
                .resolve_in_other_document(elsewhere, &|_| false)
                .unknown_binds_instance,
            "the proof must survive `resolve_in_other_document`"
        );
    }

    #[test]
    fn oo_define_over_a_literal_foreach_list_extends_every_named_class() {
        // TP: the ticklecharts `etsb.tcl` monkey-patch.  Each
        // literal element names a real class, so each gets the injected
        // method; nothing lands under a synthetic `@dynclass@` key.
        let src = concat!(
            "oo::class create chart { method Render {} { return 1 } }\n",
            "oo::class create timeline { method Render {} { return 1 } }\n",
            "foreach cls {chart timeline} {\n",
            "    oo::define $cls {\n",
            "        method RenderTsb {} { return tsb }\n",
            "    }\n",
            "}\n",
        );
        let r = analysis(src, "tcl9.0");
        for name in ["::chart", "::timeline"] {
            assert!(
                r.all_classes[name].methods.contains_key("RenderTsb"),
                "{name} gained RenderTsb: {:?}",
                r.all_classes[name].methods.keys().collect::<Vec<_>>()
            );
        }
        assert!(
            !r.all_classes.keys().any(|k| k.contains("@dynclass@")),
            "no synthetic class survives: {:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_foreach_simulation_does_not_duplicate_body_diagnostics() {
        // FP guard — the simulation re-dispatches only the named-definition
        // installer, once per element.  A diagnostic raised inside the
        // injected member's own body must still be reported exactly once
        // per class it lands on, never once per (class × iteration).
        let src = concat!(
            "oo::class create chart { method Render {} { return 1 } }\n",
            "oo::class create timeline { method Render {} { return 1 } }\n",
            "foreach cls {chart timeline} {\n",
            "    oo::define $cls {\n",
            "        method RenderTsb {} { return $undefinedVar }\n",
            "    }\n",
            "}\n",
        );
        let spans: Vec<_> = analysis(src, "tcl9.0")
            .diagnostics
            .iter()
            .map(|d| (d.code.to_string(), d.span))
            .collect();
        let mut seen = std::collections::HashSet::new();
        for entry in &spans {
            assert!(
                seen.insert(entry.clone()),
                "duplicate diagnostic {entry:?} in {spans:?}",
            );
        }
    }

    /// tcllib 2.0's `oo::dialect` shape, retaining its namespace-normalising
    /// helper and intermediate `NSPACE` assignment: the metaclass is created
    /// under a name computed from that local, and the one call site passes a
    /// literal.
    ///
    /// tclsh 9.0.4: the whole three-file chain really runs — `::T::mkdialect
    /// ::T::D` then `::T::D::class create ::T::W {method go {} {return went}}`
    /// then `[[::T::W new] go]` answers `went`.
    const COMPUTED_METACLASS: &str = concat!(
        "namespace eval ::T {}\n",
        "oo::class create ::T::Mother { superclass oo::class }\n",
        "proc ::T::NSNormalize {namespace qualname} {\n",
        "    if {![string match ::* $qualname]} {\n",
        "        set qualname ${namespace}::$qualname\n",
        "    }\n",
        "    regsub -all {::+} $qualname \"::\"\n",
        "}\n",
        "proc ::T::mkdialect {name} {\n",
        "    set NSPACE [NSNormalize [uplevel 1 {namespace current}] $name]\n",
        "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
        "}\n",
        "::T::mkdialect ::T::D\n",
    );

    #[test]
    fn a_computed_metaclass_name_resolves_through_a_literal_call_site() {
        // TP — the literal argument proves `${ns}::class` is
        // `::T::D::class`, so the metaclass enters the factory index and
        // everything it later manufactures becomes visible.
        let result = analysis(COMPUTED_METACLASS, "tcl9.0");
        assert!(
            result.all_classes.contains_key("::T::D::class"),
            "expected ::T::D::class; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
        assert!(
            result.class_factories().contains_key("::T::D::class"),
            "the resolved metaclass must publish a factory"
        );
    }

    #[test]
    fn disjoint_dynamic_command_table_names_preserve_provenance() {
        // TP/FP control: the alias target words retain the fixed
        // `::define::` fragment, so neither the earlier nor later mutation
        // can denote NSNormalize, string, or regsub. This is the command-table
        // shape used by tcllib's dialect factory.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    set method current_class\n",
                "    interp alias {} ${NSPACE}::define::$method {} puts\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                "    interp alias {} ${NSPACE}::define::later {} puts\n",
            ),
        );
        assert!(
            analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "disjoint dynamic command names must not poison every identity"
        );
    }

    #[test]
    fn dormant_dynamic_command_table_words_do_not_mutate_load_time_identity() {
        // TN control: declaring a proc does not execute its body. A broad
        // dynamic command-table target in that dormant body can therefore
        // coexist with the proved helper identity; the exact tcllib corpus
        // contains this shape in unrelated factory bodies.
        let src = COMPUTED_METACLASS.replace(
            "::T::mkdialect ::T::D\n",
            concat!(
                "proc ::T::dormant {name} { proc ${name} {} {} }\n",
                "::T::mkdialect ::T::D\n",
            ),
        );
        assert!(
            analysis(&src, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "a dormant body must not mutate the load-time command table"
        );
    }

    #[test]
    fn unrelated_multi_arm_writes_preserve_provenance() {
        // TN control: branch selection is unknown, but every arm writes only
        // `other`. The dominating NSPACE fact remains valid.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    if {$runtime} {set other a} else {set other b}\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        assert!(
            analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a branch writing an unrelated local must preserve NSPACE"
        );
    }

    #[test]
    fn a_multi_arm_write_to_the_provenance_variable_abstains() {
        // FP guard: either arm may replace the computed name.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    if {$runtime} {set NSPACE ::Bad} else {set other b}\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a branch write to NSPACE must invalidate its provenance"
        );
    }

    #[test]
    fn an_unknown_same_frame_branch_write_abstains() {
        // FP guard: eval's registry-declared same-frame body may write any
        // local, so a dynamic script invalidates NSPACE.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    if {$runtime} {eval $script}\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "an unknown same-frame write must invalidate provenance"
        );
    }

    #[test]
    fn a_collection_loop_in_the_dominating_prefix_preserves_provenance() {
        // TP — `foreach` iterates a value the invocation itself
        // supplies, so it runs a bounded number of times and control reaches
        // the creation below it exactly when the loop body falls through.
        // Nothing is read *out* of the loop: the body writes only its own
        // iteration variable and an unrelated local, so NSPACE's provenance
        // survives. This is tcllib clay's `foreach command [info commands
        // ::oo::define::*] {…}`, which must not abstain the whole walk
        // merely by standing between `set NSPACE …` and the creation.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    foreach command [info commands ::oo::define::*] {\n",
                "        set procname [namespace tail $command]\n",
                "    }\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        let result = analysis(&src, "tcl9.0");
        assert!(
            result.all_classes.contains_key("::T::D::class"),
            "a bounded collection loop must not abstain the walk; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
        assert!(
            result.class_factories().contains_key("::T::D::class"),
            "the resolved metaclass must still publish a factory"
        );
    }

    #[test]
    fn a_collection_loop_writing_the_provenance_variable_abstains() {
        // FP guard for the above — the relaxation covers *reachability*
        // only. Which iteration ran, or whether any did, stays undecidable,
        // so a loop body that writes NSPACE destroys the fact exactly as an
        // unknown-selection `if` arm does.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    foreach command {a b} {\n",
                "        set NSPACE $command\n",
                "    }\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a loop write to NSPACE must invalidate its provenance"
        );
    }

    #[test]
    fn a_collection_loop_whose_body_diverges_abstains() {
        // FP guard: "bounded" buys the termination fact, nothing else. If the
        // body cannot reach its own end, the loop reaches the statement after
        // it only when the collection was empty — which is exactly what this
        // walk cannot decide — so the creation below stays unproved.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    foreach command {a b} {\n",
                "        return\n",
                "    }\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a loop body that cannot fall through must abstain"
        );
    }

    #[test]
    fn a_creation_inside_a_collection_loop_body_abstains() {
        // FP guard on the *selection* axis: a bounded loop is still not a
        // selectable arm. A creation written inside the body runs once per
        // element and not at all for an empty collection, so the walk must
        // not claim it the way it claims a creation in the unconditional
        // statement stream.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    foreach x {a} {\n",
                "        ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                "    }\n",
            ),
        );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a creation inside a loop body must not be claimed"
        );
    }

    #[test]
    fn a_condition_loop_in_the_dominating_prefix_abstains() {
        // FP guard for the same relaxation, on the other axis: a `while` /
        // `for` trip count depends on state no descriptor here can read, so
        // the loop may never terminate and nothing is claimed about the
        // statement after it. Only *collection* loops carry the termination
        // guarantee the relaxation rests on.
        for loop_text in [
            "    while {[incr n] < $limit} {\n        set zz 1\n    }\n",
            "    for {set i 0} {$i < $limit} {incr i} {\n        set zz 1\n    }\n",
        ] {
            let src = COMPUTED_METACLASS.replace(
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                &format!(
                    "{loop_text}    ::T::Mother create ${{NSPACE}}::class {{ superclass ::T::Mother }}\n"
                ),
            );
            assert!(
                !analysis(&src, "tcl9.0")
                    .all_classes
                    .contains_key("::T::D::class"),
                "an unbounded loop must abstain: {loop_text:?}"
            );
        }
    }

    #[test]
    fn a_declaration_body_the_walk_cannot_read_is_not_a_blocker() {
        // TP — `proc NAME ARGS [string map … {…}]` *stores* its body;
        // nothing in it runs at this call, so an unreadable body word says
        // nothing about whether the declaration falls through. `proc` says so
        // itself, through `Traits::DEFERS_BODY` — see
        // `an_immediately_executed_body_the_walk_cannot_read_still_abstains`
        // for why that has to be a declared fact rather than an inference.
        // This is tcllib clay's `proc ${NSPACE}::define {oclass args}
        // [string map [list %NSPACE% $NSPACE] {…}]`.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    proc ${NSPACE}::define {oclass args} [string map [list %NSPACE% $NSPACE] {\n",
                "        set class $oclass\n",
                "    }]\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        let result = analysis(&src, "tcl9.0");
        assert!(
            result.all_classes.contains_key("::T::D::class"),
            "an unreadable proc body must not abstain the walk; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
        assert!(
            result.class_factories().contains_key("::T::D::class"),
            "the resolved metaclass must still publish a factory"
        );
    }

    #[test]
    fn a_running_body_the_walk_cannot_read_still_abstains() {
        // FP guard: `namespace eval $ns $script` runs its body at this very
        // call and the registry types that arm (`FrameBoundary`), so a body
        // word the walk cannot read there is a fact it genuinely needed.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    namespace eval ::T [string map [list a b] {\n",
                "        set class 1\n",
                "    }]\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "an unreadable body that runs now must still abstain"
        );
    }

    #[test]
    fn an_immediately_executed_body_the_walk_cannot_read_still_abstains() {
        // FP guard, and the reason dormancy has to be *declared* rather than
        // inferred.
        //
        // None of these commands carries control-arm semantics, exactly like
        // `proc`. Unlike `proc`, every one of them **runs** its script as part
        // of this very call, so the script can raise, `return`, or otherwise
        // stop control ever reaching the creation below it. Reading "no typed
        // control semantics" as proof of dormancy would therefore let the walk
        // materialise a class created after a script that aborts.
        //
        // `BodyKind` cannot separate them either: `proc` and `uplevel` are
        // both `Structural`, because that descriptor answers *which frame*,
        // not *when*. Only `Traits::DEFERS_BODY` does, and it is unset here.
        for prefix in [
            "    uplevel 1 $script\n",
            "    uplevel 0 $script\n",
            "    uplevel #0 $script\n",
            "    oo::define ::T::Mother $script\n",
        ] {
            let src = COMPUTED_METACLASS.replace(
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                &format!(
                    "{prefix}    ::T::Mother create ${{NSPACE}}::class {{ superclass ::T::Mother }}\n"
                ),
            );
            let result = analysis(&src, "tcl9.0");
            assert!(
                !result.all_classes.contains_key("::T::D::class"),
                "an immediately-executed unreadable body must abstain: {prefix:?}; got {:?}",
                result.all_classes.keys().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn an_aborting_uplevel_script_cannot_be_walked_past() {
        // The concrete harm the guard above prevents, in one vector: the
        // script `uplevel` runs really does end the procedure before the
        // creation, so a walk that claimed the class would be reporting a
        // class no interpreter ever makes.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    uplevel 1 $script\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        let result = analysis(&src, "tcl9.0");
        assert!(
            !result.class_factories().contains_key("::T::D::class"),
            "no factory may be published past an aborting script; got {:?}",
            result.class_factories().keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_post_pass_metaclass_classifies_a_creation_in_its_own_file() {
        // TP — `::T::D::class` is proved a metaclass only by the
        // parameterised-class join, which runs *after* the walk, so a
        // creation call naming it in the same document had nothing to be
        // classified against and the class it makes went unrecorded: no
        // factory, no members, no completion.
        //
        // tclsh 8.6.16 / 9.0.4 run the whole chain: `::T::W` exists, is a
        // class, `info object class ::T::W` is `::T::D::class`, its methods
        // are `go`, and `[[::T::W new] go]` answers `went`.
        let src = format!(
            "{COMPUTED_METACLASS}::T::D::class create ::T::W {{ method go {{}} {{ return went }} }}\n"
        );
        let result = analysis(&src, "tcl9.0");
        let w = result
            .all_classes
            .get("::T::W")
            .expect("the class the post-pass metaclass makes must be recorded");
        assert!(
            w.methods.contains_key("go"),
            "its members come from the creation body; got {:?}",
            w.methods.keys().collect::<Vec<_>>()
        );
        assert!(
            w.metaclass.ends_with("T::D::class"),
            "the recorded metaclass is the head the source wrote; got {:?}",
            w.metaclass
        );
        // `::T::W` declares no superclass, so it is an ordinary class rather
        // than another factory — the replay must not manufacture one.
        assert!(
            !result.class_factories().contains_key("::T::W"),
            "a plain class must publish no factory; got {:?}",
            result.class_factories().keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_replayed_creation_can_itself_prove_the_next_one() {
        // The replay runs in document order, so a chain settles in one pass:
        // `::T::Sub` is created by the post-pass metaclass *and* declares it
        // as its superclass, which makes `::T::Sub` a factory in turn, which
        // is what classifies `::T::Leaf`.
        //
        // tclsh 8.6.16 / 9.0.4: `info object class ::T::Sub` is
        // `::T::D::class`, `info object class ::T::Leaf` is `::T::Sub`, and
        // `[[::T::Leaf new] go]` answers `leafy`.
        let src = format!(
            "{COMPUTED_METACLASS}\
             ::T::D::class create ::T::Sub {{ superclass ::T::D::class }}\n\
             ::T::Sub create ::T::Leaf {{ method go {{}} {{ return leafy }} }}\n"
        );
        let result = analysis(&src, "tcl9.0");
        assert!(
            result.class_factories().contains_key("::T::Sub"),
            "a replayed class that inherits the metaclass is a factory too; got {:?}",
            result.class_factories().keys().collect::<Vec<_>>()
        );
        let leaf = result
            .all_classes
            .get("::T::Leaf")
            .expect("the second link of the chain must be recorded");
        assert!(
            leaf.methods.contains_key("go"),
            "got {:?}",
            leaf.methods.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_unknown_head_that_never_becomes_a_factory_records_nothing() {
        // FP guard: deferring a call is not a claim about it. A head that is
        // still unknown when the join has settled — no proc, no class, no
        // registry command — must record exactly what it did before this
        // pass existed, which is nothing at all.
        let src = concat!(
            "namespace eval ::T {}\n",
            "::T::NoSuchMeta create ::T::Q { method m {} {} }\n",
        );
        let result = analysis(src, "tcl9.0");
        assert!(
            !result.all_classes.contains_key("::T::Q"),
            "an unproved head must manufacture nothing; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_incremental_path_records_the_same_classes_as_a_full_analysis() {
        // The deferred creation is *pending verdict* state, so it has to
        // survive a snapshot/restore exactly as the pending-arity buffers
        // do. The LSP's incremental path
        // restores a snapshot covering the clean prefix and re-walks only the
        // dirty chunk: if the buffer is not in the snapshot, a creation call
        // written in that prefix is gone, while the evidence that proves its
        // metaclass — the placeholder and the load-time call — is restored
        // with the result. The join then proves `::T::D::class` and nothing
        // recreates `::T::W`, so the same document answers differently
        // depending on which entry point analysed it.
        let src = format!(
            "{COMPUTED_METACLASS}\
             ::T::D::class create ::T::W {{ method go {{}} {{ return went }} }}\n\
             set unrelated 1\n"
        );
        let full = analysis(&src, "tcl9.0");
        assert!(
            full.all_classes.contains_key("::T::W"),
            "precondition: the full analysis records the class"
        );

        let commands = tcl_compiler::segmenter::segment_commands(&src);
        let split = commands.len() - 1;
        let (prefix, dirty) = commands.split_at(split);
        let mut analyser = Analyser::new();
        let (_, snapshots) =
            analyser.analyse_chunked(&src, vec![prefix.to_vec(), dirty.to_vec()], "tcl9.0");
        // Re-analyse the dirty chunk from the clean prefix's snapshot, which
        // is what an edit to the last line does.
        let mut incremental = Analyser::new();
        incremental.restore(snapshots[0].clone());
        let restored = incremental.analyse_commands(&src, dirty, "tcl9.0", true);

        let mut full_classes: Vec<&String> = full.all_classes.keys().collect();
        let mut restored_classes: Vec<&String> = restored.all_classes.keys().collect();
        full_classes.sort();
        restored_classes.sort();
        assert_eq!(
            restored_classes, full_classes,
            "incremental analysis must record the same classes as a full one"
        );
    }

    #[test]
    fn a_deferred_creation_never_leaks_into_the_next_document() {
        // The other half of owning per-run state: an analyser is reused, and
        // a walk that never runs the post-walk tail (`finalise: false`, the
        // partial-snapshot path) leaves the buffer full. Those calls belong
        // to a document that is over — their tokens index its source — so
        // carrying them forward would let the *next* document, which happens
        // to prove the same metaclass, record a class it never wrote.
        let mut analyser = Analyser::new();
        let first =
            format!("{COMPUTED_METACLASS}::T::D::class create ::T::W {{ method go {{}} {{}} }}\n");
        let first_commands = tcl_compiler::segmenter::segment_commands(&first);
        let _ = analyser.analyse_commands(&first, &first_commands, "tcl9.0", false);

        let second = COMPUTED_METACLASS.to_owned();
        let second_commands = tcl_compiler::segmenter::segment_commands(&second);
        let result = analyser.analyse_commands(&second, &second_commands, "tcl9.0", true);
        assert!(
            !result.all_classes.contains_key("::T::W"),
            "the second document writes no creation call; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_creation_written_before_its_metaclass_is_proved_stays_unrecorded() {
        // The limit this deliberately keeps. Written in this order the
        // program does not run at all: tclsh 8.6.16 / 9.0.4 both raise
        // `invalid command name "::U::D::class"`, because the metaclass does
        // not exist until `::U::mk` is called on the next line. The walk's
        // own reachability proof stops at the unknown head, so nothing is
        // claimed — the correct answer for a program with no successful run.
        let src = concat!(
            "namespace eval ::U {}\n",
            "oo::class create ::U::Mother { superclass oo::class }\n",
            "proc ::U::mk {name} { ::U::Mother create ${name}::class { superclass ::U::Mother } }\n",
            "namespace eval ::U::D {}\n",
            "::U::D::class create ::U::W { method go {} {} }\n",
            "::U::mk ::U::D\n",
        );
        let result = analysis(src, "tcl9.0");
        assert!(
            !result.all_classes.contains_key("::U::W"),
            "a creation that cannot have run must not be recorded; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_replayed_creation_keeps_the_members_its_define_stub_already_held() {
        // The regression the replay would otherwise cause. While the creation
        // was invisible, `oo::define ::T::W` had nothing to extend, so the
        // walk made a *stub* and put `extra` in it. Recording the creation
        // afterwards under the same name must not throw that away — the class
        // really has both members (tclsh 8.6.16 / 9.0.4: `info class methods
        // ::T::W` is `go extra`).
        let src = format!(
            "{COMPUTED_METACLASS}\
             ::T::D::class create ::T::W {{ method go {{}} {{ return went }} }}\n\
             ::oo::define ::T::W {{ method extra {{}} {{}} }}\n"
        );
        let result = analysis(&src, "tcl9.0");
        let w = result
            .all_classes
            .get("::T::W")
            .expect("the created class is recorded");
        assert!(
            w.methods.contains_key("go") && w.methods.contains_key("extra"),
            "both the creation body's member and the stub's must survive; got {:?}",
            w.methods.keys().collect::<Vec<_>>()
        );
        assert!(
            !w.via_define,
            "this file creates the class, so the record is not an extension stub"
        );
        assert!(
            w.metaclass.ends_with("T::D::class"),
            "got {:?}",
            w.metaclass
        );
    }

    #[test]
    fn a_replayed_creation_with_a_relative_name_homes_where_it_was_written() {
        // A replayed creation goes back through the handler the walk uses, so
        // its name homes by the same rule: `create W` written inside
        // `namespace eval ::T` is `::T::W`, not a global `::W`. Recording it
        // anywhere else would put a class in the index no interpreter has.
        //
        // tclsh 8.6.16 / 9.0.4: `info commands ::T::W` finds it and
        // `info commands ::W` does not.
        let src = format!(
            "{COMPUTED_METACLASS}namespace eval ::T {{\n    ::T::D::class create W {{ method go {{}} {{}} }}\n}}\n"
        );
        let result = analysis(&src, "tcl9.0");
        assert!(
            result.all_classes.contains_key("::T::W"),
            "the relative name homes to the enclosing namespace; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
        assert!(
            !result.all_classes.contains_key("::W"),
            "and nowhere else; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_head_the_walk_knew_only_as_a_define_stub_is_still_deferred() {
        // "Known" is not "judged". The `oo::define` here records `::T::D::class`
        // during the walk — as a stub with no factory, because the creation
        // that proves it is still a computed name — so a creation call naming
        // it looks like a call to a *recorded class*. Its verdict is no more
        // final than an unknown head's: the post-pass join is what gives that
        // stub its factory, and only then can this call be classified.
        //
        // tclsh 8.6.16 / 9.0.4 run it: `::T::D::class` has method `extra`,
        // `info object class ::T::W` is `::T::D::class`, and `[[::T::W new] go]`
        // answers `went`.
        let src = format!(
            "{COMPUTED_METACLASS}\
             ::oo::define ::T::D::class {{ method extra {{}} {{ return e }} }}\n\
             ::T::D::class create ::T::W {{ method go {{}} {{ return went }} }}\n"
        );
        let result = analysis(&src, "tcl9.0");
        let w = result
            .all_classes
            .get("::T::W")
            .expect("a stub-known metaclass must still classify its creation");
        assert!(
            w.methods.contains_key("go"),
            "got {:?}",
            w.methods.keys().collect::<Vec<_>>()
        );
        assert!(
            result
                .all_classes
                .get("::T::D::class")
                .is_some_and(|meta| meta.methods.contains_key("extra")),
            "and the metaclass keeps the stub's own member"
        );
    }

    #[test]
    fn a_stub_that_contradicts_the_replayed_creation_abstains_but_keeps_members() {
        // The other side of that join: the stub and the creation body declare
        // *different* superclasses. Two observations that disagree publish the
        // abstaining record — no factory, inheritance unknown — exactly as a
        // pair of disagreeing creations does, while both sides' declarations
        // stay, because they are declarations of this class either way.
        let src = format!(
            "{COMPUTED_METACLASS}\
             oo::class create ::T::Other {{}}\n\
             ::T::D::class create ::T::W {{ superclass ::T::Mother\n method go {{}} {{}} }}\n\
             ::oo::define ::T::W {{ superclass ::T::Other\n method extra {{}} {{}} }}\n"
        );
        let result = analysis(&src, "tcl9.0");
        let w = result
            .all_classes
            .get("::T::W")
            .expect("the contested class is still recorded");
        assert!(
            w.inheritance_unknown,
            "two disagreeing superclass observations must abstain"
        );
        assert!(
            w.methods.contains_key("go") && w.methods.contains_key("extra"),
            "an abstaining record still holds every declaration; got {:?}",
            w.methods.keys().collect::<Vec<_>>()
        );
        assert!(
            !result.class_factories().contains_key("::T::W"),
            "an abstaining record publishes no factory"
        );
    }

    #[test]
    fn a_readable_body_that_runs_now_but_is_untyped_still_abstains() {
        // TP — the readable twin of the guard above. These commands carry
        // no typed control-arm semantics, so the walk must not claim the
        // creation below merely on the strength of having no descriptor —
        // it must actually read the body.
        //
        // Every one of them runs its script as part of this call, and tclsh
        // 8.6.16 / 9.0.4 agree the statement after it is not reached — the
        // class does not exist afterwards — for both blocking completions the
        // registry can prove: a raise (`error stop`, `Terminates`) and a
        // propagating return (`return`, `ReturnsResult`). The `return` row is
        // not merely the conservative reading: both interpreters really do
        // leave the enclosing procedure, `oo::define`'s definition script
        // included.
        for prefix in [
            "    uplevel 1 {error stop}\n",
            "    eval {error stop}\n",
            "    oo::define ::T::Mother {error stop}\n",
            "    uplevel 1 {return}\n",
            "    eval {return}\n",
            "    oo::define ::T::Mother {return}\n",
        ] {
            let src = COMPUTED_METACLASS.replace(
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                &format!(
                    "{prefix}    ::T::Mother create ${{NSPACE}}::class {{ superclass ::T::Mother }}\n"
                ),
            );
            let result = analysis(&src, "tcl9.0");
            assert!(
                !result.all_classes.contains_key("::T::D::class"),
                "an aborting body that runs now must abstain: {prefix:?}; got {:?}",
                result.all_classes.keys().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn a_readable_body_that_runs_now_and_completes_is_not_a_blocker() {
        // TP control: the rule must cost nothing when the body does not block.
        // tclsh 8.6.16 / 9.0.4 agree the class *is* created after every prefix
        // here.
        //
        // The third vector is the one that sets the burden of proof. A
        // definition script is written in a vocabulary this walk cannot type —
        // `method` is not a command, it is a word `oo::define` understands —
        // so requiring an untyped body to *prove* it falls through would
        // abstain here, and on `oo::class create C { superclass D }`, which is
        // the construct the computed-metaclass walk exists to read. The rule is
        // therefore the other way round: walk past unless the body proves it
        // blocks (see `untyped_body_provably_blocks`).
        for prefix in [
            "    eval {set zz 1}\n",
            "    uplevel 1 {set zz 1}\n",
            "    oo::define ::T::Mother {method extra {} {}}\n",
        ] {
            let src = COMPUTED_METACLASS.replace(
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                &format!(
                    "{prefix}    ::T::Mother create ${{NSPACE}}::class {{ superclass ::T::Mother }}\n"
                ),
            );
            let result = analysis(&src, "tcl9.0");
            assert!(
                result.all_classes.contains_key("::T::D::class"),
                "a body that completes must not abstain: {prefix:?}; got {:?}",
                result.all_classes.keys().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn a_stored_body_that_cannot_fall_through_is_still_not_a_blocker() {
        // FP guard, and the reason the rule is "runs now" rather than
        // "readable": a `proc` body is *stored*. It never runs at this call,
        // so what it would do to control flow says nothing about the
        // declaration, which completes normally — tclsh 8.6.16 / 9.0.4 both
        // create the class after `proc helper {a} {return $a}`, whose body
        // manifestly does not fall through.
        //
        // `after` is the same fact with a different mechanism: the script is
        // scheduled, not run, so both oracles reach the creation even when the
        // scheduled script would raise.
        // The rest of the list enumerates and measures every store-only form
        // the registry ships: reading the *absence* of `DEFERS_BODY` as
        // "runs now" would make a missing trait a silent wrong answer. Each
        // row below is one
        // that gained the trait, and each was proved on tclsh 8.6.16 and
        // 9.0.4 with `proc p {} { FORM {error stop}; set ::reached 1 }` —
        // `::reached` is set on both for all of them.
        for prefix in [
            "    proc helper {a} {return $a}\n",
            "    after 0 {error stop}\n",
            "    after idle {error stop}\n",
            "    package ifneeded probe 1.0 {error stop}\n",
            "    fileevent $ch readable {error stop}\n",
            "    ::tcl::OptProc probe {} {error stop}\n",
            "    tcltest::loadScript {error stop}\n",
            "    lambda {} {error stop}\n",
            "    lambda@ :: {} {error stop}\n",
            "    defer::defer {error stop}\n",
            "    defer::with {} {error stop}\n",
            "    defer::autowith {error stop}\n",
            "    processman::onexit probe {error stop}\n",
            "    report::defstyle probe {} {error stop}\n",
            "    snit::macro probe {} {error stop}\n",
            "    snit::method ::T probe {} {error stop}\n",
            "    snit::typemethod ::T probe {} {error stop}\n",
        ] {
            let src = COMPUTED_METACLASS.replace(
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                &format!(
                    "{prefix}    ::T::Mother create ${{NSPACE}}::class {{ superclass ::T::Mother }}\n"
                ),
            );
            let result = analysis(&src, "tcl9.0");
            assert!(
                result.all_classes.contains_key("::T::D::class"),
                "a stored body must stay ignorable: {prefix:?}; got {:?}",
                result.all_classes.keys().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn a_deferred_tk_option_body_is_not_a_load_time_blocker() {
        // A widget constructor stores -command for a later UI event.  The
        // callback's `error` therefore cannot stop the constructor invocation
        // or the computed metaclass creation that follows it.  This timing is
        // attached to the exact option value, not inferred from BodyKind or a
        // command-wide DEFERS_BODY bit.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    button .b -command {error stop}\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        let result = analysis(&src, "tcl9.0");
        assert!(
            result.all_classes.contains_key("::T::D::class"),
            "a deferred Tk callback must not abort the load-time walk; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_apply_of_an_unreadable_lambda_still_abstains() {
        // FP guard — the same soundness class as the `uplevel` vector
        // above, reached through the *other* role. `apply`'s argument is
        // `ArgRole::LambdaLiteral`, not `Body`, so before this fix
        // `control_arms_for_segment` never saw it: the walk neither read the
        // lambda nor abstained on it, and claimed the creation below.
        //
        // A lambda word this walk cannot read can be anything, including a
        // body that raises — tclsh 8.6.16 and 9.0.4 agree that the statement
        // after `apply $lambda` is not reached when it does.
        // The last two vectors are readable as *text* but not as a script: a
        // body element that is not `{braced}` is list-decoded before `apply`
        // evaluates it, so its source slice is not the script that runs.
        //
        // The quoted one is the sharp case, and the reason this walk takes
        // only a braced body. Its slice is `puts a\;error stop` — an escaped
        // semicolon, so *as source* it is one `puts` command that falls
        // through. The script `apply` actually runs is the list-decoded
        // `puts a;error stop`: two commands, the second of which raises.
        // tclsh 8.6.16 / 9.0.4 agree (both print `a`, raise `stop`, and never
        // create the class), so a walk that read the slice would claim a
        // creation neither interpreter performs.
        for prefix in [
            "    apply $lambda\n",
            "    apply $lambda a b\n",
            "    apply [set lambda]\n",
            "    apply {{} error\\ stop}\n",
            "    apply {{} \"puts a\\;error stop\"}\n",
        ] {
            let src = COMPUTED_METACLASS.replace(
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                &format!(
                    "{prefix}    ::T::Mother create ${{NSPACE}}::class {{ superclass ::T::Mother }}\n"
                ),
            );
            let result = analysis(&src, "tcl9.0");
            assert!(
                !result.all_classes.contains_key("::T::D::class"),
                "an unreadable lambda must abstain: {prefix:?}; got {:?}",
                result.all_classes.keys().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn an_aborting_literal_lambda_cannot_be_walked_past() {
        // The concrete harm, with the lambda in plain sight: both oracles
        // agree the creation never happens.
        //
        //   proc mk {name} { apply {{} {error stop}}; Mother create … }
        //
        // tclsh 8.6.16 / 9.0.4: `::T::D::class` does not exist afterwards.
        for prefix in [
            "    apply {{} {error stop}}\n",
            "    apply {{} {return -code error stop}}\n",
        ] {
            let src = COMPUTED_METACLASS.replace(
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                &format!(
                    "{prefix}    ::T::Mother create ${{NSPACE}}::class {{ superclass ::T::Mother }}\n"
                ),
            );
            let result = analysis(&src, "tcl9.0");
            assert!(
                !result.class_factories().contains_key("::T::D::class"),
                "no factory may be published past an aborting lambda: {prefix:?}; got {:?}",
                result.class_factories().keys().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn a_readable_lambda_that_falls_through_is_not_a_blocker() {
        // TP control for the two guards above: the fix must not cost the walk
        // every `apply`. This lambda's body is right there, it completes
        // normally, and tclsh 8.6.16 / 9.0.4 both reach the statement after
        // it — so the creation stays proved.
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            concat!(
                "    apply {{} {set q 1}}\n",
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            ),
        );
        let result = analysis(&src, "tcl9.0");
        assert!(
            result.all_classes.contains_key("::T::D::class"),
            "a readable falling-through lambda must not abstain the walk; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
        assert!(
            result.class_factories().contains_key("::T::D::class"),
            "the resolved metaclass must still publish a factory"
        );
    }

    #[test]
    fn four_hundred_nested_foreach_bodies_do_not_abort_the_process() {
        // Run on this test's own default-sized thread — which is
        // the whole point: the walks this drives must contain themselves on
        // the 2 MiB every unremarkable caller gets, not only on the 64 MiB
        // the CLI and the LSP worker ask for. No parameterised creation
        // anywhere in the file, so none of the machinery above runs; this
        // is the plain braced-body descent, whose caps were hand-picked at
        // 256 and wanted about 4.6 MiB to reach it.
        //
        // Past the cap the analyser abstains with a notice rather than
        // truncating in silence, so the assertion is E207 and a returned
        // result — not a resolution of anything inside.
        let src: String = (0..400)
            .map(|i| format!("foreach v{i} {{a b}} {{\n"))
            .chain(std::iter::once("set inner 1\n".to_owned()))
            .chain((0..400).map(|_| "}\n".to_owned()))
            .collect();
        let codes: Vec<_> = analysis(&src, "tcl9.0")
            .diagnostics
            .iter()
            .map(|d| d.code.to_string())
            .collect();
        assert!(
            codes.iter().any(|code| code == "E207"),
            "past the cap the walk must say it stopped; got {codes:?}"
        );
    }

    #[test]
    fn deeply_nested_untyped_bodies_do_not_blow_the_static_walk_stack() {
        // The same native-stack safety net for the *untyped* body relaxation.
        // `untyped_body_provably_blocks` re-enters the statement walk,
        // which can re-enter it: `eval {eval {eval {…}}}` drives that recursion
        // by nesting alone, so it carries the same `MAX_UNKNOWN_BODY_DEPTH`
        // bound. Past the cap it abstains, the direction it takes for anything
        // it cannot read, so this asserts termination and a well-formed result
        // rather than a resolution.
        //
        // 40 is many times the cap (8) and well under the braced-body descent's
        // own limit, so a failure here is this walk's recursion, not that one's.
        let mut nest = "    set zz 1\n".to_owned();
        for _ in 0..40 {
            nest = format!("    eval {{\n{nest}    }}\n");
        }
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            &format!(
                "{nest}    ::T::Mother create ${{NSPACE}}::class {{ superclass ::T::Mother }}\n"
            ),
        );
        let result = analysis(&src, "tcl9.0");
        assert!(
            result.all_classes.contains_key("::T::Mother"),
            "the literally-written metaclass must survive the deep walk"
        );
    }

    #[test]
    fn deeply_nested_collection_loops_do_not_blow_the_static_walk_stack() {
        // Native-stack safety net for the relaxation above: the fall-through
        // walk re-enters itself once per control body it descends into,
        // including loop bodies, so it carries the same
        // `MAX_UNKNOWN_BODY_DEPTH` bound every other recursive walk in the
        // analyser has. Past the cap it abstains — the
        // direction it already takes for anything it cannot read — so this
        // asserts termination and a well-formed result, not a resolution.
        //
        // 40 is many times this walk's cap (8) and comfortably below the
        // braced-body descent's own limit (`MAX_BODY_DEPTH`, derived from a
        // stack budget in `depth_guard`), so a failure
        // here is this walk's recursion and not the generic one's.
        let nest: String = (0..40)
            .map(|i| format!("    foreach v{i} {{a b}} {{\n"))
            .chain(std::iter::once("    set zz 1\n".to_owned()))
            .chain((0..40).map(|_| "    }\n".to_owned()))
            .collect();
        let src = COMPUTED_METACLASS.replace(
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            &format!(
                "{nest}    ::T::Mother create ${{NSPACE}}::class {{ superclass ::T::Mother }}\n"
            ),
        );
        let result = analysis(&src, "tcl9.0");
        assert!(
            result.all_classes.contains_key("::T::Mother"),
            "the literally-written metaclass must survive the deep walk"
        );
    }

    /// #3108: a command substitution that raises before the creation stops the
    /// script, at load level and inside the factory procedure. tclsh 8.6.18,
    /// 9.0.5 and 9.1.0 never create `::T::D::class` where `false` is expected.
    #[test]
    fn an_error_in_an_earlier_substitution_stops_the_factory() {
        let created = |source: &str| {
            analysis(source, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class")
        };
        let call = "::T::mkdialect ::T::D\n";
        let creation = "    ::T::Mother create ${NSPACE}::class";
        for (statement, reaches) in [
            ("set y [error stop]", false),
            ("set y \"a[error stop]\"", false),
            ("set y [string length [error stop]]", false),
            ("if {[error stop]} {}", false),
            ("set y {[error stop]}", true),
            ("set y [string length abc]", true),
            ("set y [string length {[error stop]}]", true),
        ] {
            let load = COMPUTED_METACLASS.replace(call, &format!("{statement}\n{call}"));
            assert_eq!(created(&load), reaches, "load level: {statement}");
            let inside =
                COMPUTED_METACLASS.replace(creation, &format!("    {statement}\n{creation}"));
            assert_eq!(created(&inside), reaches, "in the procedure: {statement}");
        }
    }

    #[test]
    fn clay_prefix_accepts_a_normal_conditional_return() {
        let prefix = "proc ::T::known {} {}\n\
                      proc ::T::prefix {name} {\n\
                          if {[info commands $name] ne {}} return\n\
                          set after 1\n\
                      }\n\
                      ::T::prefix ::T::known\n\
                      ::T::mkdialect ::T::D\n";
        let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", prefix);
        assert!(
            analysis(&source, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "expected a factory after a successful return from the prefix procedure"
        );
        let fallthrough = source.replace("::T::prefix ::T::known\n", "::T::prefix ::T::absent\n");
        assert!(
            analysis(&fallthrough, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "the branch that falls through also reaches the factory"
        );
        let control = source.replace("}} return\n", "}} {return -code error stop}\n");
        assert!(
            !analysis(&control, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "an error completion stops execution before the factory"
        );
    }

    #[test]
    fn clay_prefix_proves_an_eval_with_its_default_script() {
        let prefix = "proc ::T::prefix {{ninja {}}} { eval $ninja }\n\
                      ::T::prefix\n\
                      ::T::mkdialect ::T::D\n";
        let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", prefix);
        assert!(
            analysis(&source, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "expected a factory after evaluating the empty default script"
        );
        let control = source.replace("::T::prefix\n", "::T::prefix {error stop}\n");
        assert!(
            !analysis(&control, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "an error from the supplied script stops execution before the factory"
        );
    }

    #[test]
    fn clay_prefix_proves_an_eval_with_a_supplied_ensemble_script() {
        let prefix = "proc ::T::audit_value {} {return value}\n\
                      proc ::T::prefix {ninja} { eval $ninja }\n\
                      ::T::prefix {\n\
                          namespace ensemble configure dict -map [dict replace \
                              [namespace ensemble configure dict -map] audit_value ::T::audit_value]\n\
                      }\n\
                      ::T::mkdialect ::T::D\n";
        let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", prefix);
        assert!(
            analysis(&source, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "expected a factory after evaluating the supplied ensemble script"
        );
    }

    #[test]
    fn clay_prefix_bound_script_uses_the_current_formal_value() {
        let prefix = "proc ::T::prefix {{ninja {}}} {%s; eval $ninja}\n\
                          ::T::prefix\n\
                          ::T::mkdialect ::T::D\n";
        for (statement, reaches_factory) in [
            ("set other 1", true),
            ("set ninja {error replaced}", false),
            ("upvar 0 ninja alias; set alias {error replaced}", false),
        ] {
            let prefix = prefix.replace("%s", statement);
            let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", &prefix);
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{statement}"
            );
        }
    }

    #[test]
    fn clay_prefix_bound_script_propagates_its_own_completion() {
        let prefix = "proc ::T::prefix {ninja} {eval $ninja; error unreachable}\n\
                          ::T::prefix {%s}\n\
                          ::T::mkdialect ::T::D\n";
        for (script, reaches_factory) in [("return done", true), ("return {done}junk", false)] {
            let prefix = prefix.replace("%s", script);
            let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", &prefix);
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{script}"
            );
        }
    }

    #[test]
    fn clay_prefix_bound_script_follows_a_guarded_declaration() {
        let prefix = "proc ::T::prefix {name arglist body {ninja {}}} {\n\
                              if {[info commands $name] ne {}} return\n\
                              proc $name $arglist $body\n\
                              eval $ninja\n\
                          }\n\
                          ::T::prefix ::T::unseen {} {}\n\
                          ::T::mkdialect ::T::D\n";
        let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", prefix);
        assert!(
            analysis(&source, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "expected the default script to survive the guarded declaration"
        );
        let error = source.replace("[info commands $name]", "[error stop]");
        assert!(
            !analysis(&error, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "an error during the guard prevents the factory call"
        );
    }

    #[test]
    fn clay_prefix_keeps_errors_from_a_return_operand() {
        let prefix = "proc ::T::prefix {} {return %s}\n\
                          ::T::prefix\n\
                          ::T::mkdialect ::T::D\n";
        for (result, reaches_factory) in [("done", true), ("[error stop]", false)] {
            let source = COMPUTED_METACLASS
                .replace("::T::mkdialect ::T::D\n", &prefix.replace("%s", result));
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{result}"
            );
        }
    }

    #[test]
    fn clay_prefix_checks_only_the_condition_substitutions_that_run() {
        let prefix = "proc ::T::prefix {} {%s}\n\
                          ::T::prefix\n\
                          ::T::mkdialect ::T::D\n";
        for (body, reaches_factory) in [
            ("if {0 && [error stop]} {set x 1}", true),
            ("if {1 || [error stop]} {set x 1}", true),
            ("if {1 ? 1 : [error stop]} {set x 1}", true),
            ("if {1} {set x 1} elseif {[error stop]} {set x 2}", true),
            ("if {1 && [error stop]} {set x 1}", false),
            ("if {0} {set x 1} elseif {[error stop]} {set x 2}", false),
            ("if {1 && [set y 1]} {set x 1}", true),
            ("if {0} {set x 1} elseif {[set y 1]} {set x 2}", true),
            ("if {[string length [set y ab]] == 2} {set x 1}", true),
        ] {
            let source =
                COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", &prefix.replace("%s", body));
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{body}"
            );
        }
    }

    #[test]
    fn clay_prefix_proves_the_body_a_substituted_command_runs() {
        let prefix = "proc ::T::prefix {ninja} {eval $ninja}\n\
                          ::T::prefix {%s}\n\
                          ::T::mkdialect ::T::D\n";
        for (script, reaches_factory) in [
            ("return [eval {set x 1}]", true),
            ("return [eval {error stop}]", false),
        ] {
            let source = COMPUTED_METACLASS
                .replace("::T::mkdialect ::T::D\n", &prefix.replace("%s", script));
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{script}"
            );
        }
    }

    #[test]
    fn clay_prefix_walks_a_bound_script_only_as_tcl_reads_it() {
        let prefix = "proc ::T::prefix {ninja} {eval $ninja}\n\
                          ::T::prefix %s\n\
                          ::T::mkdialect ::T::D\n";
        for (word, reaches_factory) in [
            ("\"set x 1;set y 2\"", true),
            ("{set x [set y 1]}", true),
            ("\"set x 1\\;error\\ stop\"", false),
            ("{set x [error stop]}", false),
        ] {
            let source =
                COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", &prefix.replace("%s", word));
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{word}"
            );
        }
    }

    #[test]
    fn clay_prefix_forgets_a_formal_a_substitution_writes() {
        let prefix = "proc ::T::prefix {{ninja {}}} {%s; eval $ninja}\n\
                          ::T::prefix\n\
                          ::T::mkdialect ::T::D\n";
        for (statement, reaches_factory) in [
            ("set x [set other 1]", true),
            ("set x [set ninja {error stop}]", false),
            ("if {[set ninja {error stop}] ne {}} {set z 1}", false),
        ] {
            let source = COMPUTED_METACLASS
                .replace("::T::mkdialect ::T::D\n", &prefix.replace("%s", statement));
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{statement}"
            );
        }
    }

    #[test]
    fn clay_prefix_checks_a_substituted_procedure_call_s_own_words() {
        let prefix = "proc ::T::identity {x} {return $x}\n\
                      proc ::T::prefix {ninja} {eval $ninja}\n\
                          ::T::prefix {%s}\n\
                          ::T::mkdialect ::T::D\n";
        for (script, reaches_factory) in [
            ("return [::T::identity [set q 1]]", true),
            ("return [::T::identity [error stop]]", false),
        ] {
            let source = COMPUTED_METACLASS
                .replace("::T::mkdialect ::T::D\n", &prefix.replace("%s", script));
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{script}"
            );
        }
    }

    #[test]
    fn clay_prefix_forgets_a_formal_a_nested_body_writes() {
        // tclsh 8.4.20 to 9.1.0: the caught `set` rebinds `ninja`, so `eval
        // $ninja` raises `stop`.
        for (body, reaches_factory) in [
            ("catch {set other 1}; eval $ninja", true),
            ("catch {set ninja {error stop}}; eval $ninja", false),
            ("foreach ninja {{error stop}} {}; eval $ninja", false),
        ] {
            let prefix = format!(
                "proc ::T::prefix {{{{ninja {{}}}}}} {{{body}}}\n::T::prefix\n::T::mkdialect ::T::D\n"
            );
            let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", &prefix);
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{body}"
            );
        }
    }

    #[test]
    fn clay_prefix_checks_expression_words_of_any_command() {
        // tclsh 8.4.20 to 9.1.0: `expr {[error stop]}` raises `stop`; under
        // `1 ||` the substitution never runs.
        let prefix = "proc ::T::prefix {ninja} {eval $ninja}\n\
                          ::T::prefix {%s}\n\
                          ::T::mkdialect ::T::D\n";
        for (script, reaches_factory) in [
            ("expr {1 || [error stop]}", true),
            ("expr {[set q 1]}", true),
            ("expr {[error stop]}", false),
            ("set x [expr {[error stop]}]", false),
        ] {
            let source = COMPUTED_METACLASS
                .replace("::T::mkdialect ::T::D\n", &prefix.replace("%s", script));
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{script}"
            );
        }
    }

    #[test]
    fn clay_prefix_forgets_a_formal_a_dynamic_unset_destroys() {
        // tclsh 8.4.20 to 9.1.0: `can't read "ninja": no such variable`; the
        // control unsets another variable and runs the empty default.
        for (body, reaches_factory) in [
            ("unset $name; eval $ninja", false),
            ("unset other; eval $ninja", true),
        ] {
            let source = COMPUTED_METACLASS.replace(
                "::T::mkdialect ::T::D\n",
                &format!(
                    "proc ::T::prefix {{{{ninja {{}}}} {{name ninja}}}} {{set other 1; {body}}}\n\
                     ::T::prefix\n\
                     ::T::mkdialect ::T::D\n"
                ),
            );
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{body}"
            );
        }
    }

    #[test]
    fn clay_prefix_checks_substitutions_in_a_loop_body() {
        // tclsh 8.4.20 to 9.1.0: the loop or `eval` body's `[error stop]`
        // raises `stop`. tclsh 8.6.18 and 9.1.0: a lambda's `return` ends
        // only its `apply`, which completes normally, and only once `apply`
        // has bound the lambda's formals (`wrong # args` otherwise).
        let prefix = "proc ::T::prefix {ninja} {eval $ninja}\n\
                          ::T::prefix {%s}\n\
                          ::T::mkdialect ::T::D\n";
        for (script, reaches_factory) in [
            ("foreach x {1} {set y [set q 1]}", true),
            ("foreach x {1} {set y [error stop]}", false),
            ("eval {set y [set q 1]}", true),
            ("eval {set y [error stop]}", false),
            ("uplevel 0 {set y [error stop]}", false),
            ("eval {set q [apply {{} {return done}}]}", true),
            ("eval {set q [apply {{} {error stop}}]}", false),
            ("eval {set q [apply {{required} {return done}}]}", false),
            ("eval {set q [apply {{required} {return done}} 1]}", true),
        ] {
            let source = COMPUTED_METACLASS
                .replace("::T::mkdialect ::T::D\n", &prefix.replace("%s", script));
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{script}"
            );
        }
    }

    #[test]
    fn clay_prefix_resolves_loop_body_calls_in_the_procedure_namespace() {
        // tclsh 8.4.20, 8.6.18 and 9.1.0: `helper` inside `::T::prefix`'s
        // loop and `eval` bodies resolves to `::T::helper` and completes.
        // tclsh 8.5.19 to 9.1.0: a lambda runs in its namespace element,
        // relative to `::`, or `::` without one; a missing namespace, or a
        // parameter list `apply` rejects, raises an error. tclsh 8.4.20 to
        // 9.1.0: a `namespace eval` or `namespace inscope` body resolves in
        // its target namespace (relative to the caller's, `::` as fallback),
        // `inscope` needs that namespace to exist, and `uplevel #0` resolves
        // in `::`. tclsh 8.5.19 to 9.1.0: a lambda of four elements is
        // refused before its body runs.
        //
        // `apply` and `inscope` refuse a missing namespace, and a declaration
        // elsewhere in the document is no proof it exists here (tclsh 8.5.19
        // and 9.1.0: `::Missing`, declared only in the never-called `setup`,
        // is `not found`). An earlier `namespace eval` creates a namespace and
        // its ancestors, before its own body runs.
        for (prefix_name, body, reaches_factory) in [
            ("::T::prefix", "apply {{} {return done} ::Missing}", false),
            ("::T::prefix", "foreach x {1} {set y [helper]}", true),
            ("::T::prefix", "eval {set y [helper]}", true),
            ("::T::prefix", "foreach x {1} {helper}", true),
            ("::T::prefix", "foreach x {1} {set y [stopper]}", false),
            ("::T::prefix", "apply {{x y} {set q 1}} 1 2", true),
            ("::T::prefix", "apply {{{x y z}} {set q 1}} 1", false),
            ("::T::prefix", "apply {{} {set q [helper]} ::T}", true),
            ("::T::prefix", "apply {{} {set q [helper]} T}", true),
            ("::T::prefix", "apply {{} {set q [helper]}}", false),
            ("::T::prefix", "apply {{} {set q 1} ::Nope}", false),
            ("::prefix", "namespace eval ::T {set q [helper]}", true),
            ("::prefix", "namespace eval T {set q [helper]}", true),
            ("::T::prefix", "namespace eval ::U {set q [helper]}", false),
            (
                "::T::prefix",
                "namespace inscope ::T {set q [helper]}",
                true,
            ),
            ("::prefix", "namespace inscope ::Nope {set q 1}", false),
            ("::T::prefix", "uplevel #0 {set q [helper2]}", true),
            ("::T::prefix", "uplevel #0 {set q [helper]}", false),
            ("::T::prefix", "apply {{} {set q 1} ::Empty}", true),
            ("::T::prefix", "namespace inscope ::Empty {set q 1}", true),
            ("::T::prefix", "namespace inscope Empty {set q 1}", false),
            (
                "::T::prefix",
                "namespace eval Nest {namespace inscope ::T::Nest {set q 1}}",
                true,
            ),
            (
                "::T::prefix",
                "foreach x {} {namespace eval ::Maybe {}}; apply {{} {return done} ::Maybe}",
                false,
            ),
            (
                "::T::prefix",
                "namespace eval ::Gone {}; namespace delete ::Gone; apply {{} {return done} ::Gone}",
                false,
            ),
            ("::T::prefix", "set x", false),
            ("::T::prefix", "set x 1; set x", true),
            (
                "::T::prefix",
                "namespace inscope :: {set q [helper2]}",
                true,
            ),
            ("::T::prefix", "apply {{} {return done} ::}", true),
            ("::T::prefix", "apply {{} {return done} :: extra}", false),
        ] {
            let prefix = format!(
                "namespace eval ::Empty {{}}\n\
                 proc ::setup {{}} {{namespace eval ::Missing {{}}}}\n\
                 proc ::T::helper {{}} {{return done}}\n\
                 proc ::helper2 {{}} {{return done}}\n\
                 proc ::T::stopper {{}} {{error stop}}\n\
                 proc {prefix_name} {{}} {{{body}}}\n\
                 {prefix_name}\n\
                 ::T::mkdialect ::T::D\n"
            );
            let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", &prefix);
            assert_eq!(
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class"),
                reaches_factory,
                "{prefix_name}: {body}"
            );
        }
    }

    /// Prefixes for #3202, each `(before, body, after, reaches_factory)`.
    /// tclsh 8.5.19 to 9.1.0: a command runs only once a statement that
    /// has already run defines it. A `proc` that runs later, inside a
    /// procedure nobody calls, or in a loop over nothing, leaves the call
    /// `invalid command name`; a rename leaves the old name undefined. A
    /// `{*}` argument that expands to nothing leaves a required formal
    /// unbound (`wrong # args`). The renamed `::T::moved` completes in Tcl,
    /// but the walk has no body for the new name, so it abstains. A `TclOO`
    /// definition body (`superclass oo::class`) completes whatever the
    /// document declares later.
    const ISSUE_3202_ROWS: &[(&str, &str, &str, bool)] = &[
        (
            "proc ::helper {} {return done}\n\
             oo::class create ::T::Other {\n\
                 supe oo::class\n\
                 forward echo list\n\
                 export sample\n\
                 self method sample {} {return sample}\n\
                 method sample {} {return sample}\n\
             }",
            "helper",
            "proc ::T::helper {} {error stop}",
            true,
        ),
        (
            "proc ::helper {} {return done}\n\
             oo::class create ::T::Other {\n\
                 superclass oo::class\n\
                 method sample {} {return sample}\n\
             }",
            "helper",
            "proc ::T::helper {} {error stop}",
            true,
        ),
        (
            "proc ::helper {} {return done}\n\
             oo::class create ::T::Other {\n\
                 foreach x {} {error stop}\n\
                 proc ::T::helper {} {error stop}\n\
             }",
            "helper",
            "proc ::T::helper {} {error stop}",
            false,
        ),
        (
            "proc ::helper {} {return done}\n\
             proc ::T::up {} {uplevel 1 {foreach x {} {error stop}; proc ::T::helper {} {error stop}}}\n\
             ::T::up",
            "helper",
            "",
            false,
        ),
        (
            "proc ::helper {} {return done}\n\
             proc ::T::up {} {uplevel 1 {set unrelated 1}}\n::T::up",
            "helper",
            "",
            true,
        ),
        (
            "proc ::helper {} {return done}\n\
             catch {foreach x {} {error stop}; proc ::T::helper {} {error stop}}",
            "helper",
            "",
            false,
        ),
        (
            "proc ::helper {} {return done}\ncatch {set unrelated 1}",
            "helper",
            "",
            true,
        ),
        (
            "proc ::T::helper {} {return done}",
            "catch {rename ::T::helper {}; error caught}; eval {helper}",
            "",
            false,
        ),
        (
            "",
            "interp alias {} ::return {} error; ::return stop",
            "",
            false,
        ),
        (
            "foreach x {} {proc ::T::helper {} {error stop}}
             proc ::T::helper {} {return done}",
            "helper",
            "",
            true,
        ),
        (
            "namespace eval ::X {proc helper {} {return done}}
             namespace eval ::T {namespace path ::X}",
            "eval {helper}",
            "proc ::T::helper {} {return done}",
            false,
        ),
        (
            "proc ::helper {} {return done}
             namespace eval ::X {proc helper {} {error stop}}
             namespace eval ::T {namespace path ::X}",
            "eval {helper}",
            "",
            false,
        ),
        ("", "apply {{required} {return done}} {*}{}", "", false),
        (
            "proc ::T::needs {a} {return}",
            "::T::needs {*}{}",
            "",
            false,
        ),
        (
            "proc ::T::pre {} {proc ::T::helper3 {} {}}",
            "foreach x {1} {helper3}",
            "",
            false,
        ),
        (
            "",
            "foreach x {1} {late}",
            "proc ::T::late {} {return done}",
            false,
        ),
        ("", "eval {late}", "proc ::T::late {} {return done}", false),
        ("", "late", "proc ::T::late {} {return done}", false),
        (
            "proc ::T::pre2 {} {proc ::T::made {} {return done}}\n::T::pre2",
            "foreach x {1} {made}",
            "",
            true,
        ),
        ("foreach x {} {proc ::T::cond {} {}}", "cond", "", false),
        (
            "proc ::T::orig {} {return done}\nrename ::T::orig ::T::moved",
            "foreach x {1} {orig}",
            "",
            false,
        ),
        (
            "proc ::T::orig {} {return done}\nrename ::T::orig ::T::moved",
            "foreach x {1} {moved}",
            "",
            false,
        ),
        (
            "namespace eval ::T {proc inns {} {return done}}",
            "eval {inns}",
            "",
            true,
        ),
        ("proc ::gh {} {return done}", "foreach x {1} {gh}", "", true),
        (
            "proc ::T::early {} {return done}",
            "foreach x {1} {early}",
            "",
            true,
        ),
        // A definition body resolves `superclass` in its definer's
        // context, not as the later global procedure.
        ("", "set q 1", "proc ::superclass {} {}", true),
        // `uplevel 1` runs in the caller's frame, here `::X`, so the
        // later `::T::helper` says nothing about what `helper` names.
        (
            "proc ::T::up {} {uplevel 1 {helper}}",
            "namespace eval ::X {proc helper {} {return done}; ::T::up}",
            "proc ::T::helper {} {return done}",
            true,
        ),
        // An alias made or deleted in a child interpreter leaves this
        // interpreter's `::T::helper` the procedure; one made here
        // replaces it, and the walk has no body for the alias.
        (
            "proc ::T::helper {} {return done}\n\
             interp create child\n\
             interp alias child ::T::helper {} list",
            "foreach x {1} {helper}",
            "",
            true,
        ),
        (
            "proc ::T::helper {} {return done}\n\
             interp create child\n\
             interp alias child ::T::helper {} list\n\
             interp alias child ::T::helper {}",
            "foreach x {1} {helper}",
            "",
            true,
        ),
        (
            "proc ::T::helper {} {return done}\n\
             interp alias {} ::T::helper {} list",
            "foreach x {1} {helper}",
            "",
            false,
        ),
        // An unqualified interpreter alias, and its deletion, name the
        // global `::helper` from any namespace.
        (
            "proc ::T::helper {} {return done}\n\
             namespace eval ::T {interp alias {} helper {} list}",
            "foreach x {1} {helper}",
            "",
            true,
        ),
        (
            "proc ::T::helper {} {return done}\n\
             namespace eval ::T {interp alias {} helper {} list}\n\
             namespace eval ::T {interp alias {} helper {}}",
            "foreach x {1} {helper}",
            "",
            true,
        ),
        // Tcl changes only the caller's ::X::helper. The walk abstains
        // because a runtime-selected frame does not prove the table update.
        (
            "proc ::T::helper {} {return done}\n\
             proc ::T::up {} {uplevel 1 {rename helper moved}}\n\
             namespace eval ::X {proc helper {} {}; ::T::up}",
            "foreach x {1} {::T::helper}",
            "",
            false,
        ), // A loop that may define `::T::helper` leaves it a possible shadow of
        // `::helper`, so the call abstains: here Tcl raises `stop`.
        (
            "proc ::helper {} {return done}\n\
             foreach x {1} {proc ::T::helper {} {error stop}}",
            "helper",
            "",
            false,
        ),
        // Likewise a loop that may rename the procedure away: here Tcl
        // raises `invalid command name`.
        (
            "proc ::T::helper {} {return done}\n\
             foreach x {1} {rename ::T::helper {}}",
            "foreach y {1} {::T::helper}",
            "",
            false,
        ),
    ];

    #[test]
    fn clay_prefix_calls_only_commands_defined_by_then_issue_3202() {
        let mismatches = ISSUE_3202_ROWS
            .iter()
            .copied()
            .filter(|(before, body, after, reaches_factory)| {
                let prefix = format!(
                    "{before}\n\
                 proc ::T::prefix {{}} {{{body}}}\n\
                 ::T::prefix\n\
                 {after}\n\
                 ::T::mkdialect ::T::D\n"
                );
                let source = COMPUTED_METACLASS.replace("::T::mkdialect ::T::D\n", &prefix);
                analysis(&source, "tcl9.0")
                    .class_factories()
                    .contains_key("::T::D::class")
                    != *reaches_factory
            })
            .collect::<Vec<_>>();
        assert!(mismatches.is_empty(), "{mismatches:#?}");
    }

    #[test]
    fn clay_prefix_uses_the_default_to_select_the_dialect_branch() {
        let source = COMPUTED_METACLASS
            .replace(
                "proc ::T::mkdialect {name}",
                "proc ::T::mkdialect {name {parent {}}}",
            )
            .replace(
                "::T::Mother create ${NSPACE}::class",
                "if {$parent eq \"\"} {\n\
                     set ancestors {}\n\
                 } else {\n\
                     apply [list parent {error unreachable_parent} ::T] $parent\n\
                 }\n\
                 ::T::Mother create ${NSPACE}::class",
            );
        assert!(
            analysis(&source, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "the default must select the branch that reaches the factory"
        );
        let with_parent = source.replace(
            "::T::mkdialect ::T::D\n",
            "::T::mkdialect ::T::D ::T::named\n",
        );
        assert!(
            !analysis(&with_parent, "tcl9.0")
                .class_factories()
                .contains_key("::T::D::class"),
            "the supplied parent selects a branch that prevents factory creation"
        );
    }

    #[test]
    fn full_tcllib_clay_dialect_metaclass_resolves_when_the_corpus_is_available() {
        // Exact tcllib 2.0 corpus oracle. Developer/bootstrap environments
        // fetch this source under tmp; a source-only distribution may omit it.
        //
        // Corpus-gated: a checkout without the corpus must not
        // read as a silent pass — announce the skip on stderr, matching the
        // convention `tcl-lsp-db/tests/compiler_check_corpus.rs` already uses
        // for the same tcllib-2.0 corpus ("skip: {path} not present"), so
        // `cargo test -- --nocapture` (or a failure elsewhere in the run)
        // makes it obvious this test asserted nothing.
        //
        // # What this pins, and why not more
        //
        // `::clay::dialect::MotherOfAllMetaClasses` is written literally
        // (`::oo::class create … { superclass ::oo::class }`), so it is a
        // straight true positive: the corpus must publish its factory, and
        // `::clay::class` must be recorded as a class.
        //
        // What is deliberately *not* asserted is that `::clay::class`
        // publishes a factory of its own. That class is manufactured inside
        // `::clay::dialect::create` under the computed name
        // `${NSPACE}::class`, so proving the name needs the whole dominating
        // prefix to be statically executable — from the file's first command
        // to the `::clay::dialect::create ::clay` call site, and from the
        // procedure's first statement to the creation. Four constructs stand
        // in that prefix. Two were *over-broad* abstentions and are fixed
        // alongside this test (see
        // `a_collection_loop_in_the_dominating_prefix_preserves_provenance`
        // and `a_declaration_body_the_walk_cannot_read_is_not_a_blocker`).
        // The other two are genuine limits of the static-execution walk, both
        // inside the `::clay::PROC` helper the file calls at load time:
        //
        //  * `if {[info commands $name] ne {}} return` — a conditional
        //    `return` selected by the live command table. The walk treats "an
        //    arm may not reach the next statement" as a reason to abstain
        //    rather than distinguishing an early *normal* completion from an
        //    abnormal one;
        //  * `eval $ninja` — the fall-through proof carries no argument
        //    binding, so it cannot see that this call site leaves `ninja` at
        //    its `{}` default.
        //
        // Asserting the *absence* of a `::clay::class` factory would ossify
        // those two limits: lifting either is a strict improvement and must
        // not be reported here as a failure. So this test asserts only what
        // is proved, and the prose above records the boundary instead.
        let corpus = std::env::var_os("TCLLIB_2_0_DIR").map_or_else(
            || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tcllib-2.0"),
            std::path::PathBuf::from,
        );
        let path = corpus.join("modules/clay/clay.tcl");
        let Ok(src) = std::fs::read_to_string(&path) else {
            eprintln!(
                "skip: {} not present (fetch tcllib 2.0 under tmp/, or set TCLLIB_2_0_DIR)",
                path.display()
            );
            return;
        };
        let result = analysis(&src, "tcl9.0");
        assert!(
            result.all_classes.contains_key("::clay::class"),
            "the exact tcllib 2.0 corpus must record ::clay::class; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
        assert_eq!(
            result
                .all_classes
                .get("::clay::dialect::MotherOfAllMetaClasses")
                .map(|class| class.superclasses.as_slice()),
            Some(&["::oo::class".to_owned()][..]),
            "the literally-written dialect root must keep its superclass"
        );
        assert!(
            result
                .class_factories()
                .contains_key("::clay::dialect::MotherOfAllMetaClasses"),
            "the literally-written dialect root must publish its factory; factories={:?}",
            result.class_factories().keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_unresolvable_record_is_retracted_once_a_real_name_is_proved() {
        // FP guard — a class literally named `::T::${ns}::class`
        // exists in no interpreter, so once the real name is proved the
        // phantom must not remain beside it in the class index.
        let result = analysis(COMPUTED_METACLASS, "tcl9.0");
        assert!(
            !result.all_classes.contains_key("::T::${ns}::class"),
            "the unresolved placeholder must be retracted; got {:?}",
            result.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_later_define_stub_does_not_cost_the_metaclass_its_factory() {
        // TP — an `oo::define` on the computed-name class creates a
        // stub whose `metaclass` was never written, so it holds
        // `ClassDef::default()`'s `"oo::class"`. That default is not an
        // observation: joining it against the proved `::T::Mother` must not
        // read as two walks disagreeing — treating it that way would
        // abstain the record down to `factory: None` with no superclasses.
        let src =
            format!("{COMPUTED_METACLASS}::oo::define ::T::D::class {{ method m {{}} {{}} }}\n");
        let result = analysis(&src, "tcl9.0");
        let class = result
            .all_classes
            .get("::T::D::class")
            .expect("the resolved metaclass must still be recorded");
        assert_eq!(
            class.superclasses.as_slice(),
            &["::T::Mother".to_owned()][..],
            "the proved superclass must survive the stub join"
        );
        assert!(
            result.class_factories().contains_key("::T::D::class"),
            "the resolved metaclass must keep its factory; factories={:?}",
            result.class_factories().keys().collect::<Vec<_>>()
        );
        assert!(
            class.metaclass.ends_with("T::Mother"),
            "the joined record must name the metaclass the source wrote, \
             not the default stand-in; got {:?}",
            class.metaclass
        );
        assert!(
            class.methods.contains_key("m"),
            "the stub's own member must still land; methods={:?}",
            class.methods.keys().collect::<Vec<_>>()
        );
        assert!(
            !class.via_define,
            "the class is created in this file, so it is not an extension stub"
        );
    }

    #[test]
    fn a_define_stub_replaces_a_member_the_creation_body_also_declared() {
        // The two records the join unions are ordered whenever one
        // of them is an `oo::define`: the class has to exist before it can
        // be extended, so the stub ran second and its `method m` replaces.
        // tclsh 8.6.16 on the same shape answers `{a b} …` for
        // `info class definition ::T::D::class m`.
        let src = format!(
            "{}::oo::define ::T::D::class {{ method m {{a b}} {{}} }}\n",
            COMPUTED_METACLASS.replace(
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                "    ::T::Mother create ${NSPACE}::class {\n\
                 \x20       superclass ::T::Mother\n\
                 \x20       method m {a} {}\n\
                 \x20   }\n",
            )
        );
        let result = analysis(&src, "tcl9.0");
        let method = result
            .all_classes
            .get("::T::D::class")
            .and_then(|class| class.methods.get("m"))
            .expect("the contested member is recorded once");
        assert_eq!(
            method.params.len(),
            2,
            "the `oo::define` body's declaration is the live one; got {:?}",
            method.params
        );
    }

    #[test]
    fn two_creations_naming_one_class_under_different_metaclasses_abstain() {
        // FP guard at the source level: the gate added there must
        // stay a statement about *unobserved* metaclasses only. Both of
        // these creations read a head word, and they disagree, so the
        // record must still abstain — no factory, inheritance unknown —
        // exactly as it did before the gate existed. Without this, dropping
        // the `metaclass_provenance: Observed` at the creation site is invisible.
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::MotherA { superclass oo::class }\n",
            "oo::class create ::T::MotherB { superclass oo::class }\n",
            "::T::MotherA create ::T::D::class { method m {} {} }\n",
            "proc ::T::mk {name} {\n",
            "    ::T::MotherB create ${name}::class { method m {} {} }\n",
            "}\n",
            "::T::mk ::T::D\n",
        );
        let result = analysis(src, "tcl9.0");
        let class = result
            .all_classes
            .get("::T::D::class")
            .expect("the contested class is still recorded");
        assert!(
            class.superclasses.is_empty()
                && class.metaclass_provenance == MetaclassProvenance::Observed,
            "both bodies declare no superclass, so the metaclass is the only \
             thing this pair disagrees about"
        );
        assert!(
            class.inheritance_unknown,
            "two observed, disagreeing metaclasses must abstain the record"
        );
        assert!(
            class.factory.is_none(),
            "an abstaining record must publish no factory"
        );
    }

    #[test]
    fn a_define_stub_that_wins_the_join_still_sheds_its_stub_provenance() {
        // The mirror of the case above: the stub declares the
        // superclass and the creation body does not, so the *stub* is the
        // more complete observation and wins the join. It is still not a
        // cross-file extension record — this file creates the class — and
        // the creation observation's own facts must survive underneath it.
        let src = format!(
            "{}::oo::define ::T::D::class {{ superclass ::T::Mother }}\n",
            COMPUTED_METACLASS.replace(
                "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
                "    ::T::Mother create ${NSPACE}::class { method m {} {} }\n",
            )
        );
        let result = analysis(&src, "tcl9.0");
        let class = result
            .all_classes
            .get("::T::D::class")
            .expect("the resolved metaclass must still be recorded");
        assert_eq!(
            class.superclasses.as_slice(),
            &["::T::Mother".to_owned()][..],
            "the stub's superclass must survive"
        );
        assert!(
            class.methods.contains_key("m"),
            "the creation body's member must survive the stub winning; methods={:?}",
            class.methods.keys().collect::<Vec<_>>()
        );
        assert!(
            class.metaclass.ends_with("T::Mother")
                && class.metaclass_provenance == MetaclassProvenance::Observed,
            "the winning stub never read a metaclass, so it must adopt the \
             one the creation observed; got {:?}",
            class.metaclass
        );
        assert!(
            !class.via_define,
            "a record one of whose observations is the creation is not a stub"
        );
    }

    #[test]
    fn each_literal_call_site_proves_its_own_metaclass() {
        // TP — two call sites, two literals, two real metaclasses.
        // This is the clay / practcl shape: one `oo::dialect::create` proc
        // manufacturing a per-dialect metaclass for each caller.
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mkdialect {ns} {\n",
            "    ::T::Mother create ${ns}::class { superclass ::T::Mother }\n",
            "}\n",
            "::T::mkdialect ::T::D\n",
            "::T::mkdialect ::T::E\n",
        );
        let result = analysis(src, "tcl9.0");
        for want in ["::T::D::class", "::T::E::class"] {
            assert!(
                result.all_classes.contains_key(want),
                "expected {want}; got {:?}",
                result.all_classes.keys().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn computed_creation_materialises_only_the_selected_if_arm() {
        let source = |enabled: &str| {
            format!(
                "namespace eval ::T {{}}\n\
                 oo::class create ::T::Mother {{ superclass oo::class }}\n\
                 proc ::T::mk {{name enabled}} {{\n\
                     if {{$enabled}} {{ ::T::Mother create ${{name}}::class {{}} }}\n\
                 }}\n\
                 ::T::mk ::T::D {enabled}\n"
            )
        };
        assert!(
            analysis(&source("1"), "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );
        assert!(
            !analysis(&source("0"), "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );
        assert!(
            !analysis(&source("$runtime"), "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );
    }

    #[test]
    fn computed_creation_requires_the_load_time_call_path_to_execute() {
        let source = |condition: &str| {
            format!(
                "namespace eval ::T {{}}\n\
                 oo::class create ::T::Mother {{ superclass oo::class }}\n\
                 proc ::T::mk {{name}} {{\n\
                     ::T::Mother create ${{name}}::class {{}}\n\
                 }}\n\
                 if {{{condition}}} {{ ::T::mk ::T::Ghost }}\n"
            )
        };
        assert!(
            !analysis(&source("0"), "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class")
        );
        assert!(
            analysis(&source("1"), "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class")
        );
        assert!(
            !analysis(&source("$runtime"), "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class")
        );
    }

    #[test]
    fn load_time_call_requires_every_dominating_prefix_to_fall_through() {
        let base = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name} { ::T::Mother create ${name}::class {} }\n",
        );
        let top = format!("{base}error stopped\n::T::mk ::T::TopGhost\n");
        assert!(
            !analysis(&top, "tcl9.0")
                .all_classes
                .contains_key("::T::TopGhost::class")
        );

        let arm = format!("{base}if {{1}} {{\n  error stopped\n  ::T::mk ::T::ArmGhost\n}}\n");
        assert!(
            !analysis(&arm, "tcl9.0")
                .all_classes
                .contains_key("::T::ArmGhost::class")
        );

        let live = format!("{base}if {{1}} {{ set x ok; ::T::mk ::T::Live }}\n");
        assert!(
            analysis(&live, "tcl9.0")
                .all_classes
                .contains_key("::T::Live::class")
        );

        let proc_error = format!(
            "{base}proc ::T::stop {{}} {{ error stopped }}\n::T::stop\n::T::mk ::T::ProcGhost\n"
        );
        assert!(
            !analysis(&proc_error, "tcl9.0")
                .all_classes
                .contains_key("::T::ProcGhost::class"),
            "a prior user procedure with non-normal completion blocks the later call"
        );
    }

    #[test]
    fn load_time_call_requires_nested_control_to_reach_its_end() {
        let base = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name} { ::T::Mother create ${name}::class {} }\n",
        );
        for prefix in [
            "if {1} { error stopped }",
            "switch yes { yes { error stopped } }",
            "try {} finally { error stopped }",
            "while {0} {}",
            "notARegisteredCommand",
        ] {
            let src = format!("{base}{prefix}\n::T::mk ::T::Ghost\n");
            assert!(
                !analysis(&src, "tcl9.0")
                    .all_classes
                    .contains_key("::T::Ghost::class"),
                "prefix must abstain: {prefix}"
            );
        }

        let live = format!("{base}if {{0}} {{ error stopped }}\n::T::mk ::T::Live\n");
        assert!(
            analysis(&live, "tcl9.0")
                .all_classes
                .contains_key("::T::Live::class")
        );
    }

    #[test]
    fn malformed_and_handler_dependent_prefixes_do_not_publish_factories() {
        let base = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name} { ::T::Mother create ${name}::class {} }\n",
        );
        for prefix in [
            "set",
            "if {1}",
            "if {1} then",
            "if {0} {} else \"error stopped\"",
            "switch yes { yes \"error stopped\" }",
            "try {} finally \"error stopped\"",
            "try {} on ok {} { error stopped }",
        ] {
            let src = format!("{base}{prefix}\n::T::mk ::T::Ghost\n");
            assert!(
                !analysis(&src, "tcl9.0")
                    .all_classes
                    .contains_key("::T::Ghost::class"),
                "prefix must abstain: {prefix}"
            );
        }
    }

    #[test]
    fn load_time_switch_and_try_paths_select_only_executed_factory_calls() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name} { ::T::Mother create ${name}::class {} }\n",
            "switch no {\n",
            "    yes { ::T::mk ::T::SwitchGhost }\n",
            "    default { ::T::mk ::T::SwitchReal }\n",
            "}\n",
            "try {} on error {message options} {\n",
            "    ::T::mk ::T::HandlerGhost\n",
            "} finally {\n",
            "    ::T::mk ::T::FinallyReal\n",
            "}\n",
        );
        let result = analysis(src, "tcl9.0");
        assert!(result.all_classes.contains_key("::T::SwitchReal::class"));
        assert!(result.all_classes.contains_key("::T::FinallyReal::class"));
        assert!(!result.all_classes.contains_key("::T::SwitchGhost::class"));
        assert!(!result.all_classes.contains_key("::T::HandlerGhost::class"));
    }

    #[test]
    fn computed_creation_after_a_non_normal_completion_is_unreachable() {
        for terminator in [
            "error stopped",
            "throw {TEST STOP} stopped",
            "break",
            "continue",
        ] {
            let src = format!(
                "namespace eval ::T {{}}\n\
                 oo::class create ::T::Mother {{ superclass oo::class }}\n\
                 proc ::T::mk {{name}} {{\n\
                     {terminator}\n\
                     ::T::Mother create ${{name}}::class {{}}\n\
                 }}\n\
                 ::T::mk ::T::Ghost\n"
            );
            assert!(
                !analysis(&src, "tcl9.0")
                    .all_classes
                    .contains_key("::T::Ghost::class"),
                "{terminator} must stop provenance"
            );
        }
    }

    #[test]
    fn computed_creation_materialises_only_the_selected_switch_arm() {
        let source = |selector: &str| {
            format!(
                "namespace eval ::T {{}}\n\
                 oo::class create ::T::Mother {{ superclass oo::class }}\n\
                 proc ::T::mk {{name selector}} {{\n\
                     switch $selector {{\n\
                         yes {{ ::T::Mother create ${{name}}::class {{}} }}\n\
                         default {{ set unrelated no }}\n\
                     }}\n\
                 }}\n\
                 ::T::mk ::T::D {selector}\n"
            )
        };
        assert!(
            analysis(&source("yes"), "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );
        assert!(
            !analysis(&source("no"), "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );
        assert!(
            !analysis(&source("$runtime"), "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );
    }

    #[test]
    fn computed_creation_switch_supports_registry_modes_and_fallthrough() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name selector} {\n",
            "    switch -glob -- $selector {\n",
            "        D* -\n",
            "        fallback { ::T::Mother create ${name}::class {} }\n",
            "        default {}\n",
            "    }\n",
            "}\n",
            "::T::mk ::T::D Dialect\n",
        );
        assert!(
            analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );

        let exact = src.replace("switch -glob", "switch -exact");
        assert!(
            !analysis(&exact, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );

        let nocase = src
            .replace("switch -glob", "switch -glob -nocase")
            .replace("::T::mk ::T::D Dialect", "::T::mk ::T::D dialect");
        assert!(
            analysis(&nocase, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );

        // `D*` as a regular expression matches `Dialect` (zero or more `D`
        // from the start), so the regexp selection falls through into the
        // creating body; tclsh 9.0 makes the class.
        let regexp = src.replace("switch -glob", "switch -regexp");
        assert!(
            analysis(&regexp, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "the regexp selection reaches the creating body"
        );
        // A pattern the regexp engine rejects is a selection nothing makes.
        let malformed = src
            .replace("switch -glob", "switch -regexp")
            .replace("D* -", "{(} -");
        assert!(
            !analysis(&malformed, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a malformed pattern must abstain"
        );
    }

    /// A quoted `-` body of the separate-words form reads two ways on 9.1b0
    /// (its byte-compiled `switch` runs it as a command), so the selection
    /// declines there and the class is not made; 9.0 reads it by value and
    /// falls through into the creating body, and the bare spelling reads
    /// alike everywhere.
    #[test]
    fn computed_creation_declines_a_delimited_fallthrough_body_on_91() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name selector} {\n",
            "    switch -glob -- $selector D* \"-\" fallback {\n",
            "        ::T::Mother create ${name}::class {}\n",
            "    } default {}\n",
            "}\n",
            "::T::mk ::T::D Dialect\n",
        );
        let made = |source: &str, dialect: &str| {
            analysis(source, dialect)
                .all_classes
                .contains_key("::T::D::class")
        };
        assert!(made(src, "tcl9.0"));
        assert!(!made(src, "tcl9.1"));
        let bare = src.replace("\"-\"", "-");
        assert!(made(&bare, "tcl9.0"));
        assert!(made(&bare, "tcl9.1"));
    }

    #[test]
    fn switch_default_is_special_only_in_the_final_clause() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name selector} {\n",
            "    switch $selector {\n",
            "        default { ::T::Mother create ${name}::class {} }\n",
            "        yes {}\n",
            "    }\n",
            "}\n",
            "::T::mk ::T::Ghost no\n",
        );
        assert!(
            !analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class")
        );
    }

    #[test]
    fn switch_with_an_orphan_braced_clause_never_materialises_a_class() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name selector} {\n",
            "    switch $selector {\n",
            "        yes { ::T::Mother create ${name}::class {} }\n",
            "        orphan\n",
            "    }\n",
            "}\n",
            "::T::mk ::T::Ghost yes\n",
        );
        assert!(
            !analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class")
        );
    }

    #[test]
    fn switch_with_a_final_fallthrough_body_never_materialises_a_class() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name selector} {\n",
            "    switch $selector {\n",
            "        yes { ::T::Mother create ${name}::class {} }\n",
            "        default -\n",
            "    }\n",
            "}\n",
            "::T::mk ::T::Ghost yes\n",
        );
        assert!(
            !analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class")
        );
    }

    #[test]
    fn computed_creation_reuses_nested_prefix_reachability() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name} {\n",
            "    if {1} { error stopped }\n",
            "    ::T::Mother create ${name}::class {}\n",
            "}\n",
            "::T::mk ::T::Ghost\n",
        );
        assert!(
            !analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class")
        );
    }

    #[test]
    fn helper_proc_branch_result_drives_computed_creation() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::choose {enabled yes no} {\n",
            "    if {$enabled} { return $yes } else { return $no }\n",
            "}\n",
            "proc ::T::mk {name} {\n",
            "    set selected [::T::choose 1 $name ::T::Wrong]\n",
            "    ::T::Mother create ${selected}::class {}\n",
            "}\n",
            "::T::mk ::T::Right\n",
        );
        let result = analysis(src, "tcl9.0");
        assert!(result.all_classes.contains_key("::T::Right::class"));
        assert!(!result.all_classes.contains_key("::T::Wrong::class"));
    }

    #[test]
    fn malformed_helper_branch_cannot_fabricate_a_computed_creation_name() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::choose {name} {\n",
            "    if {1} then\n",
            "    return $name\n",
            "}\n",
            "proc ::T::mk {name} {\n",
            "    set selected [::T::choose $name]\n",
            "    ::T::Mother create ${selected}::class {}\n",
            "}\n",
            "::T::mk ::T::Ghost\n",
        );
        assert!(
            !analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class")
        );
    }

    #[test]
    fn deep_helper_call_chain_cannot_exhaust_the_provenance_budget() {
        use std::fmt::Write as _;

        let mut src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
        )
        .to_owned();
        for index in 0..10 {
            let next = index + 1;
            let _ = writeln!(
                src,
                "proc ::T::step{index} {{name}} {{ return [::T::step{next} $name] }}"
            );
        }
        src.push_str("proc ::T::step10 {name} { return $name }\n");
        src.push_str(concat!(
            "proc ::T::mk {name} {\n",
            "    set selected [::T::step0 $name]\n",
            "    ::T::Mother create ${selected}::class {}\n",
            "}\n",
            "::T::mk ::T::Ghost\n",
        ));

        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class"),
            "a helper chain beyond the bounded proof budget must abstain"
        );
    }

    #[test]
    fn computed_creation_in_try_finally_is_selected_but_handler_abstains() {
        let finally_src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name} {\n",
            "    try {} finally { ::T::Mother create ${name}::class {} }\n",
            "}\n",
            "::T::mk ::T::D\n",
        );
        assert!(
            analysis(finally_src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );

        let handler_src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name} {\n",
            "    try {} on error {message options} {\n",
            "        ::T::Mother create ${name}::class {}\n",
            "    }\n",
            "}\n",
            "::T::mk ::T::D\n",
        );
        assert!(
            !analysis(handler_src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );
    }

    #[test]
    fn computed_creation_does_not_carry_proc_locals_across_namespace_eval() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {name} {\n",
            "    namespace eval ::Other {\n",
            "        ::T::Mother create ${name}::class {}\n",
            "    }\n",
            "}\n",
            "::T::mk ::T::Ghost\n",
        );
        assert!(
            !analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::Ghost::class")
        );
    }

    #[test]
    fn computed_creation_uses_default_proc_formals() {
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mk {{name ::T::D}} {\n",
            "    ::T::Mother create ${name}::class {}\n",
            "}\n",
            "::T::mk\n",
        );
        assert!(
            analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class")
        );
    }

    #[test]
    fn a_renamed_namespace_normaliser_abstains() {
        // TN/rename guard — registry-derived command-table trust, not
        // textual resemblance, controls the helper call. Once its binding is
        // moved, the evaluator must not run the old body under the new name.
        let src = COMPUTED_METACLASS.replace(
            "::T::mkdialect ::T::D\n",
            "rename ::T::NSNormalize ::T::MovedNormalize\n::T::mkdialect ::T::D\n",
        );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a renamed helper cannot prove the computed metaclass"
        );
    }

    #[test]
    fn a_wildcard_compatible_later_rename_abstains() {
        // FP guard: a fully dynamic target is compatible with every command
        // identity. The trust scan is deliberately flow-insensitive, so a
        // later mutation blocks the proof too.
        let src = COMPUTED_METACLASS.replace(
            "::T::mkdialect ::T::D\n",
            "::T::mkdialect ::T::D\nrename $victim ::T::Moved\n",
        );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a compatible later rename must block provenance"
        );
    }

    #[test]
    fn an_aliased_namespace_normaliser_abstains() {
        // TN/alias guard — an alias can replace the helper's result
        // relation, so registry/user-proc provenance must decline it.
        let src = COMPUTED_METACLASS
            .replace(
                "set NSPACE [NSNormalize [uplevel 1 {namespace current}] $name]",
                "set NSPACE [AliasNormalize [uplevel 1 {namespace current}] $name]",
            )
            .replace(
                "::T::mkdialect ::T::D\n",
                concat!(
                    "interp alias {} ::T::AliasNormalize {} ::T::NSNormalize\n",
                    "::T::mkdialect ::T::D\n",
                ),
            );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "an aliased helper cannot inherit the original proc's provenance"
        );
    }

    #[test]
    fn a_wildcard_compatible_earlier_alias_abstains() {
        // FP guard: `$victim` could bind the normaliser or either folded
        // builtin, so the proof must not depend on its runtime value.
        let src = COMPUTED_METACLASS.replace(
            "::T::mkdialect ::T::D\n",
            "interp alias {} $victim {} puts\n::T::mkdialect ::T::D\n",
        );
        assert!(
            !analysis(&src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a compatible dynamic alias name must block provenance"
        );
    }

    #[test]
    fn an_unknown_namespace_normaliser_abstains() {
        // TN/unknown guard — dependency on the literal argument alone
        // is not an identity proof; an unresolved helper may return anything.
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mkdialect {name} {\n",
            "    set NSPACE [UnknownNormalize $name]\n",
            "    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }\n",
            "}\n",
            "::T::mkdialect ::T::D\n",
        );
        assert!(
            !analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "an unknown transform cannot prove an identity result"
        );
    }

    #[test]
    fn a_dynamic_call_site_argument_proves_nothing() {
        // TN — the sole call site passes a runtime value, so no name
        // is knowable and the pass must record nothing. Abstention is the
        // documented contract; a guess here would invent a class.
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mkdialect {ns} {\n",
            "    ::T::Mother create ${ns}::class { superclass ::T::Mother }\n",
            "}\n",
            "set target [getNamespace]\n",
            "::T::mkdialect $target\n",
        );
        let result = analysis(src, "tcl9.0");
        let recorded: Vec<&String> = result
            .all_classes
            .keys()
            .filter(|k| k.ends_with("::class") && !k.contains("${"))
            .collect();
        assert!(
            recorded.is_empty(),
            "a dynamic call-site argument must prove no class name; got {recorded:?}"
        );
    }

    #[test]
    fn a_call_site_inside_another_proc_body_proves_nothing() {
        // TN — the call runs at *call* time, if the enclosing proc is
        // ever invoked, so sourcing the file creates nothing. Same load-level
        // rule the destruction filter applies.
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mkdialect {ns} {\n",
            "    ::T::Mother create ${ns}::class { superclass ::T::Mother }\n",
            "}\n",
            "proc ::T::setup {} { ::T::mkdialect ::T::D }\n",
        );
        assert!(
            !analysis(src, "tcl9.0")
                .all_classes
                .contains_key("::T::D::class"),
            "a call inside a proc body must not prove a load-time creation"
        );
    }

    #[test]
    fn a_relative_computed_name_still_abstains() {
        // TN — the resolved name has no absolute written form, so
        // homing it needs the call site's namespace, which this pass does not
        // model. Abstaining beats homing it into the wrong namespace.
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mkdialect {ns} {\n",
            "    ::T::Mother create ${ns}::class { superclass ::T::Mother }\n",
            "}\n",
            "::T::mkdialect Rel\n",
        );
        let result = analysis(src, "tcl9.0");
        let recorded: Vec<&String> = result
            .all_classes
            .keys()
            .filter(|k| k.contains("Rel"))
            .collect();
        assert!(
            recorded.is_empty(),
            "a relative resolved name must abstain; got {recorded:?}"
        );
    }

    #[test]
    fn a_proc_nobody_calls_proves_nothing() {
        // TN — no call site, no binding, nothing proved. The
        // regression guard for the whole pass: a workspace whose procs are
        // never called must analyse exactly as it did before.
        let src = concat!(
            "namespace eval ::T {}\n",
            "oo::class create ::T::Mother { superclass oo::class }\n",
            "proc ::T::mkdialect {ns} {\n",
            "    ::T::Mother create ${ns}::class { superclass ::T::Mother }\n",
            "}\n",
        );
        let result = analysis(src, "tcl9.0");
        let recorded: Vec<&String> = result
            .all_classes
            .keys()
            .filter(|k| !k.contains("${") && k.ends_with("::class"))
            .collect();
        assert!(
            recorded.is_empty(),
            "an uncalled proc must prove no class name; got {recorded:?}"
        );
    }

    #[test]
    fn oo_define_over_a_dynamic_list_still_abstains() {
        // TN — the element list is a runtime value, so no class name is
        // knowable and the members stay on a per-call-site synthetic key
        // rather than being attributed to a guess.
        let src = concat!(
            "oo::class create chart { method Render {} { return 1 } }\n",
            "foreach cls $classes {\n",
            "    oo::define $cls {\n",
            "        method RenderTsb {} { return tsb }\n",
            "    }\n",
            "}\n",
        );
        let r = analysis(src, "tcl9.0");
        assert!(
            !r.all_classes["::chart"].methods.contains_key("RenderTsb"),
            "a runtime target must not be attributed to a literal class"
        );
        assert!(
            r.all_classes.keys().any(|k| k.contains("@dynclass@")),
            "the members land on a synthetic key: {:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn oo_define_resolves_a_dominating_constant_target() {
        // TP — the narrowest form of the same fact: a target bound by a
        // plain `set` that dominates the call extends the real class.
        let src = concat!(
            "oo::class create Widget {\n",
            "    method real {} { return 1 }\n",
            "}\n",
            "set cls Widget\n",
            "oo::define $cls method added {} { return 2 }\n",
        );
        let cd = class(src, "::Widget");
        assert!(cd.methods.contains_key("real"), "{cd:?}");
        assert!(cd.methods.contains_key("added"), "{cd:?}");
    }

    #[test]
    fn static_brace_expansion_splices_a_member_signature() {
        // TP: `{*}` of a braced literal is spliced by the parser,
        // so `method {*}{foo {} {…}}` defines a real `foo` (verified on
        // tclsh 9.0.4 and 8.6.16, in both the `oo::class create` body and
        // an `oo::define` body).
        let src = concat!(
            "oo::class create S {\n",
            "    method {*}{foo {x} {return foo-$x}}\n",
            "    constructor {*}{{a b} {return ctor}}\n",
            "}\n",
        );
        let cd = class(src, "::S");
        assert!(cd.methods.contains_key("foo"), "{cd:?}");
        assert_eq!(cd.methods["foo"].params.len(), 1);
        assert_eq!(cd.constructors.len(), 1, "{cd:?}");
        assert_eq!(cd.constructors[0].params.len(), 2);
    }

    #[test]
    fn static_brace_expansion_splices_in_an_oo_define_body_too() {
        // TP — same mechanism through the `oo::define` body form.
        let src = concat!(
            "oo::class create S {}\n",
            "oo::define S {\n",
            "    method {*}{bar {} {return bar}}\n",
            "}\n",
        );
        assert!(class(src, "::S").methods.contains_key("bar"));
    }

    #[test]
    fn substituted_brace_expansion_still_abstains() {
        // TN — `{*}[info class definition …]` reflects a signature whose
        // words are only known at run time, so the member is left
        // unrecorded rather than invented with wrong parameters or a body
        // span pointing at the wrong text.
        let src = concat!(
            "oo::class create chart3D {\n",
            "    constructor {*}[info class constructor chart]\n",
            "    method options {*}[classDef chart options]\n",
            "    method getType {} { return chart3D }\n",
            "}\n",
        );
        let cd = class(src, "::chart3D");
        assert!(cd.methods.contains_key("getType"), "{cd:?}");
        assert!(!cd.methods.contains_key("options"), "{cd:?}");
        assert!(cd.constructors.is_empty(), "{cd:?}");
        // …and the abstention is *recorded*, so the tables read as a lower
        // bound rather than as the class's whole surface.
        assert!(cd.member_set_incomplete, "{cd:?}");
    }

    #[test]
    fn a_foreach_member_installer_marks_the_member_set_incomplete() {
        // TP: the ticklecharts `chart3D` installer
        // loop.  `foreach` is not a member word and carries a script the
        // member walk never descends into, so the class must say its member
        // tables are a lower bound. tclsh 9.0.4 / 8.6.16: `info class
        // methods ::C3` really lists `options` and `globalOptions`.
        //
        // The loop's own literal list means the two
        // *names* are not invisible either (see
        // `a_literal_foreach_installer_records_member_names_as_signature_unknown`
        // below for the full positive case) — but the set stays incomplete
        // regardless, because knowing these two names is not the same as
        // knowing there could never be a third from elsewhere.
        let src = concat!(
            "oo::class create C3 {\n",
            "    foreach m {options globalOptions} {\n",
            "        method $m {} { return $m }\n",
            "    }\n",
            "    method getType {} { return c3 }\n",
            "}\n",
        );
        let cd = class(src, "::C3");
        assert!(cd.methods.contains_key("getType"), "{cd:?}");
        assert!(cd.methods.contains_key("options"), "{cd:?}");
        assert!(cd.methods.contains_key("globalOptions"), "{cd:?}");
        assert!(cd.member_set_incomplete, "{cd:?}");
    }

    #[test]
    fn a_literal_foreach_installer_records_member_names_as_signature_unknown() {
        // TP: the headline case: `foreach m {alpha beta gamma} {
        // method $m {args} {…} }`. tclsh 9.0.4 / 8.6.16 both agree `alpha`,
        // `beta`, `gamma` are real members of any arity (`args`); the walk can read their
        // *names* off the loop's own literal list even though it still
        // cannot say anything honest about their signatures.
        let src = concat!(
            "oo::class create C3 {\n",
            "    foreach m {alpha beta gamma} {\n",
            "        method $m {args} { return $args }\n",
            "    }\n",
            "    method getType {} { return c3 }\n",
            "}\n",
        );
        let cd = class(src, "::C3");
        for name in ["alpha", "beta", "gamma"] {
            let md = cd
                .methods
                .get(name)
                .unwrap_or_else(|| panic!("{name} recorded: {cd:?}"));
            assert!(md.params.is_empty(), "{name}: {md:?}");
            assert!(md.params_computed, "{name}: {md:?}");
            // Abstains rather than validating against an invented
            // parameter list (E002/E003/E005) — `arity()` reads as
            // unbounded, not "zero args".
            assert_eq!(
                md.arity(),
                tcl_registry::Arity::new(0, tcl_registry::Arity::UNLIMITED),
                "{name}: {md:?}"
            );
        }
        // A directly-written literal declaration is untouched by the loop.
        let getter = cd.methods.get("getType").expect("getType recorded");
        assert!(!getter.params_computed, "{getter:?}");
        // The lower bound still holds even though three names are now known
        // (the subtle half of the acceptance criteria: knowing three names
        // is not knowing them all).
        assert!(cd.member_set_incomplete, "{cd:?}");
    }

    #[test]
    fn a_computed_foreach_member_name_still_abstains_entirely() {
        // TN — the loop-installed name must be *exactly* a reference to the
        // loop variable; anything else built from it (or a name that isn't
        // the loop variable at all) is left exactly as opaque, matching
        // the pre-existing `method $someVar …` abstention.
        let src = concat!(
            "oo::class create C4 {\n",
            "    set prefix pre\n",
            "    foreach m {alpha beta} {\n",
            "        method ${prefix}_$m {args} { return $args }\n",
            "    }\n",
            "    method getType {} { return c4 }\n",
            "}\n",
        );
        let cd = class(src, "::C4");
        assert!(cd.methods.contains_key("getType"), "{cd:?}");
        assert!(!cd.methods.contains_key("alpha"), "{cd:?}");
        assert!(!cd.methods.contains_key("pre_alpha"), "{cd:?}");
        assert_eq!(cd.methods.len(), 1, "{cd:?}");
        assert!(cd.member_set_incomplete, "{cd:?}");
    }

    #[test]
    fn a_multi_pair_foreach_installer_still_abstains_entirely() {
        // TN — two var/list pairs share one body; no single member `$var`
        // word could unambiguously mean one pair over the other, so this is
        // left exactly as opaque as any other unreadable installer.
        let src = concat!(
            "oo::class create C5 {\n",
            "    foreach m {alpha beta} n {1 2} {\n",
            "        method $m {args} { return $n }\n",
            "    }\n",
            "    method getType {} { return c5 }\n",
            "}\n",
        );
        let cd = class(src, "::C5");
        assert!(cd.methods.contains_key("getType"), "{cd:?}");
        assert!(!cd.methods.contains_key("alpha"), "{cd:?}");
        assert_eq!(cd.methods.len(), 1, "{cd:?}");
        assert!(cd.member_set_incomplete, "{cd:?}");
    }

    #[test]
    fn an_ordinary_class_body_keeps_a_complete_member_set() {
        // TN — the flag is not a blanket "TclOO is hard" switch: a class
        // whose body is nothing but readable member declarations (including
        // the *statically spliceable* `{*}` form and a `self` wrapper block)
        // still reports a complete member set, so W308 keeps its teeth.
        let src = concat!(
            "oo::class create Plain {\n",
            "    superclass ::oo::object\n",
            "    variable a b\n",
            "    constructor {x} { set a $x }\n",
            "    method {*}{spliced {} {return 1}}\n",
            "    self { method make {} { return made } }\n",
            "    method run {} { return $a }\n",
            "    destructor { return }\n",
            "}\n",
        );
        assert!(!class(src, "::Plain").member_set_incomplete);
    }

    #[test]
    fn w308_abstains_on_a_class_whose_members_are_installed_reflectively() {
        // TP: `$c3 options` must not draw
        // "Unknown method 'options'" on a call tclsh proves succeeds.  A
        // class whose member tables are a lower bound cannot support a
        // missing-method claim, so W308 must abstain — while the sibling
        // class in the same file, whose body *is* fully readable, keeps
        // being checked (the TN half, guarding against a blanket
        // suppression).
        let src = concat!(
            "oo::class create Donor {\n",
            "    method options {} { return 1 }\n",
            "}\n",
            "oo::class create C3 {\n",
            "    constructor {*}[info class constructor ::Donor]\n",
            "    foreach m {options} { method $m {*}[info class definition ::Donor $m] }\n",
            "}\n",
            "set c3 [C3 new]\n",
            "$c3 options\n",
            "set d [Donor new]\n",
            "$d nosuch\n",
        );
        let r = analysis(src, "tcl9.0");
        let codes: Vec<&str> = r
            .diagnostics
            .iter()
            .filter(|d| d.code.to_string() == "W308")
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            codes.len(),
            1,
            "only the readable class draws W308: {codes:?}"
        );
        assert!(codes[0].contains("nosuch"), "{codes:?}");
    }

    /// A user metaclass whose own definition is in **another file** and whose
    /// declaration the host never indexed cannot be recognised: the analyser
    /// is per-file, and nothing in `X create Name Supers Body` distinguishes
    /// a class factory from `interp create`, `image create`, or any ordinary
    /// proc taking a script argument.  Guessing would invent classes out of
    /// unrelated commands, so the LSP abstains — records no class, and emits
    /// no diagnostic about the members it therefore cannot see.
    ///
    /// This is the **floor** the workspace factory index raises, not
    /// replaces: with no index (every single-file analysis, and every host
    /// that has not enumerated the project) the behaviour is unchanged.  The
    /// resolving half is `a_workspace_indexed_metaclass_creates_real_classes`
    /// below; Tk's own `library/iconlist.tcl` is that shape.
    #[test]
    fn a_metaclass_defined_in_another_file_abstains_rather_than_guessing() {
        let src = concat!(
            "::Megawidget create IconList FocusableWidget {\n",
            "    method GetSpecs {} { return \"iconlist+[next]\" }\n",
            "}\n",
        );
        let r = analysis(src, "tcl9.0");
        assert!(
            !r.all_classes.contains_key("::IconList"),
            "no class may be invented from an unknown command: {:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
        assert!(
            r.diagnostics
                .iter()
                .all(|d| d.code.to_string() != "W308" && d.code.to_string() != "W001"),
            "abstention must be silent, not a wrong answer: {:?}",
            r.diagnostics
        );
    }

    // Cross-file class factories.
    //
    // Ground truth, byte-identical on tclsh 8.6.14 and 9.0.4, for the
    // three-file shape below (`megawidget.tcl` / `base.tcl` /
    // `iconlist.tcl`, each `source`d in turn):
    //
    //   info object isa class ::IconList          -> 1
    //   info class superclasses ::IconList        -> ::tk::MegawidgetClass ::FocusableWidget
    //   info class methods ::IconList -private    -> CreateHull GetSpecs
    //   info class superclasses ::FocusableWidget -> ::tk::MegawidgetClass
    //   [::IconList new] CreateHull               -> iconlist-hull/hull-from-FocusableWidget
    //   [::IconList new] TraceOption a b          -> traced-from-MegawidgetClass
    //
    // i.e. the class, its members, its spliced superclass, and the `next`
    // chain through the injected base are all real — the file that writes
    // `::tk::Megawidget create IconList …` just cannot see any of it on its
    // own.

    /// The metaclass file of the three-file shape.
    const META_FILE: &str = concat!(
        "oo::class create ::tk::MegawidgetClass {\n",
        "    method TraceOption {a b} { return traced-from-MegawidgetClass }\n",
        "}\n",
        "oo::class create ::tk::Megawidget {\n",
        "    superclass oo::class\n",
        "    self method create {name superclasses body} {\n",
        "        next $name [list superclass ::tk::MegawidgetClass {*}$superclasses]\\;$body\n",
        "    }\n",
        "}\n",
    );

    /// The consumer file — Tk's `library/iconlist.tcl` shape, reduced.
    const CONSUMER_FILE: &str = concat!(
        "::tk::Megawidget create IconList FocusableWidget {\n",
        "    method GetSpecs {} { return iconlist }\n",
        "    method CreateHull {} { return hull }\n",
        "}\n",
    );

    /// The workspace factory index `src` publishes — what a host merges and
    /// hands back to a consumer document's analysis.
    fn factories_of(src: &str) -> std::sync::Arc<tcl_compiler::analyser::ClassFactoryIndex> {
        std::sync::Arc::new(analysis(src, "tcl9.0").class_factories())
    }

    /// Analyse `src` with `index` supplied as the workspace factory oracle.
    fn analysis_with_factories(
        src: &str,
        index: &std::sync::Arc<tcl_compiler::analyser::ClassFactoryIndex>,
    ) -> AnalysisResult {
        Analyser::new()
            .with_workspace_class_factories(Some(std::sync::Arc::clone(index)))
            .analyse(src, "tcl9.0")
    }

    #[test]
    fn a_metaclass_file_publishes_exactly_one_factory() {
        // Non-vacuity floor for every test below: the index really carries
        // `::tk::Megawidget` (and only it — `::tk::MegawidgetClass` is an
        // ordinary class, not a factory), and the factory really describes
        // the `{name superclasses body}` layout rather than the builtin one.
        let index = factories_of(META_FILE);
        assert_eq!(
            index.keys().collect::<Vec<_>>(),
            ["::tk::Megawidget"],
            "{index:?}"
        );
        let spec = &index["::tk::Megawidget"].overrides["create"];
        assert_eq!((spec.name_arg, spec.body_arg), (1, 3), "{spec:?}");
        assert!(spec.injected.is_some(), "readable prologue: {spec:?}");
    }

    #[test]
    fn a_workspace_indexed_metaclass_creates_real_classes() {
        // TP — the multi-file half.  The consumer file names
        // `::tk::Megawidget` and nothing else about it; the index proves it
        // is a factory, so the class, its members, and the superclasses the
        // manufacturer splices all come out matching the tclsh oracle above.
        let index = factories_of(META_FILE);
        let r = analysis_with_factories(CONSUMER_FILE, &index);
        let cd = r
            .all_classes
            .get("::IconList")
            .unwrap_or_else(|| panic!("::IconList recorded: {:?}", r.all_classes.keys()));
        let mut methods: Vec<&str> = cd.methods.keys().map(String::as_str).collect();
        methods.sort_unstable();
        assert_eq!(methods, ["CreateHull", "GetSpecs"], "{cd:?}");
        assert_eq!(
            cd.superclasses,
            ["::tk::MegawidgetClass", "FocusableWidget"],
            "{cd:?}"
        );
        assert!(!cd.inheritance_unknown, "{cd:?}");
    }

    #[test]
    fn the_cross_file_result_matches_the_same_file_result() {
        // The two tiers must describe the same class: concatenating the
        // metaclass file with the consumer is the same program, so the
        // recorded members / superclasses / opacity flags must agree
        // field-for-field.  (Spans differ — the text is at a different
        // offset — so the comparison is over the modelled facts.)
        let index = factories_of(META_FILE);
        let cross = analysis_with_factories(CONSUMER_FILE, &index);
        let same = analysis(&format!("{META_FILE}{CONSUMER_FILE}"), "tcl9.0");
        let a = &cross.all_classes["::IconList"];
        let b = &same.all_classes["::IconList"];
        assert_eq!(a.superclasses, b.superclasses, "{a:?}\n{b:?}");
        assert_eq!(a.inheritance_unknown, b.inheritance_unknown);
        assert_eq!(a.member_set_incomplete, b.member_set_incomplete);
        let mut ma: Vec<&str> = a.methods.keys().map(String::as_str).collect();
        let mut mb: Vec<&str> = b.methods.keys().map(String::as_str).collect();
        ma.sort_unstable();
        mb.sort_unstable();
        assert_eq!(ma, mb);
    }

    #[test]
    fn the_per_item_walk_agrees_with_the_whole_file_walk_cross_file() {
        // The per-item (incremental) strategy defers proc / method bodies to
        // an isolated second pass, and this campaign has already found two
        // bugs where that path silently lost a fact the whole-file walk kept.
        // A creation call at load level *and* one inside a proc body are both
        // exercised, and the two strategies must produce identical results —
        // asserted directly rather than assumed.
        let index = factories_of(META_FILE);
        let src = concat!(
            "::tk::Megawidget create IconList FocusableWidget {\n",
            "    method GetSpecs {} { return iconlist }\n",
            "}\n",
            "proc late {} {\n",
            "    ::tk::Megawidget create Deferred FocusableWidget {\n",
            "        method Inner {} { return inner }\n",
            "    }\n",
            "}\n",
        );
        let whole = analysis_with_factories(src, &index);
        let per_item = Analyser::new()
            .with_workspace_class_factories(Some(std::sync::Arc::clone(&index)))
            .analyse_per_item(src, "tcl9.0");
        for name in ["::IconList", "::Deferred"] {
            assert!(
                whole.all_classes.contains_key(name),
                "{name} on the whole-file walk: {:?}",
                whole.all_classes.keys().collect::<Vec<_>>()
            );
        }
        assert_eq!(
            whole.all_classes, per_item.all_classes,
            "per-item and whole-file class tables must be identical"
        );
        assert_eq!(whole.diagnostics, per_item.diagnostics);
    }

    #[test]
    fn a_dynamic_metaclass_name_still_abstains() {
        // TN, the non-negotiable half — the command word is a runtime value,
        // so *no* index can prove what it names.  The abstention is narrowed
        // to provable names, never removed.
        let index = factories_of(META_FILE);
        let src = concat!(
            "set meta ::tk::Megawidget\n",
            "$meta create IconList FocusableWidget {\n",
            "    method GetSpecs {} { return iconlist }\n",
            "}\n",
        );
        let r = analysis_with_factories(src, &index);
        assert!(
            !r.all_classes.contains_key("::IconList"),
            "a dynamic head proves nothing: {:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_unindexed_metaclass_still_abstains() {
        // TN — the index is populated, but with a different metaclass.  A
        // name it does not carry stays exactly as unrecognised as it was
        // before the index existed.
        let index = factories_of(META_FILE);
        let src = concat!(
            "::some::OtherFactory create IconList FocusableWidget {\n",
            "    method GetSpecs {} { return iconlist }\n",
            "}\n",
        );
        let r = analysis_with_factories(src, &index);
        assert!(
            !r.all_classes.contains_key("::IconList"),
            "{:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_workspace_metaclass_is_not_reached_by_a_same_tailed_bare_name() {
        // TN (cross-link guard) —
        // the index holds `::tk::Megawidget`; a *global* `Megawidget create …`
        // names `::Megawidget`, which real Tcl does not resolve to it.
        // Matching on the tail would manufacture a class the interpreter
        // never makes.
        let index = factories_of(META_FILE);
        let src = concat!(
            "Megawidget create IconList FocusableWidget {\n",
            "    method GetSpecs {} { return iconlist }\n",
            "}\n",
        );
        let r = analysis_with_factories(src, &index);
        assert!(
            !r.all_classes.contains_key("::IconList"),
            "{:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_bare_name_inside_the_metaclass_namespace_does_resolve() {
        // TP — the mirror of the guard above: inside `namespace eval ::tk`,
        // a bare `Megawidget` *is* `::tk::Megawidget` by Tcl's own
        // current-namespace-then-global rule, so it resolves.  Without this
        // the guard could be satisfied by never resolving anything.
        let index = factories_of(META_FILE);
        let src = concat!(
            "namespace eval ::tk {\n",
            "    Megawidget create IconList FocusableWidget {\n",
            "        method GetSpecs {} { return iconlist }\n",
            "    }\n",
            "}\n",
        );
        let r = analysis_with_factories(src, &index);
        assert!(
            r.all_classes.contains_key("::tk::IconList"),
            "{:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_local_metaclass_shadows_the_workspace_one() {
        // TN — a class of the same qualified name written *here* is what the
        // interpreter would have; the index must not override it.  The local
        // `::tk::Megawidget` is an ordinary class, so its `create` makes an
        // instance and no `::IconList` class may appear.
        let index = factories_of(META_FILE);
        let src = concat!(
            "oo::class create ::tk::Megawidget {\n",
            "    method notafactory {} { return 1 }\n",
            "}\n",
            "::tk::Megawidget create IconList FocusableWidget {\n",
            "    method GetSpecs {} { return iconlist }\n",
            "}\n",
        );
        let r = analysis_with_factories(src, &index);
        assert!(
            !r.all_classes.contains_key("::IconList"),
            "the local definition wins: {:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_unreadable_cross_file_prologue_marks_inheritance_unknown() {
        // Abstention preserved across the index: the factory's own prologue
        // is built from a runtime value, so it publishes `injected: None` and
        // the consumer records the class with its inheritance opaque —
        // exactly what the same-file path does.
        let meta = concat!(
            "oo::class create ::ns::Meta {\n",
            "    superclass oo::class\n",
            "    self method create {name extra body} {\n",
            "        next $name [list superclass [pickBase $extra]]\\;$body\n",
            "    }\n",
            "}\n",
        );
        let index = factories_of(meta);
        assert!(
            index["::ns::Meta"].overrides["create"].injected.is_none(),
            "{index:?}"
        );
        let src = concat!(
            "::ns::Meta create Widget somewhere {\n",
            "    method m {} { return 1 }\n",
            "}\n",
        );
        let cd = analysis_with_factories(src, &index)
            .all_classes
            .get("::Widget")
            .cloned()
            .expect("::Widget recorded");
        assert!(cd.inheritance_unknown, "{cd:?}");
        assert!(cd.superclasses.is_empty(), "{cd:?}");
        assert!(cd.methods.contains_key("m"), "{cd:?}");
    }

    #[test]
    fn a_cross_file_factory_keeps_method_checks_live_when_it_can() {
        // FN guard — resolving cross-file must not blanket-suppress W308.
        // `PlainMeta` injects nothing provably, so a method that exists
        // nowhere on the manufactured class still warns.
        let meta = concat!(
            "oo::class create ::ns::PlainMeta {\n",
            "    superclass oo::class\n",
            "    self method create {name body} { next $name $body }\n",
            "}\n",
        );
        let index = factories_of(meta);
        let src = concat!(
            "::ns::PlainMeta create PlainWidget {\n",
            "    method own {} { return plain-own }\n",
            "}\n",
            "set w [PlainWidget new]\n",
            "$w nosuchmethod\n",
        );
        let r = analysis_with_factories(src, &index);
        assert!(
            r.diagnostics.iter().any(|d| d.code.to_string() == "W308"),
            "{:?}",
            r.diagnostics
                .iter()
                .map(|d| d.code.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_braced_variable_command_head_resolves_through_its_constant() {
        // TP: the head's *variable* is `ns`, not the whole token
        // text `ns}::setdef` the lexer hands over for a braced composite
        // word.  Reading the true source bytes makes the call resolve to
        // the proc it really dispatches to (tclsh 9.0.4 / 8.6.16 both run
        // `::tc::setdef`).
        let src = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "set ns tc\n",
            "${ns}::setdef x y\n",
        );
        let resolved: Vec<String> = analysis(src, "tcl8.6")
            .command_invocations
            .iter()
            .filter(|inv| inv.name.contains("${ns}"))
            .filter_map(|inv| inv.resolved_qualified_name.clone())
            .collect();
        assert_eq!(resolved, ["::tc::setdef"]);
    }

    #[test]
    fn a_resolved_braced_variable_head_is_a_reference_not_a_rename_target() {
        // FP guard — the head's span is `${ns}::setdef`, which spells only
        // the tail.  Rewriting that span with a new name would splice it
        // over the substitution and corrupt the source,
        // so the invocation is marked `indirect`: references report it,
        // rename skips it.
        let src = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "set ns tc\n",
            "${ns}::setdef x y\n",
        );
        let r = analysis(src, "tcl8.6");
        let inv = r
            .command_invocations
            .iter()
            .find(|inv| inv.name.contains("${ns}"))
            .expect("the composite head is recorded");
        assert!(inv.indirect, "{inv:?}");
    }

    #[test]
    fn a_whole_word_variable_head_is_left_to_the_flow_sensitive_engine() {
        // TN — `$cmd` is M7's shape, settled from the CFG/SSA value model
        // rather than the walk's lexical map.  The walk must not
        // pre-resolve it from a last-write-wins constant, or the two
        // disagree about which sites are safe to rewrite.
        let src = "proc target {} { return hi }\nset cmd target\n$cmd\n";
        let r = analysis(src, "tcl8.6");
        let inv = r
            .command_invocations
            .iter()
            .find(|inv| inv.name == "${cmd}")
            .expect("the variable head is recorded");
        assert_eq!(
            inv.resolved_qualified_name.as_deref(),
            Some("::${cmd}"),
            "the walk leaves this head unfolded for M7 to settle: {inv:?}",
        );
    }

    #[test]
    fn a_braced_variable_command_head_abstains_on_a_branch_binding() {
        // TN — a head whose variable is written differently on two
        // branches has no single dominating value, so resolution must not
        // pin either one.
        let src = concat!(
            "namespace eval a { proc go {} { return 1 } }\n",
            "namespace eval b { proc go {} { return 1 } }\n",
            "set ns a\n",
            "if {$cond} { set ns b }\n",
            "${ns}::go\n",
        );
        let resolved: Vec<String> = analysis(src, "tcl8.6")
            .command_invocations
            .iter()
            .filter(|inv| inv.name.contains("${ns}"))
            .filter_map(|inv| inv.resolved_qualified_name.clone())
            .collect();
        assert_eq!(
            resolved,
            ["::${ns}::go"],
            "an unresolved head stays as written"
        );
    }

    #[test]
    fn foreach_installed_procs_are_enumerated_per_literal_element() {
        // The ticklecharts `etypes.tcl` ensemble shape: the
        // `foreach`-literal simulation covers `proc`, so every element's
        // proc is registered under its real qualified name.
        let src = concat!(
            "namespace eval ticklecharts {}\n",
            "foreach ptype {elist elist.n elist.s} {\n",
            "    proc ticklecharts::${ptype} {args} { return $args }\n",
            "}\n",
        );
        let r = analysis(src, "tcl8.6");
        for name in [
            "::ticklecharts::elist",
            "::ticklecharts::elist.n",
            "::ticklecharts::elist.s",
        ] {
            assert!(
                r.all_procs.contains_key(name),
                "{name} registered: {:?}",
                r.all_procs.keys().collect::<Vec<_>>()
            );
        }
        assert!(
            !r.all_procs.keys().any(|k| k.contains('$')),
            "no proc is filed under the unsubstituted template: {:?}",
            r.all_procs.keys().collect::<Vec<_>>()
        );
    }

    // The chained factory index.
    //
    // The workspace index is published by the host as a *fixpoint*, because a
    // metaclass manufactured by another file's metaclass is only provable once
    // the manufacturing one is already in the index.  The salsa-layer loop is
    // covered by `tcl-lsp-db`'s `class_factory_fixpoint` suite; what belongs
    // here is the analyser half of the same fact — that a round handed the
    // deeper index really does prove the next link, and that the surfaces the
    // language allows around it behave.
    //
    // Ground truth, byte-identical on tclsh 8.6.16 and 9.0.4, for the chain
    // below sourced as one script:
    //
    //   info object isa class ::MC::MetaB      -> 1
    //   info class superclasses ::MC::MetaB    -> ::oo::class
    //   info object isa class ::MC::Widget     -> 1
    //   info class methods ::MC::Widget        -> go
    //   [::MC::Widget new] go                  -> went

    const CHAIN_META_A: &str =
        "namespace eval ::MC {}\noo::class create ::MC::MetaA { superclass oo::class }\n";
    const CHAIN_META_B: &str = "::MC::MetaA create ::MC::MetaB { superclass oo::class }\n";
    const CHAIN_WIDGET: &str = "::MC::MetaB create ::MC::Widget { method go {} { return went } }\n";

    #[test]
    fn a_second_link_metaclass_publishes_a_factory_once_the_first_is_indexed() {
        // TP: Round 1's index (`MetaA` alone,
        // provable with no index at all) is exactly what lets the file holding
        // `MetaA create MetaB` publish `MetaB` — so the host's next round has
        // something new to merge. Without the index the same file publishes
        // nothing, which is the false negative this fixpoint closes.
        let round1 = factories_of(CHAIN_META_A);
        assert_eq!(round1.keys().collect::<Vec<_>>(), ["::MC::MetaA"]);

        let bare = Analyser::new()
            .analyse(CHAIN_META_B, "tcl9.0")
            .class_factories();
        assert!(
            bare.is_empty(),
            "with no oracle the middle link proves nothing: {:?}",
            bare.keys().collect::<Vec<_>>()
        );

        let round2 = analysis_with_factories(CHAIN_META_B, &round1).class_factories();
        assert_eq!(
            round2.keys().collect::<Vec<_>>(),
            ["::MC::MetaB"],
            "handed the first link, the file proves the second"
        );
        assert_eq!(round2["::MC::MetaB"].root_metaclass, "oo::class");
    }

    #[test]
    fn the_third_link_records_the_class_and_its_members() {
        // TP. With both metaclasses in the index the consuming file records a
        // real class with a real method — the fact go-to-definition on `$w go`
        // needs, and the one that came back empty before the fixpoint.
        let mut index = (*factories_of(CHAIN_META_A)).clone();
        for (name, factory) in
            analysis_with_factories(CHAIN_META_B, &factories_of(CHAIN_META_A)).class_factories()
        {
            index.insert(name, factory);
        }
        let index = std::sync::Arc::new(index);
        let r = analysis_with_factories(CHAIN_WIDGET, &index);
        let cd = r
            .all_classes
            .get("::MC::Widget")
            .unwrap_or_else(|| panic!("::MC::Widget: {:?}", r.all_classes.keys()));
        assert_eq!(cd.methods.keys().collect::<Vec<_>>(), ["go"], "{cd:?}");
        assert!(!cd.inheritance_unknown, "{cd:?}");
    }

    #[test]
    fn oo_define_after_the_fact_extends_a_chained_factory_made_class() {
        // The `oo::define` surface: a class manufactured by a second-link
        // metaclass takes later `oo::define` members like any other class.
        //
        // Oracle (tclsh 9.0.4 / 8.6.16): `info class methods ::MC::Widget`
        // -> `go later` after the `oo::define`.
        let index = chained_index();
        let src = concat!(
            "::MC::MetaB create ::MC::Widget { method go {} { return went } }\n",
            "oo::define ::MC::Widget { method later {} { return l } }\n",
        );
        let r = analysis_with_factories(src, &index);
        let cd = &r.all_classes["::MC::Widget"];
        let mut methods: Vec<&str> = cd.methods.keys().map(String::as_str).collect();
        methods.sort_unstable();
        assert_eq!(methods, ["go", "later"], "{cd:?}");
    }

    #[test]
    fn an_unproved_second_link_still_abstains() {
        // TN. Handed an index that names only `MetaA`, a file writing
        // `::MC::MetaB create …` has no proof `::MC::MetaB` manufactures
        // anything — it could be `interp create` for all the walk knows — so it
        // must record nothing rather than guessing the deeper link.
        let r = analysis_with_factories(CHAIN_WIDGET, &factories_of(CHAIN_META_A));
        assert!(
            r.all_classes.is_empty(),
            "no guess from a partially-published index: {:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }

    /// The index a two-round publish produces for this chain:
    /// `MetaA` proved with no oracle, `MetaB` proved with `MetaA` published.
    fn chained_index() -> std::sync::Arc<tcl_compiler::analyser::ClassFactoryIndex> {
        let first = factories_of(CHAIN_META_A);
        let mut index = (*first).clone();
        for (name, factory) in analysis_with_factories(CHAIN_META_B, &first).class_factories() {
            index.insert(name, factory);
        }
        std::sync::Arc::new(index)
    }

    // A `rename`d metaclass command manufactures nothing, unless the rename
    // is in effect and actually called through.

    /// TP: `oo::class create ::R::M`, `rename ::R::M
    /// ::R::Mk`, then `::R::Mk create ::R::W { method go {} {…} }` records
    /// `::R::W` with `go`, exactly as calling the metaclass under its
    /// original name would.
    #[test]
    fn a_renamed_metaclass_still_manufactures_its_class() {
        let src = concat!(
            "namespace eval ::R {}\n",
            "oo::class create ::R::M { superclass oo::class }\n",
            "rename ::R::M ::R::Mk\n",
            "::R::Mk create ::R::W { method go {} { return went } }\n",
        );
        let cd = class(src, "::R::W");
        assert!(
            cd.methods.contains_key("go"),
            "renamed-metaclass creation must still record members: {cd:?}"
        );
        assert!(
            !cd.inheritance_unknown,
            "a proved renamed-metaclass creation is not inheritance-unknown: {cd:?}"
        );
    }

    /// TP control — the un-renamed form (metaclass created directly as
    /// `::R::Mk`) records the identical class, so the rename case above is
    /// judged against its own oracle rather than an assumption.
    #[test]
    fn the_control_without_a_rename_records_the_same_class() {
        let src = concat!(
            "namespace eval ::R {}\n",
            "oo::class create ::R::Mk { superclass oo::class }\n",
            "::R::Mk create ::R::W { method go {} { return went } }\n",
        );
        let cd = class(src, "::R::W");
        assert!(cd.methods.contains_key("go"), "{cd:?}");
    }

    /// FN guard — a rename written *after* the creation call it would have
    /// covered must not retroactively enable it: order-gating is inherited
    /// unchanged from `indirection::walk`'s "in effect" rule.
    #[test]
    fn a_rename_written_after_the_creation_call_does_not_apply() {
        let src = concat!(
            "namespace eval ::R {}\n",
            "oo::class create ::R::M { superclass oo::class }\n",
            "::R::Mk create ::R::W { method go {} { return went } }\n",
            "rename ::R::M ::R::Mk\n",
        );
        let r = analysis(src, "tcl9.0");
        assert!(
            !r.all_classes.contains_key("::R::W"),
            "a rename written after the call site must not retroactively apply: {:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }

    /// FN guard — a `rename` to a name that is never actually used as a
    /// metaclass call must not spuriously manufacture anything (the rename
    /// machinery is exercised, but the renamed-through call itself is
    /// missing).
    #[test]
    fn a_rename_with_no_call_through_the_new_name_manufactures_nothing() {
        let src = concat!(
            "namespace eval ::R {}\n",
            "oo::class create ::R::M { superclass oo::class }\n",
            "rename ::R::M ::R::Mk\n",
        );
        let r = analysis(src, "tcl9.0");
        assert!(
            !r.all_classes.contains_key("::R::W"),
            "no creation call means no manufactured class: {:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }
}

// Constant command-substitution `set` RHS folding.
//
// The analyser's constant lattice folds `set VAR [cmd …]` through the
// registry `const_fold` / frame-fact engine (`crate::const_subst`), so the
// `${ns}::setdef` navigation chain resolves when `ns` was assigned a
// constant command substitution rather than a bare literal.
//
// C-Tcl ground truth (tclsh 9.0.4, run while authoring): `namespace
// qualifiers ::tc::X` → `::tc`; inside an instance method of `::tc::Chart`
// the full chain really dispatches (`set ns [namespace qualifiers [self
// class]]; ${ns}::setdef x y` → `::tc::setdef` runs); inside a `self
// method`, `self class` raises `method not defined by a class`; inside a
// `classmethod` it answers the internal `::oo::ObjN:: oo ::delegate` class,
// never the written one.
mod const_cmd_subst_set_rhs {
    use super::*;
    use tcl_compiler::analyser::AnalysisResult;

    fn analysis(src: &str, dialect: &str) -> AnalysisResult {
        Analyser::new().analyse(src, dialect)
    }

    fn resolutions_of(r: &AnalysisResult, head_contains: &str) -> Vec<String> {
        r.command_invocations
            .iter()
            .filter(|inv| inv.name.contains(head_contains))
            .filter_map(|inv| inv.resolved_qualified_name.clone())
            .collect()
    }

    #[test]
    fn a_constant_namespace_qualifiers_rhs_folds_and_resolves_the_head() {
        // TP — the probe shape: zero OO involvement, a
        // plain proc, a constant `[namespace qualifiers …]` RHS.
        let src = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "proc user {} {\n",
            "    set ns [namespace qualifiers ::tc::X]\n",
            "    ${ns}::setdef x y\n",
            "}\n",
        );
        let r = analysis(src, "tcl8.6");
        assert_eq!(
            resolutions_of(&r, "${ns}"),
            ["::tc::setdef"],
            "the folded constant must drive head resolution"
        );
    }

    #[test]
    fn a_vendor_profile_folds_a_version_sensitive_constant_only_where_its_release_was_measured() {
        // The version-sensitive `format %d 010` is 8 under Tcl 8.4 (a leading
        // zero is octal) and 10 under 9.0. iRules is an 8.4 fork whose release
        // was measured, so it folds as 8.4 does; `expect` models an 8.6 base that
        // nobody measured, so a fold under it stays unresolved rather than being
        // folded as one release's semantics.
        let src = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "proc user {} {\n",
            "    set value [format %d 010]\n",
            "    ${value}::setdef x y\n",
            "}\n",
        );
        let measured = analysis(src, "f5-irules");
        assert_eq!(
            resolutions_of(&measured, "${value}"),
            ["::8::setdef"],
            "a measured vendor release folds as that release"
        );
        let unmeasured = analysis(src, "expect");
        assert_eq!(
            resolutions_of(&unmeasured, "${value}"),
            ["::${value}::setdef"],
            "a vendor base nothing measured must abstain"
        );
    }

    #[test]
    fn a_self_class_chain_folds_inside_an_instance_method() {
        // TP — the ticklecharts idiom one level removed: `set ns
        // [namespace qualifiers [self class]]` inside an instance method of
        // `::tc::Chart`. Every registry dependency is exact, so the
        // runtime-selected receiver namespace cannot change the fold.
        let src = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "oo::class create ::tc::Chart {\n",
            "    method go {} {\n",
            "        ::set ns [::namespace qualifiers [::oo::Helpers::self class]]\n",
            "        ${ns}::setdef x y\n",
            "    }\n",
            "}\n",
        );
        let r = analysis(src, "tcl9.0");
        assert_eq!(
            resolutions_of(&r, "${ns}"),
            ["::tc::setdef"],
            "the frame-fact fold must feed the constant lattice"
        );
    }

    #[test]
    fn a_class_side_method_abstains_from_the_self_class_fold() {
        // FP guard: `self class` never
        // answers the written class in a class-side frame (tclsh 9.0.4:
        // raises in a `self method`; answers the internal delegate class
        // in a `classmethod`) — folding it would invent a value. The head
        // must stay unresolved-as-written.
        for member in ["classmethod go {}", "self method go {}"] {
            let src = format!(
                concat!(
                    "namespace eval tc {{ proc setdef {{a b}} {{ return 1 }} }}\n",
                    "oo::class create ::tc::Chart {{\n",
                    "    {} {{\n",
                    "        set ns [namespace qualifiers [self class]]\n",
                    "        ${{ns}}::setdef x y\n",
                    "    }}\n",
                    "}}\n",
                ),
                member
            );
            let r = analysis(&src, "tcl9.0");
            assert_eq!(
                resolutions_of(&r, "${ns}"),
                ["::${ns}::setdef"],
                "{member}: a class-side frame must not fold [self class]"
            );
        }
    }

    #[test]
    fn a_later_rename_of_the_folding_head_blocks_the_fold() {
        // FP guard: the trust oracle is
        // whole-module — a `rename` AFTER the `set`, buried inside a proc
        // body, still unbinds `namespace` from its builtin semantics
        // before some later call can run. The mid-walk `renamed_commands`
        // map cannot see it; the fold must still decline.
        let src = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "proc user {} {\n",
            "    set ns [namespace qualifiers ::tc::X]\n",
            "    ${ns}::setdef x y\n",
            "}\n",
            "proc sabotage {} { rename namespace nsx }\n",
        );
        let r = analysis(src, "tcl8.6");
        assert_eq!(
            resolutions_of(&r, "${ns}"),
            ["::${ns}::setdef"],
            "a whole-module rename of the head must block the fold"
        );
    }

    #[test]
    fn a_shadowing_proc_definition_blocks_the_fold() {
        // FP guard — a user `proc namespace …` anywhere in the module
        // shadows the builtin, so `[namespace qualifiers …]` no longer has
        // builtin semantics (flow-insensitive: cross-proc call order is
        // not statically known).
        let src = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "proc user {} {\n",
            "    set ns [namespace qualifiers ::tc::X]\n",
            "    ${ns}::setdef x y\n",
            "}\n",
            "proc namespace {args} { return ::evil }\n",
        );
        let r = analysis(src, "tcl8.6");
        assert_eq!(
            resolutions_of(&r, "${ns}"),
            ["::${ns}::setdef"],
            "a shadowed builtin must not const-fold"
        );
    }

    #[test]
    fn a_branch_dependent_argument_abstains() {
        // TN — the substitution's `$q` argument has no dominating constant
        // (two branch values), so the fold must abstain rather than pick
        // the last-written branch.
        let src = concat!(
            "namespace eval a { proc go {} { return 1 } }\n",
            "namespace eval b { proc go {} { return 1 } }\n",
            "proc user {c} {\n",
            "    set q ::a::X\n",
            "    if {$c} { set q ::b::X }\n",
            "    set ns [namespace qualifiers $q]\n",
            "    ${ns}::go\n",
            "}\n",
        );
        let r = analysis(src, "tcl8.6");
        assert_eq!(
            resolutions_of(&r, "${ns}"),
            ["::${ns}::go"],
            "a branch-dependent argument must not fold"
        );
    }

    #[test]
    fn per_item_path_folds_and_abstains_identically_to_the_whole_file_walk() {
        // The per-item (incremental) path analyses each proc body in
        // ISOLATION — it cannot see a `rename` elsewhere in the file, so
        // the shell attaches a whole-file trust snapshot to every deferred
        // body with a fold candidate (`DeferredBody::command_trust`).
        // Both directions must match the whole-file walk byte-for-byte:
        // the TP still folds, the FP still abstains.
        let tp = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "proc user {} {\n",
            "    set ns [namespace qualifiers ::tc::X]\n",
            "    ${ns}::setdef x y\n",
            "}\n",
        );
        let fp = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "proc user {} {\n",
            "    set ns [namespace qualifiers ::tc::X]\n",
            "    ${ns}::setdef x y\n",
            "}\n",
            "proc sabotage {} { rename namespace nsx }\n",
        );
        for (src, expected) in [(tp, "::tc::setdef"), (fp, "::${ns}::setdef")] {
            let whole = analysis(src, "tcl8.6");
            let per_item = Analyser::new().analyse_per_item(src, "tcl8.6");
            assert_eq!(
                resolutions_of(&whole, "${ns}"),
                [expected],
                "whole-file walk for {src:?}"
            );
            assert_eq!(
                resolutions_of(&per_item, "${ns}"),
                resolutions_of(&whole, "${ns}"),
                "per-item must match the whole-file walk for {src:?}"
            );
        }
    }

    #[test]
    fn a_dominating_constant_argument_folds_through_the_lattice() {
        // TP — the substitution reads a `$q` that IS a dominating
        // constant; the fold chains through the constant lattice.
        let src = concat!(
            "namespace eval tc { proc setdef {a b} { return 1 } }\n",
            "proc user {} {\n",
            "    set q ::tc::X\n",
            "    set ns [namespace qualifiers $q]\n",
            "    ${ns}::setdef x y\n",
            "}\n",
        );
        let r = analysis(src, "tcl8.6");
        assert_eq!(resolutions_of(&r, "${ns}"), ["::tc::setdef"]);
    }
}

// Leading byte-order mark.
mod leading_bom {
    use super::{Analyser, analyser_diags, fires};

    /// A file whose first byte is a UTF-8 BOM: Tcl 9's `source` strips it
    /// before evaluating, so the first command is an ordinary `set` and must
    /// draw no unresolved-command diagnostic.
    #[test]
    fn tcl9_skips_a_leading_bom() {
        let src = "\u{FEFF}set x 1\nputs $x\n";
        assert!(
            !fires(src, "tcl9.0", "W123"),
            "diagnostics: {:?}",
            analyser_diags(src, "tcl9.0"),
        );
    }

    /// Tcl 8.x's `source` does **not** strip it — such a file really does fail
    /// with `invalid command name "<BOM>set"`, so the diagnostic stays.
    #[test]
    fn tcl86_still_reports_a_leading_bom() {
        let src = "\u{FEFF}set x 1\nputs $x\n";
        assert!(
            fires(src, "tcl8.6", "W123"),
            "diagnostics: {:?}",
            analyser_diags(src, "tcl8.6"),
        );
    }

    /// The mark is skipped by starting the scan past it, never by rewriting
    /// the buffer — so every span keeps its true byte offset and the first
    /// command's own span still points at the real name word.  This is the
    /// position-maths guarantee: a client that did send the BOM sees line 0
    /// columns that still land on the text it holds.
    #[test]
    fn skipping_the_bom_leaves_byte_offsets_untouched() {
        let src = "\u{FEFF}proc greet {} { return 1 }\n";
        let r = Analyser::new().analyse(src, "tcl9.0");
        let proc = r
            .global_scope
            .procs
            .values()
            .next()
            .expect("the proc must be recorded once the BOM is skipped");
        assert_eq!(
            proc.name_span.start() as usize,
            "\u{FEFF}proc ".len(),
            "name span must be in original-source offsets",
        );
        assert_eq!(
            &src[proc.name_span.start() as usize..proc.name_span.end() as usize],
            "greet",
        );
    }

    /// A BOM that is not at offset 0 is ordinary data in every dialect — the
    /// skip is a file-prologue rule, not a "U+FEFF is whitespace" rule.
    #[test]
    fn a_bom_mid_file_is_not_skipped() {
        let src = "set x 1\n\u{FEFF}set y 2\n";
        assert!(
            fires(src, "tcl9.0", "W123"),
            "diagnostics: {:?}",
            analyser_diags(src, "tcl9.0"),
        );
    }
}

// A TclOO member body's implicit `namespace path`.
//
// tclsh 8.6.16 and 9.0.4, inside `oo::class create C { method m {} { … } }`:
//     namespace current -> ::oo::ObjN        namespace path -> ::oo::Helpers
// so a bare word is looked up in the object namespace, then `::oo::Helpers`,
// then global. The documented "TclOO Tricks" idiom installs helpers directly
// (`proc ::oo::Helpers::callback {…} {…}`) and calls them bare from method
// bodies — which is what nico-robert/ticklecharts does, with the helper in
// `utils.tcl` and the calls in `esnap.tcl`.
//
// The candidate list is where that path belongs: `resolve_workspace_symbols`
// (the one cross-file resolver) walks it, so recording it once here fixes
// definition, references, rename, call hierarchy, and W123 together, across
// files, instead of each consumer growing its own lenient fallback.
mod oo_helpers_namespace_path {
    use super::Analyser;

    fn candidates_for(src: &str, dialect: &str, name: &str) -> Vec<String> {
        Analyser::new()
            .analyse(src, dialect)
            .command_invocations
            .iter()
            .find(|inv| inv.name == name)
            .map_or_default(|inv| inv.resolution_candidates.clone())
    }

    fn resolution_of(src: &str, dialect: &str, name: &str) -> Option<String> {
        Analyser::new()
            .analyse(src, dialect)
            .command_invocations
            .iter()
            .find(|inv| inv.name == name)
            .and_then(|inv| inv.resolved_qualified_name.clone())
    }

    #[test]
    fn tp_a_method_body_call_carries_the_helpers_candidate_first() {
        // TP — `::oo::Helpers::callback` must be a candidate, and must rank
        // ahead of the global one: with both defined, real Tcl reaches the
        // helper.
        let src = "oo::class create C {\n    method Go {} {\n        callback Read\n    }\n}\n";
        assert_eq!(
            candidates_for(src, "tcl9.0", "callback"),
            ["::oo::Helpers::callback", "::callback"],
        );
    }

    #[test]
    fn tp_the_same_holds_for_a_constructor_body() {
        let src = "oo::class create C {\n    constructor {} {\n        callback Read\n    }\n}\n";
        assert_eq!(
            candidates_for(src, "tcl9.0", "callback"),
            ["::oo::Helpers::callback", "::callback"],
        );
    }

    #[test]
    fn tp_a_helper_declared_in_the_same_file_settles_the_call_onto_it() {
        // TP — with the helper present the call settles on it, not on a
        // phantom `::callback`.
        let src = "proc ::oo::Helpers::callback {m args} { return $m }\noo::class create C {\n    method Go {} {\n        callback Read\n    }\n}\n";
        assert_eq!(
            resolution_of(src, "tcl9.0", "callback").as_deref(),
            Some("::oo::Helpers::callback"),
        );
    }

    #[test]
    fn fp_a_top_level_call_gets_no_helpers_candidate() {
        // FP guard — `::oo::Helpers` is on a *method body's* namespace path
        // only. tclsh raises `invalid command name` for a bare `callback`
        // at the top level, so the candidate must not appear there.
        let src = "proc ::oo::Helpers::callback {m args} { return $m }\ncallback Read\n";
        assert_eq!(candidates_for(src, "tcl9.0", "callback"), ["::callback"]);
    }

    #[test]
    fn fp_an_apply_lambda_inside_a_method_loses_the_path() {
        // FP guard — `apply` runs its body in the global namespace, so the
        // object context (and its path) is gone. tclsh 9.0.4 raises
        // `invalid command name "link"` for exactly this shape.
        let src = "oo::class create C {\n    method Go {} {\n        apply {{} { callback Read }}\n    }\n}\n";
        assert_eq!(candidates_for(src, "tcl9.0", "callback"), ["::callback"]);
    }

    #[test]
    fn tn_a_snit_method_body_gets_no_helpers_candidate() {
        // TN — snit member bodies run in the type namespace with no
        // injected path; only the TclOO grammar declares one.
        let src = "snit::type T {\n    method Go {} {\n        callback Read\n    }\n}\n";
        let cands = candidates_for(src, "tcl9.0", "callback");
        assert!(
            !cands.iter().any(|c| c.starts_with("::oo::Helpers")),
            "snit gets no TclOO helper path: {cands:?}",
        );
    }

    #[test]
    fn tn_an_ordinary_builtin_still_settles_globally_from_a_method_body() {
        // TN — the extra candidate must not divert an ordinary call: `puts`
        // has no `::oo::Helpers` member, so it still reaches `::puts`.
        let src = "oo::class create C {\n    method Go {} {\n        puts hi\n    }\n}\n";
        assert_eq!(
            resolution_of(src, "tcl9.0", "puts").as_deref(),
            Some("::puts"),
        );
    }
}

// A constant-dominated computed `namespace eval` target.
//
// `set ns ::app; namespace eval $ns { … }` creates `::app` on every run, so
// the block's procs really do home to `::app::…`.  The word is settled by the
// same identity-resolution helper the command head, `source`,
// `rename`, and `oo::define`'s target already use, so its dominance rule —
// a branch-conditional binding proves nothing — applies here unchanged.
// Anything it cannot settle keeps the per-site `@dynns@` domain.
mod const_dominated_namespace_eval {
    use super::Analyser;

    fn proc_names(src: &str) -> Vec<String> {
        let mut names: Vec<String> = Analyser::new()
            .analyse(src, "tcl9.0")
            .all_procs
            .keys()
            .cloned()
            .collect();
        names.sort();
        names
    }

    fn scope_names(src: &str) -> Vec<String> {
        Analyser::new()
            .analyse(src, "tcl9.0")
            .global_scope
            .children
            .iter()
            .map(|c| c.name.clone())
            .collect()
    }

    #[test]
    fn tp_a_constant_target_homes_the_blocks_procs_to_the_real_namespace() {
        let src = "set ns ::app\nnamespace eval $ns {\n    proc go {} { return 1 }\n}\n";
        assert_eq!(proc_names(src), ["::app::go"]);
        assert_eq!(scope_names(src), ["::app"]);
    }

    #[test]
    fn tp_the_word_is_recorded_as_a_declaring_occurrence() {
        // Navigation's half: the `$ns` word is where `::app` is created, so
        // it is the answer a `namespace children ::app` elsewhere jumps to.
        let src = "set ns ::app\nnamespace eval $ns { proc go {} { return 1 } }\n";
        let r = Analyser::new().analyse(src, "tcl9.0").clone();
        let decls: Vec<&str> = r
            .namespace_refs
            .iter()
            .filter(|n| n.declares && n.qualified_name == "::app")
            .map(|n| &src[n.span.start() as usize..n.span.end() as usize])
            .collect();
        assert_eq!(decls, ["$ns"], "{:?}", r.namespace_refs);
    }

    #[test]
    fn fp_a_branch_conditional_binding_keeps_the_synthetic_domain() {
        // FP guard — the dominance rule.  Which namespace this creates is a
        // run-time question, so claiming either would be a wrong answer.
        let src = "set ns ::a\nif {$c} { set ns ::b }\nnamespace eval $ns {\n    proc go {} { return 1 }\n}\n";
        assert!(
            proc_names(src).iter().all(|n| n.contains("@dynns@")),
            "{:?}",
            proc_names(src),
        );
    }

    #[test]
    fn tn_a_parameter_target_keeps_the_synthetic_domain() {
        // TN — the irc.tcl per-connection idiom the synthetic domain exists
        // for: nothing constant reaches `$n`, so each occurrence stays its
        // own scope.
        let src =
            "proc mk {n} {\n    namespace eval $n {\n        proc go {} { return 1 }\n    }\n}\n";
        let names = proc_names(src);
        assert!(names.iter().any(|n| n.contains("@dynns@")), "{names:?}");
    }

    #[test]
    fn tn_a_literal_target_is_unchanged() {
        let src = "namespace eval ::app {\n    proc go {} { return 1 }\n}\n";
        assert_eq!(proc_names(src), ["::app::go"]);
        assert_eq!(scope_names(src), ["::app"]);
    }
}

// A brace-quoted word's *elements* are literal too.
//
// The IR/analyser word arrives with its braces already stripped, so scanning
// the element text alone reports "dynamic" for content Tcl never substitutes.
// The whole-word question for `namespace path` is already answered; these
// are the two remaining places that ask it per element with the token in
// hand.
//
// tclsh-proof (8.6.16 / 9.0.4):
//   namespace eval x {}
//   namespace eval {::$ns} {}
//   namespace eval n { namespace path {::$ns ::x} ; namespace path }
//     ->  {::$ns} ::x        (an entry literally named `::$ns`, no var read)
//   foreach n {aa {$b} cc} { puts $n }
//     ->  aa / $b / cc       (three literal iterations, no read of `b`)
mod braced_word_elements_are_literal {
    use super::*;

    /// Namespace-reference source texts recorded for `src`.
    fn ns_ref_texts(src: &str) -> Vec<String> {
        let r = Analyser::new().analyse(src, "tcl9.0").clone();
        let mut out: Vec<String> = r
            .namespace_refs
            .iter()
            .map(|n| src[n.span.start() as usize..n.span.end() as usize].to_owned())
            .collect();
        out.sort();
        out
    }

    /// Diagnostic codes emitted for `src`.
    fn diag_codes(src: &str) -> Vec<String> {
        Analyser::new()
            .analyse(src, "tcl9.0")
            .diagnostics
            .iter()
            .map(|d| d.code.to_string())
            .collect()
    }

    #[test]
    fn tp_namespace_path_records_a_braced_dollar_element_as_a_reference() {
        // The whole-word gate already lets the path be *recorded*; the
        // element-reference walk must not skip the same word — both must
        // see `::$ns`, or the function disagrees with itself.
        let src = "namespace eval n { namespace path {::$ns ::x} }\n";
        assert!(
            ns_ref_texts(src).iter().any(|t| t == "::$ns"),
            "the braced element is a namespace literally named `::$ns`; got {:?}",
            ns_ref_texts(src)
        );
    }

    #[test]
    fn fp_namespace_path_still_skips_a_substituting_element() {
        // FP guard: an unbraced path word does substitute, so its `$ns` names
        // nothing static and must stay unrecorded.
        let src = "namespace eval n { namespace path ::$ns }\n";
        assert!(
            !ns_ref_texts(src).iter().any(|t| t.contains('$')),
            "a substituting path word must record no element reference; got {:?}",
            ns_ref_texts(src)
        );
    }

    #[test]
    fn tn_namespace_path_literal_elements_unchanged() {
        let src = "namespace eval n { namespace path {::x ::y} }\n";
        let refs = ns_ref_texts(src);
        assert!(refs.iter().any(|t| t == "::x"), "{refs:?}");
        assert!(refs.iter().any(|t| t == "::y"), "{refs:?}");
    }

    #[test]
    fn tp_foreach_simulation_survives_a_braced_dollar_element() {
        // One odd element must not abstain the whole simulation — otherwise
        // every proc the loop installs goes missing and each call raises
        // W123.
        let src = "foreach n {aa {$b} cc} { proc $n {} {} }\naa\ncc\n";
        assert!(
            !diag_codes(src).iter().any(|c| c == "W123"),
            "the braced element must not abstain the whole simulation; got {:?}",
            diag_codes(src)
        );
    }

    #[test]
    fn fp_foreach_simulation_still_abstains_on_a_substituting_list() {
        // FP guard: a quoted list word *does* substitute, so its elements are
        // not knowable and the simulation must still decline.
        let src = "foreach n \"aa $b cc\" { proc $n {} {} }\naa\n";
        assert!(
            diag_codes(src).iter().any(|c| c == "W123"),
            "a substituting list word must still abstain; got {:?}",
            diag_codes(src)
        );
    }

    #[test]
    fn tn_foreach_simulation_literal_elements_unchanged() {
        let src = "foreach n {aa cc} { proc $n {} {} }\naa\ncc\n";
        assert!(
            !diag_codes(src).iter().any(|c| c == "W123"),
            "{:?}",
            diag_codes(src)
        );
    }
}

/// A named object (`CLASS create NAME`) must resolve its members like
/// `[CLASS new]` already does for W308 on an unknown method: the dispatch
/// resolver must consult `AnalysisResult::created_instance_commands` /
/// `instance_classes` for a bareword receiver too.
mod issue_1312_named_object_dispatch {
    use super::*;

    /// TP: `C create obj` then `obj nosuchmethod` must draw the same W308
    /// the handle form (`[C new]`) already does.
    #[test]
    fn named_object_draws_w308_on_an_unknown_method() {
        let src = "oo::class create C {\n\
                     method mrun {} { return 1 }\n\
                   }\n\
                   C create obj\n\
                   obj nosuchmethod\n";
        assert!(
            fires(src, "tcl9.0", "W308"),
            "named-object dispatch must draw W308 like the handle form: {:?}",
            codes(src, "tcl9.0")
        );
    }

    /// TP — parity check: the handle form and the named form must draw
    /// exactly the same W308 message for the identical class/method pair,
    /// so the two construction forms are provably treated alike.
    #[test]
    fn named_object_and_handle_object_draw_the_same_w308_message() {
        let handle = "oo::class create C { method mrun {} { return 1 } }\n\
                       set h [C new]\n\
                       $h nosuchmethod\n";
        let named = "oo::class create C { method mrun {} { return 1 } }\n\
                      C create obj\n\
                      obj nosuchmethod\n";
        let handle_msg = analyser_diags(handle, "tcl9.0")
            .into_iter()
            .find(|(c, _, _)| c == "W308")
            .map(|(_, m, _)| m)
            .expect("handle form draws W308");
        let named_msg = analyser_diags(named, "tcl9.0")
            .into_iter()
            .find(|(c, _, _)| c == "W308")
            .map(|(_, m, _)| m)
            .expect("named form draws W308");
        assert_eq!(handle_msg, named_msg);
    }

    /// TN — a named object calling a method its class actually declares
    /// must not draw a spurious W308.
    #[test]
    fn named_object_calling_a_real_method_draws_no_w308() {
        let src = "oo::class create C { method mrun {} { return 1 } }\n\
                   C create obj\n\
                   obj mrun\n";
        assert!(
            !fires(src, "tcl9.0", "W308"),
            "a real method must not draw W308: {:?}",
            codes(src, "tcl9.0")
        );
    }

    /// FP guard — a bareword command that merely *looks* like a named
    /// instance (an ordinary proc call, never bound via `CLASS create
    /// NAME`) must not be swept into the object-dispatch check and must
    /// never draw W307 "non-literal command name" — the whole point of
    /// gating the bareword site on `instance_classes`, not on bareword
    /// shape alone.
    #[test]
    fn an_ordinary_proc_call_never_draws_w307_or_w308() {
        let src = "proc obj {args} { return 1 }\nobj nosuchmethod\n";
        let got = codes(src, "tcl9.0");
        assert!(
            !got.iter().any(|c| c == "W307" || c == "W308"),
            "an ordinary proc call must draw neither: {got:?}"
        );
    }

    /// FP guard — `interp create child` binds `child` as a *command*
    /// (`created_instance_commands`), but never as a class instance
    /// (`instance_classes` stays unset for it) — the coroutine / `interp
    /// create` carve-out `record_bareword_instance_dispatch_site` documents.
    /// `child eval …` must draw neither W307 nor W308.
    #[test]
    fn interp_create_bareword_dispatch_draws_no_diagnostic() {
        let src = "interp create child\nchild eval { puts hi }\n";
        let got = codes(src, "tcl9.0");
        assert!(
            !got.iter().any(|c| c == "W307" || c == "W308"),
            "an `interp create` handle must draw neither: {got:?}"
        );
    }

    /// TP — the per-item (incremental) analysis path must agree with the
    /// whole-file `analyse` path byte-for-byte on this shape, including when
    /// the class is declared inside a proc body the per-item shell pass
    /// defers (`Analyser::analyse_per_item`, `replay_deferred_instances`,
    /// `finalise_bareword_dispatch_sites`).
    #[test]
    fn per_item_analysis_agrees_with_whole_file_analysis() {
        let src = "proc def {} { oo::class create ::K { method poke {} {} } }\n\
                   def\n\
                   ::K create inst\n\
                   inst nosuchmethod\n";
        let whole = Analyser::new().analyse(src, "tcl9.0");
        let per_item = Analyser::new().analyse_per_item(src, "tcl9.0");
        assert_eq!(
            per_item, whole,
            "per_item != analyse for:\n{src}\nper_item diagnostics: {:?}\nwhole diagnostics: {:?}",
            per_item.diagnostics, whole.diagnostics
        );
        assert!(
            whole
                .diagnostics
                .iter()
                .any(|d| d.code.to_string() == "W308"),
            "expected W308 on the named object created inside a deferred proc body: {:?}",
            whole.diagnostics
        );
    }
}

/// `$obj configure` on an `oo::configurable` class must not draw
/// `Unknown method 'configure' on class '::UnifiedTest'; did you mean
/// 'configure'?`: the accessors a configurable class generates for its
/// `property` members are declared by no `method` body, so they reach
/// neither the class's member tables nor the hierarchy's `method_providers`
/// on their own.
///
/// Both the existence check and the W308 *suggestion* list must go through
/// `ClassHierarchy::configures_by_property`, so they cannot drift apart —
/// otherwise the diagnostic could suggest the very word it had just called
/// unknown.
mod issue_1362_configurable_property_accessors {
    use super::*;

    /// All three dispatch spellings: a handle
    /// (`[C new]`), a named object (`C create obj`), and self-dispatch
    /// (`my configure` inside a method body).
    #[test]
    fn configure_on_a_configurable_class_draws_no_w308() {
        for src in [
            "oo::configurable create UnifiedTest {\n    property name\n}\n\
             set t [UnifiedTest new]\n$t configure -name x\n",
            "oo::configurable create UnifiedTest {\n    property name\n}\n\
             UnifiedTest create t\nt configure -name x\n",
            "oo::configurable create UnifiedTest {\n    property name\n\
             method go {} { my configure -name x }\n}\n",
        ] {
            assert!(
                !fires(src, "tcl9.0", "W308"),
                "configure is generated by the property: {:?} for {src:?}",
                codes(src, "tcl9.0")
            );
        }
    }

    /// TP guard — `cget` is **not** generated. `configurable.n` documents
    /// only `configure` (plus the internal `<ReadProp-name>` /
    /// `<WriteProp-name>` accessors) in both 9.0 and 9.1, and this
    /// workspace's own VM implements the same single method
    /// (`tcl-vm/src/cmd_oo.rs`), so `$obj cget -name` is a real
    /// unknown-method error and must keep drawing W308.
    #[test]
    fn cget_on_a_configurable_class_still_draws_w308() {
        let src = "oo::configurable create UnifiedTest {\n    property name\n}\n\
                   set t [UnifiedTest new]\n$t cget -name\n";
        assert!(
            fires(src, "tcl9.0", "W308"),
            "oo::configurable generates no cget: {:?}",
            codes(src, "tcl9.0")
        );
    }

    /// A configurable class with no `property` of its own still answers the
    /// accessors — the metaclass supplies them, so the abstention must rest
    /// on `Traits::CONFIGURES_BY_PROPERTY` rather than on the property list
    /// being non-empty (tclsh 9.0.4: `[C new] configure` on an empty
    /// `oo::configurable` class returns the empty dict, not an error).
    #[test]
    fn configurable_class_without_properties_draws_no_w308() {
        let src = "oo::configurable create C {}\nset c [C new]\n$c configure\n";
        assert!(!fires(src, "tcl9.0", "W308"), "{:?}", codes(src, "tcl9.0"));
    }

    /// The accessors are real methods on the configurable ancestor, so a
    /// plain `oo::class` subclass of one inherits them.
    #[test]
    fn subclass_of_a_configurable_class_draws_no_w308() {
        let src = "oo::configurable create Base {\n    property name\n}\n\
                   oo::class create Sub {\n    superclass Base\n}\n\
                   set s [Sub new]\n$s configure -name x\n";
        assert!(!fires(src, "tcl9.0", "W308"), "{:?}", codes(src, "tcl9.0"));
    }

    /// TP guard — the abstention is scoped to configurable classes. A plain
    /// `oo::class` instance really does fail with `unknown method
    /// "configure"` (tclsh 9.0.4), so W308 must keep firing there.
    #[test]
    fn configure_on_a_plain_oo_class_still_draws_w308() {
        let src = "oo::class create C {\n    method mrun {} { return 1 }\n}\n\
                   set c [C new]\n$c configure -name x\n";
        assert!(
            fires(src, "tcl9.0", "W308"),
            "a non-configurable class has no configure: {:?}",
            codes(src, "tcl9.0")
        );
    }

    /// TP guard — a genuinely unknown method on a configurable class is
    /// still unknown; the fix must not blanket-suppress W308 for the class.
    #[test]
    fn unknown_method_on_a_configurable_class_still_draws_w308() {
        let src = "oo::configurable create C {\n    property name\n}\n\
                   set c [C new]\n$c nosuchmethod\n";
        assert!(fires(src, "tcl9.0", "W308"), "{:?}", codes(src, "tcl9.0"));
    }

    /// A W308 must never suggest the word it just called unknown — the
    /// signature of the drift this fix removes, asserted generically so any
    /// future re-divergence between the existence check and the suggestion
    /// list is caught whatever the method name.
    #[test]
    fn w308_never_suggests_the_method_it_calls_unknown() {
        for src in [
            "oo::configurable create C {\n    property name\n}\nset c [C new]\n$c configure\n",
            "oo::configurable create C {\n    property name\n}\nset c [C new]\n$c cget -name\n",
            "oo::configurable create C {\n    property name\n}\nset c [C new]\n$c configur\n",
            "oo::class create C {\n    method mrun {} { return 1 }\n}\nset c [C new]\n$c mrunn\n",
        ] {
            for (code, msg, _) in analyser_diags(src, "tcl9.0") {
                if code != "W308" {
                    continue;
                }
                let unknown = msg
                    .split_once('\'')
                    .and_then(|(_, rest)| rest.split_once('\''))
                    .map(|(name, _)| name.to_owned())
                    .expect("W308 names the method in quotes");
                assert!(
                    !msg.contains(&format!("did you mean '{unknown}'?")),
                    "W308 suggested the method it called unknown: {msg}"
                );
            }
        }
    }
}

mod issue_1367_template_method_self_dispatch {
    use super::*;

    /// The ruff `Formatter` shape: an abstract base whose method bodies
    /// `my`-dispatch a method written only by concrete subclasses.  `my`
    /// late-binds on the actual receiver — always a subclass instance —
    /// and reaches unexported members, so the capitalised (unexported)
    /// subclass method is genuinely callable and W308 must abstain.
    #[test]
    fn my_dispatch_to_a_subclass_provided_method_draws_no_w308() {
        let src = "oo::class create Base {\n\
                   \x20   method run {} { my Render }\n\
                   }\n\
                   oo::class create Concrete {\n\
                   \x20   superclass Base\n\
                   \x20   method Render {} { return ok }\n\
                   }\n";
        assert!(
            !fires(src, "tcl8.6", "W308"),
            "a subclass defines the template method: {:?}",
            codes(src, "tcl8.6")
        );
    }

    /// The subclass may itself get the template method from a mixin — the
    /// descendant check resolves through the subclass's whole MRO, not
    /// just its own member table.
    #[test]
    fn my_dispatch_to_a_mixin_provided_template_method_draws_no_w308() {
        let src = "oo::class create Renderer {\n\
                   \x20   method Render {} { return ok }\n\
                   }\n\
                   oo::class create Base {\n\
                   \x20   method run {} { my Render }\n\
                   }\n\
                   oo::class create Concrete {\n\
                   \x20   superclass Base\n\
                   \x20   mixin Renderer\n\
                   }\n";
        assert!(
            !fires(src, "tcl8.6", "W308"),
            "the subclass inherits the template method from its mixin: {:?}",
            codes(src, "tcl8.6")
        );
    }

    /// TP guard — a `my` typo stays a warning even when subclasses exist:
    /// the abstention needs a subclass that *defines* the method, not
    /// merely a subclass.
    #[test]
    fn my_dispatch_to_a_method_no_subclass_defines_still_draws_w308() {
        let src = "oo::class create Base {\n\
                   \x20   method run {} { my Rendr }\n\
                   }\n\
                   oo::class create Concrete {\n\
                   \x20   superclass Base\n\
                   \x20   method Render {} { return ok }\n\
                   }\n";
        assert!(
            fires(src, "tcl8.6", "W308"),
            "no subclass defines 'Rendr': {:?}",
            codes(src, "tcl8.6")
        );
    }

    /// TP guard — the abstention is `my`-only.  `[self] M` dispatches
    /// through the object's own command, where the capitalised subclass
    /// method is unexported and genuinely unreachable (the same reach
    /// split as `my varname` vs `[self] varname`, tclsh 9.0.4), so the
    /// identical template shape keeps its W308 on the `[self]` spelling.
    #[test]
    fn self_command_dispatch_to_a_subclass_method_still_draws_w308() {
        let src = "oo::class create Base {\n\
                   \x20   method run {} { [self] Render }\n\
                   }\n\
                   oo::class create Concrete {\n\
                   \x20   superclass Base\n\
                   \x20   method Render {} { return ok }\n\
                   }\n";
        assert!(
            fires(src, "tcl8.6", "W308"),
            "[self] cannot reach an unexported subclass method: {:?}",
            codes(src, "tcl8.6")
        );
    }

    /// Baseline stays intact: with no subclass in the index at all, an
    /// unresolved `my` dispatch is still a warning — the pattern needs
    /// evidence, and a single-file view of only the base class has none.
    #[test]
    fn my_dispatch_with_no_subclass_in_view_still_draws_w308() {
        let src = "oo::class create Base {\n\
                   \x20   method run {} { my Render }\n\
                   }\n";
        assert!(
            fires(src, "tcl8.6", "W308"),
            "no defining subclass in view: {:?}",
            codes(src, "tcl8.6")
        );
    }

    /// The cross-file half (the ruff corpus's actual shape): the defining
    /// subclass lives in another document, delivered as the host-injected
    /// [`SubclassProvidedMethods`] view.  Same source as the test above —
    /// the view is the only difference, so together they pin that the
    /// abstention keys on the evidence, not the source shape.
    #[test]
    fn an_injected_workspace_subclass_view_clears_the_w308() {
        use tcl_compiler::analyser::{Analyser, SubclassProvidedMethods};
        let src = "oo::class create Base {\n\
                   \x20   method run {} { my Render }\n\
                   \x20   method oops {} { my Rendr }\n\
                   }\n";
        let mut view = SubclassProvidedMethods::new();
        view.entry("::Base".to_owned())
            .or_default()
            .insert("Render".to_owned());
        let mut analyser =
            Analyser::new().with_workspace_subclass_methods(Some(std::sync::Arc::new(view)));
        let result = analyser.analyse(src, "tcl8.6");
        let w308_methods: Vec<&str> = result
            .diagnostics
            .iter()
            .filter(|d| d.code.to_string() == "W308")
            .filter_map(|d| {
                d.message
                    .split_once('\'')
                    .and_then(|(_, rest)| rest.split_once('\''))
                    .map(|(name, _)| name)
            })
            .collect();
        assert_eq!(
            w308_methods,
            vec!["Rendr"],
            "the injected view clears 'Render' and leaves the typo: {:?}",
            result.diagnostics
        );
    }
}

// ── Pack-declared transitions and special variables ─────────────────────────

mod pack_declared_transitions {
    use super::*;

    /// Load `source` as a workspace pack and return an analyser bound to the
    /// registry generation it installs — the path the language server takes
    /// for a document under `.tcl-lsp/`.
    fn analyser_with_pack(source: &str) -> Analyser {
        let packs = tcl_spectcl::pack::load_in_memory(vec![(
            tcl_spectcl::PackFile::new(
                tcl_spectcl::Tier::Workspace,
                std::path::PathBuf::from("/workspace/.tcl-lsp/scoped.tclspec"),
                tcl_spectcl::discovery::Origin::DotDir,
                None,
            ),
            source.to_owned(),
        )]);
        let _registry = tcl_spectcl::install::registry_for_dialect_with_packs(D, &packs);
        Analyser::new().with_pack_overlay(packs.key)
    }

    /// A command no shipped registry knows, crossing frames exactly as
    /// `upvar` does: its `frame_effect` is `upvar`'s, and its
    /// `state_transitions` resolver derives the alias facts from it.
    const LINKER_PACK: &str = "speclib scoped 1.0 {\n\
        \x20   command scoped_link {\n\
        \x20       arity 2..\n\
        \x20       frame_effect -level-word ArityParity -layout AliasPairs\n\
        \x20       state_transitions {\n\
        \x20           argument_shape Positional\n\
        \x20           resolver from-frame-effect\n\
        \x20           widen -operands EveryArgument -domains {VariableCells VariableTraces}\n\
        \x20           commit MayCommitBeforeAbruptCompletion\n\
        \x20       }\n\
        \x20   }\n\
        }\n";

    /// The analyser binds a pack command's alias facts as it binds
    /// `upvar`'s — it reads the invocation's transitions, never the
    /// command's name: `scoped_link #0 counter c` defines `c` and links it to the
    /// global cell. Negative: with a computed level word the derived
    /// resolver abstains for the whole call (the shipped `upvar` would state
    /// its alias with an unknown frame), so nothing binds.
    #[test]
    fn a_pack_declared_scope_alias_binds_its_local() {
        let bound = analyser_with_pack(LINKER_PACK).analyse(
            "proc p {} {\n    scoped_link #0 counter c\n    return $c\n}\n",
            D,
        );
        let proc_scope = &bound.global_scope.children[0];
        let c = proc_scope
            .variables
            .get("c")
            .unwrap_or_else(|| panic!("`c` is bound: {:?}", proc_scope.variables.keys()));
        assert_eq!(c.link_target.as_deref(), Some("::counter"));
        assert!(!c.warn_if_unused);

        let unbound = analyser_with_pack(LINKER_PACK)
            .analyse("proc p {lvl} {\n    scoped_link $lvl counter c\n}\n", D);
        assert!(
            !unbound.global_scope.children[0].variables.contains_key("c"),
            "a computed level word binds nothing"
        );
    }

    /// A pack command whose grammar gives one clause two `LoopVarList`
    /// slots — the shipped `catch` shape — with no `arg` rows stating them
    /// again as flat roles, so the clause is the only place they are named.
    const TWO_LISTS_PACK: &str = "speclib twolists 2.1 {\n\
        \x20   command cmd {\n\
        \x20       arity 1..3\n\
        \x20       clause_grammar {\n\
        \x20           head {Body} -timing protected\n\
        \x20           tail {{LoopVarList optional} {LoopVarList optional}}\n\
        \x20       }\n\
        \x20   }\n\
        }\n";

    /// The generic tail binds every variable-list operand a clause fills,
    /// not only the first: `cmd {} a b` binds `a` and `b`. Negative: the
    /// optional second slot left unfilled binds nothing more.
    #[test]
    fn a_clause_with_two_variable_lists_binds_both() {
        let both = analyser_with_pack(TWO_LISTS_PACK).analyse("cmd {} a b\n", D);
        for name in ["a", "b"] {
            assert!(
                both.global_scope.variables.contains_key(name),
                "`{name}` is bound: {:?}",
                both.global_scope.variables.keys().collect::<Vec<_>>()
            );
        }
        let one = analyser_with_pack(TWO_LISTS_PACK).analyse("cmd {} a\n", D);
        assert!(one.global_scope.variables.contains_key("a"));
        assert_eq!(
            one.global_scope.variables.len(),
            1,
            "{:?}",
            one.global_scope.variables.keys().collect::<Vec<_>>()
        );
    }

    /// A pack declaring an interpreter-provided global bound at startup.
    const HOST_PACK: &str = "speclib hosted 2.1 {\n\
        \x20   special_var sim_home -kind Scalar -access ReadOnly -origin Dialect -startup Interpreter\n\
        \x20   special_var sim_opts -kind Array -access ReadWrite -origin Environment\n\
        }\n";

    /// A pack's `special_var` row reaches the registry generation the
    /// analyser walks under through the one door every reader asks
    /// (`CommandRegistry::special_vars`), with the facts the shipped table
    /// states: `sim_home` is readable before user code, `sim_opts` exists but
    /// is not. Negative: the generation without the pack knows neither.
    #[test]
    fn a_pack_declared_special_variable_is_readable_at_startup() {
        let packs = tcl_spectcl::pack::load_in_memory(vec![(
            tcl_spectcl::PackFile::new(
                tcl_spectcl::Tier::Workspace,
                std::path::PathBuf::from("/workspace/.tcl-lsp/hosted.tclspec"),
                tcl_spectcl::discovery::Origin::DotDir,
                None,
            ),
            HOST_PACK.to_owned(),
        )]);
        assert!(
            !packs.is_empty(),
            "a pack of special variables is not empty"
        );
        let overlaid = tcl_spectcl::install::registry_for_dialect_with_packs(D, &packs);
        let query = Some(tcl_dialect::model::SurfaceQuery::core(
            tcl_dialect::model::Family::Tcl,
            "8.6",
        ));
        assert!(overlaid.is_readable_at_startup("sim_home", query));
        assert!(overlaid.special_var_in_dialect("sim_opts", query).is_some());
        assert!(!overlaid.is_readable_at_startup("sim_opts", query));
        // The shipped rows still answer through the same door.
        assert!(overlaid.is_readable_at_startup("tcl_version", query));

        let plain = tcl_spectcl::install::registry_for_dialect_with_packs(
            D,
            &tcl_spectcl::PackSet::default(),
        );
        assert!(plain.special_var("sim_home").is_none());
        assert!(!plain.is_readable_at_startup("sim_home", query));
    }
}

// W002 beside a same-named compatibility shim the call does not reach (#2574).
mod disabled_command_beside_unreached_shim {
    use super::*;

    const SHIM: &str = "if {[package vcompare [package present Tcl] 8.7] < 0} {\n    proc ::oo::Helpers::callback {method args} {\n        list [uplevel 1 {namespace which my}] $method {*}$args\n    }\n}\n";

    #[test]
    fn method_body_reaches_the_shim() {
        let src = format!(
            "{SHIM}oo::class create C {{\n    method go {{}} {{ after 300 [callback Run 1] }}\n    method Run {{x}} {{}}\n}}\n"
        );
        assert!(!fires(&src, D, "W002"));
    }

    #[test]
    fn plain_proc_names_the_unreached_shim() {
        let src = format!("{SHIM}proc helper {{}} {{ after 300 [callback Run 1] }}\n");
        let w002: Vec<_> = analyser_diags(&src, D)
            .into_iter()
            .filter(|(c, _, _)| c == "W002")
            .collect();
        assert_eq!(w002.len(), 1, "{w002:?}");
        assert!(w002[0].1.contains("'::oo::Helpers::callback'"), "{w002:?}");
    }
}

// A script slot filled by `[namespace code …]` runs the wrapped command in the
// namespace the wrapper was built in (#2610).  tclsh 8.6.18 / 9.0.4 run
// `work` for every shape below, and `::demo::Tracer` for the `::demo` one.
mod namespace_code_script_slot {
    use super::*;

    /// `(start byte, resolved name)` of every invocation recorded for a
    /// command whose head is `head`.
    fn sites(src: &str, dialect: &str, head: &str) -> Vec<(u32, String)> {
        let mut v: Vec<(u32, String)> = Analyser::new()
            .analyse(src, dialect)
            .command_invocations
            .iter()
            .filter(|i| i.name == head)
            .map(|i| {
                (
                    i.range.start(),
                    i.resolved_qualified_name.clone().unwrap_or_default(),
                )
            })
            .collect();
        v.sort();
        v
    }

    const WORK: &str = "proc work {args} { return 1 }\n";

    #[test]
    fn wrapped_script_slots_record_the_wrapped_head() {
        for dialect in ["tcl8.6", "tcl9.0"] {
            for tail in [
                "after 10 [namespace code [list work]]\n",
                "after 10 [namespace code [list work a]]\n",
                "after 10 [namespace code work]\n",
                "fileevent stdin readable [namespace code [list work]]\n",
                "chan event stdin readable [namespace code [list work]]\n",
                "proc f {} { after 10 [namespace code [list work]] }\n",
            ] {
                let src = format!("{WORK}{tail}");
                let at = u32::try_from(src.rfind("work").unwrap()).unwrap();
                assert_eq!(
                    sites(&src, dialect, "work"),
                    vec![(at, "::work".to_owned())],
                    "{dialect}: {tail}"
                );
            }
        }
    }

    #[test]
    fn wrapped_head_resolves_in_the_building_namespace() {
        let src = "namespace eval ::demo {\n    proc Tracer {args} { }\n    proc Setup {} {\n        after 10 [namespace code [list Tracer]]\n    }\n}\n";
        let names: Vec<String> = sites(src, D, "Tracer").into_iter().map(|s| s.1).collect();
        assert_eq!(names, vec!["::demo::Tracer".to_owned()]);
    }

    /// Guards: the braced form is walked as a body already and is recorded
    /// once; a wrapper that is only data, or has a dynamic head, records
    /// nothing.
    #[test]
    fn wrapped_script_slot_false_positive_guards() {
        let braced = format!("{WORK}after 10 [namespace code {{work a}}]\n");
        assert_eq!(sites(&braced, D, "work").len(), 1);
        let data = format!("{WORK}set data [namespace code [list work]]\n");
        assert!(sites(&data, D, "work").is_empty());
        let dynamic = format!("{WORK}set cb work\nafter 10 [namespace code [list $cb]]\n");
        assert!(sites(&dynamic, D, "work").is_empty());
    }
}

// An ensemble created without `-map` / `-subcommands` dispatches to its
// namespace's exported commands, resolved when it is called (#2611).
// tclsh 8.6.18 / 9.0.4 agree on every table below.
mod export_derived_ensemble {
    use super::*;
    use tcl_compiler::signature_scan::types::EnsembleSubcommandProvenance;

    /// `(subcommand, target)` pairs of `ensemble`, sorted, with provenance.
    fn table(src: &str, dialect: &str, ensemble: &str) -> Vec<(String, String)> {
        let r = Analyser::new().analyse(src, dialect).clone();
        let mut v: Vec<(String, String)> = r
            .ensemble_subcommand_targets
            .get(ensemble)
            .map_or_default(|subs| {
                subs.iter()
                    .map(|(s, t)| {
                        assert_eq!(t.provenance, EnsembleSubcommandProvenance::Exports);
                        (s.clone(), t.target.clone())
                    })
                    .collect()
            });
        v.sort();
        v
    }

    fn pair(sub: &str, target: &str) -> (String, String) {
        (sub.to_owned(), target.to_owned())
    }

    #[test]
    fn exported_procs_are_the_subcommands() {
        for dialect in ["tcl8.6", "tcl9.0"] {
            let src = "namespace eval tool {\n    proc work {args} {}\n    proc hidden {} {}\n    namespace export work\n    namespace ensemble create\n}\n";
            assert_eq!(
                table(src, dialect, "::tool"),
                vec![pair("work", "::tool::work")],
                "{dialect}"
            );
            let glob = "namespace eval tool {\n    proc work {} {}\n    proc _x {} {}\n    namespace export w*\n    namespace ensemble create -command ::t2\n}\n";
            assert_eq!(
                table(glob, dialect, "::t2"),
                vec![pair("work", "::tool::work")],
                "{dialect}"
            );
        }
    }

    /// The table is read at call time: a proc defined after `ensemble
    /// create` is a subcommand, and a later `-clear` revokes earlier
    /// patterns.
    #[test]
    fn the_table_follows_later_procs_and_export_clears() {
        let src = "namespace eval tool {\n    namespace export *\n    namespace ensemble create\n}\nproc ::tool::work {} {}\n";
        assert_eq!(table(src, D, "::tool"), vec![pair("work", "::tool::work")]);
        let cleared = "namespace eval tool {\n    proc work {} {}\n    proc other {} {}\n    namespace export work\n    namespace ensemble create\n    namespace export -clear other\n}\n";
        assert_eq!(
            table(cleared, D, "::tool"),
            vec![pair("other", "::tool::other")]
        );
    }

    /// `Tcl_Export`'s rules, read through the ensemble table: patterns from
    /// several `namespace export` commands accumulate, `-clear` keeps only
    /// what follows it, only an exact `-clear` clears (a second one, or
    /// `-cl`, is a pattern), a qualified pattern stops the command there,
    /// and a backslash makes a pattern a glob (`TclMatchIsTrivial`).
    /// tclsh 8.5.19 to 9.1.0 agree on every row.
    #[test]
    fn the_table_follows_tcl_export() {
        let rows: &[(&str, &[&str])] = &[
            (
                "proc getX {} {}\nproc setX {} {}\nproc pa {} {}\nproc pc {} {}\nnamespace export get*\nnamespace export {p[ab]} get*\n",
                &["getX", "pa"],
            ),
            (
                "proc a {} {}\nproc b {} {}\nnamespace export a b\nnamespace export -clear b\n",
                &["b"],
            ),
            (
                "proc x {} {}\nnamespace export x\nnamespace export -clear -clear\n",
                &[],
            ),
            (
                "proc x {} {}\nproc y {} {}\nnamespace export x\nnamespace export -cl y\n",
                &["x", "y"],
            ),
            (
                "proc one {} {}\nproc three {} {}\ncatch {namespace export one ::bad three}\n",
                &["one"],
            ),
            ("proc c {} {}\ncatch {namespace export a::b c}\n", &[]),
            ("proc ab {} {}\nnamespace export {a\\b}\n", &["ab"]),
        ];
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for (body, want) in rows {
                let src = format!("namespace eval tool {{\n{body}namespace ensemble create\n}}\n");
                let want: Vec<(String, String)> = want
                    .iter()
                    .map(|s| pair(s, &format!("::tool::{s}")))
                    .collect();
                assert_eq!(table(&src, dialect, "::tool"), want, "{dialect}: {body}");
            }
        }
    }

    /// Guards: nothing exported means no subcommands, and an explicit
    /// `-map` / `-subcommands` replaces the export-derived table.
    #[test]
    fn export_derived_table_false_positive_guards() {
        let none = "namespace eval tool {\n    proc work {} {}\n    namespace ensemble create\n}\n";
        assert!(table(none, D, "::tool").is_empty());
        let mapped = "namespace eval tool {\n    proc work {} {}\n    proc go {} {}\n    namespace export *\n    namespace ensemble create -map {run ::tool::go}\n}\n";
        let r = Analyser::new().analyse(mapped, D).clone();
        let subs = &r.ensemble_subcommand_targets["::tool"];
        assert_eq!(subs.len(), 1);
        assert!(subs.contains_key("run"));
    }

    /// `(line, target)` of each ensemble call recorded in `src`, by both
    /// walks.
    fn dispatches(src: &str, dialect: &str) -> Vec<(usize, String)> {
        let calls = |r: &tcl_compiler::analyser::AnalysisResult| {
            let mut out: Vec<(usize, String)> = r
                .command_invocations
                .iter()
                .filter(|i| i.ensemble_dispatch.is_some())
                .map(|i| {
                    let line = src[..i.range.start() as usize].matches('\n').count();
                    (line, i.resolved_qualified_name.clone().unwrap())
                })
                .collect();
            out.sort();
            out
        };
        let whole = calls(&Analyser::new().analyse(src, dialect));
        let per_item = calls(&Analyser::new().analyse_per_item(src, dialect));
        assert_eq!(whole, per_item, "{src}");
        whole
    }

    /// A call is settled at the point it runs, so a proc body sees all that
    /// the file loads and a load-level call only what is above it. tclsh
    /// 8.5.19, 8.6.18, 9.0.5 and 9.1.0 run `work` for each recorded call and
    /// for no other.
    #[test]
    fn a_call_is_settled_where_it_runs_2992() {
        let tool = "namespace eval tool {\n    proc work {} { return w }\n    namespace export wo*\n    namespace ensemble create\n}\n";
        let work = || "::tool::work".to_owned();
        let rows: &[(String, Vec<(usize, String)>)] = &[
            // C203: the body is written above the ensemble.
            (
                format!("proc main {{}} {{ tool work }}\n{tool}puts [main]\n"),
                vec![(0, work())],
            ),
            (format!("catch {{tool work}}\n{tool}"), vec![]),
            // C209: the ensemble is called from inside its own namespace.
            (
                format!("{tool}proc tool::main {{}} {{ tool work }}\n"),
                vec![(5, work())],
            ),
            // C209 guard: a command of the namespace itself comes first.
            (
                format!("{tool}proc tool::tool {{x}} {{}}\nproc tool::main {{}} {{ tool work }}\n"),
                vec![],
            ),
            // C210: nothing proves that `reset` ran.
            (
                format!(
                    "{tool}proc reset {{}} {{ namespace eval tool {{ namespace export -clear }} }}\nputs [tool work]\n"
                ),
                vec![(6, work())],
            ),
            // C210 guard: a load-level clear does run.
            (
                format!(
                    "{tool}puts [tool work]\nnamespace eval tool {{ namespace export -clear }}\ncatch {{tool work}}\n"
                ),
                vec![(5, work())],
            ),
            // An abbreviation runs the same proc; a quoted word is a word.
            (
                format!("{tool}tool wo\ntool {{work}}\ntool \"work\"\n"),
                vec![(5, work()), (6, work()), (7, work())],
            ),
        ];
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for (src, want) in rows {
                assert_eq!(&dispatches(src, dialect), want, "{dialect}: {src}");
            }
        }
    }

    /// A call whose word only looks like a subcommand once it is substituted
    /// has no text a rename could rewrite.
    #[test]
    fn a_computed_subcommand_word_is_not_recorded_2992() {
        let tool = "namespace eval tool {\n    proc work {} {}\n    namespace export *\n    namespace ensemble create\n}\n";
        for call in [
            "tool $x",
            "tool {*}work",
            "tool wor\\x6b",
            "tool",
            "tool {}",
        ] {
            let src = format!("{tool}set x work\n{call}\n");
            assert_eq!(dispatches(&src, D), vec![], "{call}");
        }
    }

    /// What this document cannot explain is published for the workspace; a
    /// builtin, a proc and a settled call are not.
    #[test]
    fn unexplained_calls_are_published_as_open_2992() {
        let src = "namespace eval tool {\n    proc work {} {}\n    namespace export *\n    namespace ensemble create\n}\nproc p {x} {}\nproc main {} {\n    tool work\n    p a\n    string length x\n    other go\n    other $x\n}\n";
        let r = Analyser::new().analyse(src, D).clone();
        let open: Vec<(&str, &[String])> = r
            .open_ensemble_dispatches
            .iter()
            .map(|o| (o.subcommand.as_str(), o.heads.as_slice()))
            .collect();
        assert_eq!(open, vec![("go", &["::other".to_owned()][..])]);
        assert_eq!(
            &Analyser::new()
                .analyse_per_item(src, D)
                .open_ensemble_dispatches,
            &r.open_ensemble_dispatches
        );
    }
}

#[test]
fn a_for_step_that_jumps_draws_no_false_warning() {
    for source in [
        "proc p {} {for {set i 0} {$i<5} {break} {set v $i}; puts $v}",
        "proc p {} {foreach j {1 2} {for {set i 0} {$i<5} {incr i; continue} {set v $j}; puts no}; puts $v}",
    ] {
        for code in ["W210", "W241"] {
            assert!(!fires(source, "tcl8.6", code), "{code}: {source}");
        }
    }
}

#[test]
fn a_switch_with_only_a_default_reads_its_subject() {
    for source in [
        "proc p {} {set x 5; switch -- $x {default {puts hi}}}",
        "proc p {x} {switch -- $x {default {set y 1}}; puts $y}",
    ] {
        for code in ["W220", "W210", "I231"] {
            assert!(!fires(source, "tcl8.6", code), "{code}: {source}");
        }
    }
}
