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

//! Depth coverage for `tcl_compiler::taint` — the *breadth* the core
//! `taint.rs` (291 tests) leaves thin: the full sink-family matrix
//! (T100–T106, IRULE3001–3004 / 3101), every taint SOURCE namespace and its
//! source colour, every COLOUR transform/augmentation, the position-aware sink
//! filters (`puts` channel slot, `socket` network-address slots, `[list
//! <known-cmd>]` head recognition), the W313 destructive-file pass, and the
//! double-encode / setter-constraint edges.
//!
//! This file deliberately reuses the `taint.rs` harness *shape* —
//! [`warns`] / [`codes`] / [`of_code`] over [`find_taint_warnings_for_cu`],
//! with the same [`D`] (`tcl8.6`) / [`IR`] (`f5-irules`) dialect constants — but
//! every `#[test]` here is NEW: it exercises a sink/source/colour/code path or a
//! position-aware filter that `taint.rs` does not already pin (verified by
//! reading that file's module list before authoring). Where it touches an
//! already-covered code it does so through a *different* command, dialect, or
//! suppression branch.
//!
//! ## Policy-vs-semantic proof split (C-Tcl)
//!
//! Taint is a *security/policy* analysis, not a runtime value: tclsh implements
//! no taint, so a verdict like "this sink is flagged" / "this colour suppresses
//! that code" has no tclsh ground truth and is asserted as a pure policy check.
//! Where a test's *premise* is a Tcl-semantic fact — a command's actual return,
//! a string transform, whether the first list element becomes the command word —
//! it is verified against `scripts/dev/tclsh_check.sh` (tclsh8.6 + tclsh9.0) and
//! cited in a `// tclsh:` comment. The headline facts proven while authoring
//! this file (all agree on 8.6 and 9.0):
//!   * `file join /base sub ../etc` → `/base/sub/../etc` — a portable *concat*
//!     that does NOT canonicalise away `..` (so `[file join]` earns `PATH_JOINED`,
//!     not `PATH_NORMALISED`, and does not clear W313).
//!   * `regsub -all a banana X` → `bXnXnX` — `regsub` returns the substituted
//!     *string* (a content value, not a count), so a tainted pattern is a live
//!     regex-injection vector (T103).
//!   * `eval [split $raw " "]` with `set raw "marker x"` runs `marker` — the
//!     first split element becomes the command word, so list-shaped taint still
//!     reaches T100 at `eval`.
//!   * `interp eval $i {expr 6*7}` → `42` — `interp eval` executes its script in
//!     the child interpreter (the T105 cross-interp premise).
//!   * `gets $fd line` (WITH varName) → returns the byte *count* (`2`), writing
//!     the line into `$line` — the count-return form, distinct from the
//!     content-returning `gets $fd`.
//!   * `regexp -start 2 a xaxa` → `1` — `-start` consumes its value argument, so
//!     the pattern index sits after it.
//!   * `subst {val=$x sum=[expr 2+3]}` → `val=5 sum=5` — `subst` evaluates
//!     embedded `$var` / `[cmd]`, the code-execution premise behind its T100.
//!
//! F5/iRules commands (`HTTP::*`, `IP::*`, `SSL::*`, `URI::*`, `HSL::*`,
//! `connect`, …) are NOT core-tclsh commands, so snippets that mention them
//! carry a `// f5-dialect` note — there is no tclsh proof for the command
//! itself, only the policy verdict. iRules *sources* taint under plain Tcl too
//! (they are registered globally), so generic T100–T106 source+sink tests use
//! [`D`]; iRules *sinks* (IRULE3001–3004 / 3101) only classify under [`IR`].

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::taint::{TaintColour, TaintLattice, TaintWarning, find_taint_warnings_for_cu};
use tcl_registry::model::ingress::static_context_for;

mod destructive_file_and_flow;
mod irules_sink_depth;

/// Default dialect for dialect-insensitive snippets. iRules sources still taint
/// here (registered globally), so the generic T100–T106 tests use it.
const D: &str = "tcl8.6";
/// iRules dialect — gates the IRULE3001–3004 / IRULE3101 sinks and `log` →
/// IRULE3003.
const IR: &str = "f5-irules";

/// The source a fixture is analysed as. Only `when`, `proc`, `priority` and
/// `timing` are legal at the top level of an iRule, so an iRules fixture that
/// declares no handler of its own is the body of an `HTTP_REQUEST` handler.
/// Offsets in such a fixture's warnings are shifted by [`RULE_PREFIX`].
fn rule_source(src: &str, dialect: &str) -> String {
    if dialect == IR && !src.contains("when ") {
        format!("{RULE_PREFIX}{src}\n}}")
    } else {
        src.to_owned()
    }
}

const RULE_PREFIX: &str = "when HTTP_REQUEST {\n";

/// Every `TaintWarning` the whole-unit taint pass surfaces for `src` under
/// `dialect`.
fn warns(src: &str, dialect: &str) -> Vec<TaintWarning> {
    let src = &rule_source(src, dialect);
    let registry = static_context_for(dialect).commands();
    let cu = CompilationUnit::build_for(src, registry, false);
    let dialect_opt = (!dialect.is_empty())
        .then(|| tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile());
    find_taint_warnings_for_cu(&cu, registry, dialect_opt)
}

/// [`warns`] for a unit built with the profile's invocation dialect.
fn dialect_warns(src: &str, dialect: &str) -> Vec<TaintWarning> {
    let src = &rule_source(src, dialect);
    let registry = static_context_for(dialect).commands();
    let cu = CompilationUnit::build_for_dialect(src, registry, false, dialect);
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    find_taint_warnings_for_cu(&cu, registry, Some(profile))
}

/// [`dialect_warns`] where an undefined `$fd` gets a defined channel first.
fn channel_warns(src: &str, dialect: &str) -> Vec<TaintWarning> {
    if src.contains("$fd") && !src.contains("set fd") {
        dialect_warns(&format!("set fd stdin\n{src}"), dialect)
    } else {
        dialect_warns(src, dialect)
    }
}

/// [`codes`] through [`channel_warns`].
fn channel_codes(src: &str, dialect: &str) -> Vec<String> {
    let mut out: Vec<String> = channel_warns(src, dialect)
        .iter()
        .map(|w| w.code.to_string())
        .collect();
    out.sort();
    out
}

/// [`of_code`] for a unit built with the profile's invocation dialect.
fn dialect_of_code(src: &str, dialect: &str, code: &str) -> Vec<TaintWarning> {
    dialect_warns(src, dialect)
        .into_iter()
        .filter(|w| w.code.to_string() == code)
        .collect()
}

/// [`of_code`] through [`channel_warns`].
fn channel_of_code(src: &str, dialect: &str, code: &str) -> Vec<TaintWarning> {
    channel_warns(src, dialect)
        .into_iter()
        .filter(|w| w.code.to_string() == code)
        .collect()
}

/// Sorted list of diagnostic codes.
fn codes(src: &str, dialect: &str) -> Vec<String> {
    let mut out: Vec<String> = warns(src, dialect)
        .iter()
        .map(|w| w.code.to_string())
        .collect();
    out.sort();
    out
}

/// Taint warnings of one diagnostic `code`.
fn of_code(src: &str, dialect: &str, code: &str) -> Vec<TaintWarning> {
    warns(src, dialect)
        .into_iter()
        .filter(|w| w.code.to_string() == code)
        .collect()
}

/// True when any warning of `code` names `var`.
fn has(src: &str, dialect: &str, code: &str, var: &str) -> bool {
    of_code(src, dialect, code)
        .iter()
        .any(|w| w.variable == var)
}

// Colour-mask invariants — the public `TaintColour` masks that drive every
// suppression decision. Pure lattice algebra (no tclsh analogue): asserts the
// exact membership of REDIRECT_SAFE / CRLF_SAFE / T102_SAFE / ALL so a future
// mask edit that silently widens a suppression set is caught here.
mod colour_masks {
    use super::*;

    #[test]
    fn redirect_safe_is_path_prefixed_or_normalised() {
        crate::install_surfaces();
        // IRULE3004 (open-redirect) clears only on a same-origin proof: a `/`
        // prefix or a `[file normalize]`d path.
        assert!(TaintColour::REDIRECT_SAFE.contains(TaintColour::PATH_PREFIXED));
        assert!(TaintColour::REDIRECT_SAFE.contains(TaintColour::PATH_NORMALISED));
        assert!(!TaintColour::REDIRECT_SAFE.contains(TaintColour::IP_ADDRESS));
        assert!(!TaintColour::REDIRECT_SAFE.contains(TaintColour::HTML_ESCAPED));
        assert!(!TaintColour::REDIRECT_SAFE.contains(TaintColour::TAINTED));
    }

    #[test]
    fn t102_safe_excludes_crlf_and_list_colours() {
        crate::install_surfaces();
        // Option-injection safety is purely "cannot start with `-`": CRLF_FREE,
        // LIST_CANONICAL, HTML_ESCAPED, URL_ENCODED prove nothing about the
        // leading byte and must stay out of the T102 mask.
        for c in [
            TaintColour::CRLF_FREE,
            TaintColour::LIST_CANONICAL,
            TaintColour::HTML_ESCAPED,
            TaintColour::URL_ENCODED,
            TaintColour::REGEX_LITERAL,
            TaintColour::SHELL_ATOM,
        ] {
            assert!(
                !TaintColour::T102_SAFE.contains(c),
                "{c:?} must not be T102_SAFE"
            );
        }
    }

    #[test]
    fn all_mask_contains_every_named_colour() {
        crate::install_surfaces();
        // `ALL` is the union the lattice uses as the "definitely clean" mask;
        // every declared bit must be a member.
        for c in [
            TaintColour::TAINTED,
            TaintColour::PATH_PREFIXED,
            TaintColour::NON_DASH_PREFIXED,
            TaintColour::CRLF_FREE,
            TaintColour::SHELL_ATOM,
            TaintColour::LIST_CANONICAL,
            TaintColour::REGEX_LITERAL,
            TaintColour::PATH_NORMALISED,
            TaintColour::PATH_BOUNDED,
            TaintColour::HEADER_TOKEN_SAFE,
            TaintColour::HTML_ESCAPED,
            TaintColour::URL_ENCODED,
            TaintColour::IP_ADDRESS,
            TaintColour::PORT,
            TaintColour::FQDN,
            TaintColour::PATH_JOINED,
            TaintColour::CHANNEL,
        ] {
            assert!(TaintColour::ALL.contains(c), "ALL missing {c:?}");
        }
    }
}

// Lattice join — `sanitised()` / `with()` and join edges not pinned by
// taint.rs (PATH_BOUNDED, HEADER_TOKEN_SAFE survival, the
// REDIRECT_SAFE/CRLF pair, sanitised-then-rejoin).
mod lattice_extra {
    use super::*;

    fn t(c: TaintColour) -> TaintLattice {
        TaintLattice::from_colours(TaintColour::TAINTED | c)
    }

    #[test]
    fn sanitised_clears_taint_keeps_colours() {
        crate::install_surfaces();
        let v = t(TaintColour::PATH_NORMALISED | TaintColour::PATH_BOUNDED).sanitised();
        assert!(!v.is_tainted());
        assert!(v.colours.contains(TaintColour::PATH_NORMALISED));
        assert!(v.colours.contains(TaintColour::PATH_BOUNDED));
    }

    #[test]
    fn sanitised_value_is_join_identity() {
        crate::install_surfaces();
        // After a sanitiser drops TAINTED, the value is untainted, so joining it
        // with a tainted operand must leave the tainted side's colours intact
        // (clean is the identity).
        let clean_again = t(TaintColour::HTML_ESCAPED).sanitised();
        let other = t(TaintColour::CRLF_FREE);
        assert_eq!(clean_again.join(other).colours, other.colours);
    }

    #[test]
    fn path_bounded_survives_self_join() {
        crate::install_surfaces();
        let v = t(TaintColour::PATH_NORMALISED | TaintColour::PATH_BOUNDED);
        let r = v.join(v);
        assert!(r.colours.contains(TaintColour::PATH_BOUNDED));
        assert!(r.colours.contains(TaintColour::PATH_NORMALISED));
    }

    #[test]
    fn header_token_safe_lost_against_generic() {
        crate::install_surfaces();
        let r = t(TaintColour::HEADER_TOKEN_SAFE).join(TaintLattice::tainted());
        assert!(r.is_tainted());
        assert!(!r.colours.contains(TaintColour::HEADER_TOKEN_SAFE));
    }

    #[test]
    fn redirect_pair_intersection_keeps_shared_only() {
        crate::install_surfaces();
        // PATH_PREFIXED on one edge, PATH_NORMALISED on the other → neither
        // survives the must-have intersection, so REDIRECT_SAFE is empty.
        let r = t(TaintColour::PATH_PREFIXED).join(t(TaintColour::PATH_NORMALISED));
        assert!(!r.colours.intersects(TaintColour::REDIRECT_SAFE));
    }

    #[test]
    fn with_is_monotone_add() {
        crate::install_surfaces();
        let base = TaintLattice::tainted();
        let v = base.with(TaintColour::FQDN).with(TaintColour::CRLF_FREE);
        assert!(v.colours.contains(TaintColour::FQDN));
        assert!(v.colours.contains(TaintColour::CRLF_FREE));
        assert!(v.is_tainted());
    }
}

// Source breadth — every taint-source namespace and the colour it stamps.
// Asserted at an `eval` sink (T100 fires regardless of colour) so the test
// proves "this command is a source"; the colour itself is checked via its
// suppression effect in the colour modules below.
// f5-dialect for every iRules getter; `read`/`gets`/`exec`/`socket` are core.
mod source_breadth {
    use super::*;

    /// `<src>` taints `x`, which then reaches `eval` → T100 on `x`.
    fn source_taints(src_cmd: &str) -> bool {
        let snippet = format!("set x [{src_cmd}]\neval $x");
        has(&snippet, IR, "T100", "x")
    }

    #[test]
    fn http_query_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("HTTP::query"));
    }

    #[test]
    fn http_method_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("HTTP::method"));
    }

    #[test]
    fn http_cookie_value_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("HTTP::cookie value sid"));
    }

    #[test]
    fn http_username_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("HTTP::username"));
    }

    #[test]
    fn http_password_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("HTTP::password"));
    }

    #[test]
    fn ip_remote_addr_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("IP::remote_addr"));
    }

    #[test]
    fn tcp_remote_port_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("TCP::remote_port"));
    }

    #[test]
    fn udp_payload_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("UDP::payload"));
    }

    #[test]
    fn ssl_payload_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("SSL::payload"));
    }

    #[test]
    fn ssl_cert_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("SSL::cert 0"));
    }

    #[test]
    fn ssl_sni_is_source() {
        crate::install_surfaces();
        // f5-dialect: SSL::sni carries FQDN.
        assert!(source_taints("SSL::sni"));
    }

    #[test]
    fn uri_host_is_source() {
        crate::install_surfaces();
        // f5-dialect: URI:: library getters are bare-TAINTED sources.
        assert!(source_taints("URI::host http://x/"));
    }

    #[test]
    fn uri_query_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("URI::query http://x/?a=1"));
    }

    #[test]
    fn sip_uri_is_source() {
        crate::install_surfaces();
        // f5-dialect.
        assert!(source_taints("SIP::uri"));
    }

    #[test]
    fn encoding_convertfrom_is_source() {
        crate::install_surfaces();
        // tclsh: `encoding convertfrom utf-8 $bytes` decodes attacker bytes to a
        // string — a content value. Core Tcl, subcommand-shaped source. `$bytes`
        // is bound first: tclsh errors on reading an unset variable.
        assert!(has(
            "set bytes abc\nset x [encoding convertfrom utf-8 $bytes]\neval $x",
            D,
            "T100",
            "x"
        ));
    }

    #[test]
    fn chan_read_subcommand_is_source() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: `chan read $fd` is the modern spelling of `read $fd`.
        assert!(
            channel_of_code("set x [chan read $fd]\neval $x", D, "T100")
                .iter()
                .any(|w| w.variable == "x")
        );
    }

    #[test]
    fn gets_is_a_trait_source_regardless_of_arity() {
        crate::install_surfaces();
        // tclsh: `gets $fd line` (WITH varName) returns the byte COUNT (proven:
        // `gets $fd line` → `2`), writing the line into `$line`; the getter form
        // `gets $fd` returns the line itself. The analyser classifies `gets` by
        // its `TAINT_SOURCE` *command trait*, not by arity, so it conservatively
        // taints the result of BOTH forms — over-tainting the count form is the
        // safe (no-false-negative) direction. This pins that conservative,
        // arity-agnostic source classification. Dialect build with a defined
        // channel: tclsh errors on an undefined `$fd`.
        assert!(
            channel_of_code("set n [gets $fd line]\neval $n", D, "T100")
                .iter()
                .any(|w| w.variable == "n")
        );
    }
}

// T100 code-execution sinks — the full EVALUATES_CODE / TAINT_SINK family, and
// the AssignValue-embedded-command-substitution path (`set _ [eval $x]`) that
// classifies a sink inside an assignment RHS.
//
// tclsh: eval/uplevel/subst run their argument; unbraced expr re-parses it.
mod t100_sink_family {
    use super::*;

    #[test]
    fn eval_embedded_in_assignment_rhs_fires() {
        crate::install_surfaces();
        // `set out [eval $x]` — the sink (`eval`) is a command substitution on
        // the RHS of an assignment, not a bare Call. The AssignValue branch of
        // `emit_statement_warnings` must still classify it.
        let ws = of_code("set x [read $fd]\nset out [eval $x]", D, "T100");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert_eq!(ws[0].sink_command, "eval");
    }

    #[test]
    fn subst_embedded_in_assignment_rhs_fires() {
        crate::install_surfaces();
        // tclsh: `subst {val=$x}` evaluates `$x` (and `[cmd]`); a tainted operand
        // is a code-execution vector even when subst's result is captured.
        let ws = of_code("set x [read $fd]\nset out [subst $x]", D, "T100");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert_eq!(ws[0].sink_command, "subst");
    }

    #[test]
    fn expr_braced_operand_message_mentions_coercion() {
        crate::install_surfaces();
        // A braced `expr` operand is the numeric-coercion T100 (not code-exec):
        // the message names the coercion risk, distinguishing it from eval/exec.
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code("set data [read $fd]\nset v [expr {$data * 2}]", D, "T100");
        assert_eq!(ws.len(), 1);
        assert!(ws[0].message.contains("expr"));
        assert!(ws[0].message.to_lowercase().contains("coercion"));
    }

    #[test]
    fn two_distinct_tainted_vars_in_eval_each_warn() {
        crate::install_surfaces();
        // Dedup is per-variable, not per-statement: `eval "$a $b"` flags both.
        // The channels are bound first: tclsh errors on reading an unset variable.
        let ws = of_code(
            "set f1 stdin\nset f2 stdin\nset a [read $f1]\nset b [read $f2]\neval \"$a $b\"",
            D,
            "T100",
        );
        let mut vars: Vec<String> = ws.iter().map(|w| w.variable.clone()).collect();
        vars.sort();
        vars.dedup();
        assert_eq!(vars, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn same_var_twice_in_eval_dedups_to_one() {
        crate::install_surfaces();
        // The channel is bound first: tclsh errors on reading an unset variable.
        let ws = of_code(
            "set f1 stdin\nset a [read $f1]\neval \"$a and $a\"",
            D,
            "T100",
        );
        assert_eq!(ws.iter().filter(|w| w.variable == "a").count(), 1);
    }
}

// T100 SHELL_ATOM suppression at `exec` — the registry `taint_sink_safe_colour`
// path (exec ← SHELL_ATOM). An IP/port/FQDN atom cannot word-split into a new
// exec argument, so it clears T100 at exec; generic taint does not.
// f5-dialect sources.
mod exec_shell_atom {
    use super::*;

    #[test]
    fn ip_atom_clears_exec_t100() {
        crate::install_surfaces();
        // f5-dialect: IP::client_addr augments to SHELL_ATOM → exec-safe.
        assert_eq!(
            of_code("set a [IP::client_addr]\nexec ping $a", D, "T100"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn port_atom_clears_exec_t100() {
        crate::install_surfaces();
        // f5-dialect: TCP::client_port → PORT → SHELL_ATOM.
        assert_eq!(
            of_code("set p [TCP::client_port]\nexec nc host $p", D, "T100"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn fqdn_atom_clears_exec_t100() {
        crate::install_surfaces();
        // f5-dialect: SSL::sni → FQDN → SHELL_ATOM.
        assert_eq!(
            of_code("set h [SSL::sni]\nexec host $h", D, "T100"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn generic_taint_still_fires_exec_t100() {
        crate::install_surfaces();
        // A bare `read` value has no SHELL_ATOM → exec T100 fires.
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code("set x [read $fd]\nexec sh -c $x", D, "T100");
        assert!(ws.iter().any(|w| w.variable == "x"));
    }

    #[test]
    fn exec_also_emits_t102_for_generic_taint() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // `exec` declares a `--` terminator, so a leading-`-`-capable tainted
        // value is also option injection: generic `read` → both T100 and T102.
        let cs = channel_codes("set x [read $fd]\nexec $x", D);
        assert!(cs.contains(&"T100".to_string()));
        assert!(cs.contains(&"T102".to_string()));
    }
}

// T101 output-sink position filter — `puts ?-nonewline? ?channelId? string`.
// Only the trailing content word is the sink; a tainted channel handle is not
// injectable. Exercises `sink_var_position_safe` for the `puts` case beyond the
// single taint.rs example (stdout/stderr channel literals, both tainted).
// tclsh: `puts $chan $str` writes $str to channel $chan.
mod puts_position_filter {
    use super::*;

    #[test]
    fn puts_two_arg_channel_then_content_flags_content() {
        crate::install_surfaces();
        // `puts $chan $msg` — slot 0 ($chan) is the destination, slot 1 ($msg)
        // is content. Only $msg trips T101. The channels are bound first: tclsh
        // errors on reading an unset variable.
        let ws = of_code(
            "set f1 stdin\nset f2 stdin\nset ch [read $f1]\nset msg [read $f2]\nputs $ch $msg",
            D,
            "T101",
        );
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].variable, "msg");
    }

    #[test]
    fn puts_literal_channel_tainted_content_flags() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code("set msg [read $fd]\nputs stderr $msg", D, "T101");
        assert!(ws.iter().any(|w| w.variable == "msg"));
    }

    #[test]
    fn puts_nonewline_literal_channel_tainted_content_flags() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code("set msg [read $fd]\nputs -nonewline stdout $msg", D, "T101");
        assert!(ws.iter().any(|w| w.variable == "msg"));
    }

    #[test]
    fn puts_single_arg_tainted_is_content() {
        crate::install_surfaces();
        // One-arg `puts $x` — $x is the content (default channel stdout).
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code("set x [read $fd]\nputs $x", D, "T101");
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].variable, "x");
    }
}

// T102 option-injection scan region — `-option value` consumption, the `--`
// terminator inside the arg list, and `{*}`-expansion leading words. Exercises
// `option_scan_region` / `arg_can_be_option` branches beyond taint.rs.
// tclsh: `regexp -- -foo bar` → 0 (-- ends switch scan); `regexp -start N pat …`
// consumes N as the -start value.
mod t102_scan_region {
    use super::*;

    #[test]
    fn value_option_consumes_its_argument() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: `regexp -start 0 $x subject` — `-start` consumes `0`, so the
        // tainted `$x` lands in the pattern slot (in-region) → T102.
        let ws = channel_of_code("set x [read $fd]\nregexp -start 0 $x subject", D, "T102");
        assert!(ws.iter().any(|w| w.variable == "x"));
    }

    #[test]
    fn terminator_in_arg_list_ends_scan() {
        crate::install_surfaces();
        // `regexp -nocase -- $x subject` — `--` ends switch scanning, so $x is a
        // definite positional (pattern), not an option. No T102.
        let source = "set x [read $fd]\nregexp -nocase -- $x subject";
        assert_eq!(
            channel_of_code(source, D, "T102"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        let control = format!("{source}\nregexp $x subject match");
        assert!(
            channel_of_code(&control, D, "T102")
                .iter()
                .any(|warning| warning.variable == "x" && warning.sink_command.contains("regexp"))
        );
    }

    #[test]
    fn brace_star_expansion_is_option_capable() {
        crate::install_surfaces();
        // `{*}$x` could expand to a leading `-switch`, so it is in the option
        // scan region → T102.
        let ws = of_code("set x [read $fd]\nregexp {*}$x subject", D, "T102");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
    }

    #[test]
    fn literal_positional_before_tainted_subject_ends_scan() {
        crate::install_surfaces();
        // `regexp {fixed} $subject` — the literal `{fixed}` pattern is a definite
        // positional that ends scanning, so the later tainted subject is safe.
        let source = "set s [read $fd]\nregexp {fixed} $s";
        assert_eq!(
            channel_of_code(source, D, "T102"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        let control = format!("{source}\nregexp $s subject match");
        assert!(
            channel_of_code(&control, D, "T102")
                .iter()
                .any(|warning| warning.variable == "s" && warning.sink_command.contains("regexp"))
        );
    }

    #[test]
    fn exec_option_flag_then_tainted_command_warns() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // `exec` declares a `--` terminator with no-value option flags
        // (`-ignorestderr`, `-keepnewline`). A tainted word after such a flag is
        // still in the option-scan region → T102.
        let ws = channel_of_code("set x [read $fd]\nexec -ignorestderr $x", D, "T102");
        assert!(ws.iter().any(|w| w.variable == "x"));
        assert!(ws[0].sink_command.contains("exec"));
    }

    #[test]
    fn exec_with_terminator_clean_for_t102() {
        crate::install_surfaces();
        // `exec -- $x` ends switch scanning, so `$x` cannot be a switch → no
        // T102 (the T100 code-exec sink is a separate concern, not asserted here).
        assert_eq!(
            of_code("set x [read $fd]\nexec -- $x", D, "T102"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }
}

// T103 regexp-pattern injection — `regexp` AND `regsub` (both PatternType::Regex),
// the `-start`-consumes-value pattern index, and the REGEX_LITERAL suppression
// via the four quote spellings. taint.rs covers `regexp`; this adds
// `regsub`, the pattern-index skip, and the quote-family suppressors.
//
// tclsh: `regsub -all a banana X` → `bXnXnX` (regsub returns the substituted
// string, so a tainted pattern is a live regex-injection vector).
mod t103_regsub_and_quotes {
    use super::*;

    #[test]
    fn regsub_tainted_pattern_warns() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: regsub's first positional is the regex pattern; tainted → T103.
        let ws = channel_of_code("set x [read $fd]\nregsub $x subject {}", D, "T103");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert_eq!(ws[0].variable, "x");
        assert!(ws[0].sink_command.contains("regsub"));
    }

    #[test]
    fn regsub_all_flag_then_tainted_pattern_warns() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // `-all` is a no-value switch; the pattern is the next positional.
        let ws = channel_of_code("set x [read $fd]\nregsub -all $x subject repl", D, "T103");
        assert!(ws.iter().any(|w| w.variable == "x"));
    }

    #[test]
    fn regsub_tainted_replacement_is_not_t103() {
        crate::install_surfaces();
        // The replacement (slot after pattern) is not a pattern position → no
        // T103 on a tainted replacement when the pattern is literal.
        assert_eq!(
            of_code("set r [read $fd]\nregsub -all {x} subject $r", D, "T103"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    /// The metacharacter-escaping substitution the T103 quick fix inserts.
    /// tclsh 8.6 and 9.0: `a.b\\d` -> `a\\.b\\\\d`, matching only itself.
    const QUOTE_HELPER: &str = "namespace eval regex {}\n\
        proc regex::quote {str} { regsub -all {[][{}()*+?.\\\\^$|]} $str {\\\\&} }\n";

    #[test]
    fn quoting_regsub_suppresses_t103() {
        crate::install_surfaces();
        assert_eq!(
            channel_of_code(
                "set x [read $fd]\nset q [regsub -all {[][{}()*+?.\\\\^$|]} $x {\\\\&}]\nregexp $q subject",
                D,
                "T103",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn defined_quote_helper_suppresses_t103() {
        crate::install_surfaces();
        assert_eq!(
            channel_of_code(
                &format!("{QUOTE_HELPER}set x [read $fd]\nregexp -- [::regex::quote $x] subject"),
                D,
                "T103",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn an_undefined_quote_name_demurs() {
        crate::install_surfaces();
        // tclsh: `regex::quote` is `invalid command name` before the match runs;
        // unseen code may still define it, so neither verdict is proved.
        assert_eq!(
            channel_of_code(
                // #2427: an autoload index entry keeps the undefined quote command unbounded.
                "set ::auto_index(regex::quote) {source lib.tcl}\nset x [read $fd]\nregexp -- [regex::quote $x] subject",
                D,
                "T103",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn a_class_without_backslash_does_not_quote() {
        crate::install_surfaces();
        // tclsh: `\\d` survives this class as a digit class escape.
        assert_ne!(
            channel_of_code(
                "set x [read $fd]\nset q [regsub -all {[][(){}.*+?^$\\|]} $x {\\\\&}]\nregexp $q subject",
                D,
                "T103",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn a_literal_ampersand_substitution_does_not_quote() {
        crate::install_surfaces();
        // tclsh: `{\\&}` replaces each metacharacter with `&`: `a.b` -> `a&b`.
        assert_ne!(
            channel_of_code(
                "set x [read $fd]\nset q [regsub -all {[][{}()*+?.\\\\^$|]} $x {\\&}]\nregexp $q subject",
                D,
                "T103",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn regexp_start_consumes_value_pattern_after_warns() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: `regexp -start 2 a xaxa` → `1`; `-start` consumes its value, so
        // the tainted pattern after it is still the pattern slot → T103.
        let ws = channel_of_code("set x [read $fd]\nregexp -start 2 $x xaxa", D, "T103");
        assert!(ws.iter().any(|w| w.variable == "x"));
    }
}

// T104 SSRF / network-address sinks — `socket` (slots 0,1), `http::geturl`
// (slot 0), and iRules `connect` (empty positions ⇒ any tainted arg). Exercises
// the `taint_network_sink_args` position filter and the IP/PORT/FQDN clearance.
// `socket` is core tclsh; `connect` is f5-dialect.
mod t104_network_sinks {
    use super::*;

    #[test]
    fn socket_host_slot_generic_taint_warns() {
        crate::install_surfaces();
        let ws = of_code("set h [read $fd]\nsocket $h 80", D, "T104");
        assert!(ws.iter().any(|w| w.variable == "h"));
    }

    #[test]
    fn socket_port_slot_generic_taint_warns() {
        crate::install_surfaces();
        // Slot 1 is also a network-address slot per `taint_network_sink_args=[0,1]`.
        let ws = of_code("set p [read $fd]\nsocket localhost $p", D, "T104");
        assert!(ws.iter().any(|w| w.variable == "p"));
    }

    #[test]
    fn socket_validated_ip_host_clears_but_generic_port_warns() {
        crate::install_surfaces();
        // f5-dialect host: IP::client_addr (IP_ADDRESS) clears T104 in slot 0;
        // a generic `read` port in slot 1 still warns.
        let ws = of_code(
            "set a [IP::client_addr]\nset p [read $fd]\nsocket $a $p",
            D,
            "T104",
        );
        assert!(ws.iter().any(|w| w.variable == "p"));
        assert!(!ws.iter().any(|w| w.variable == "a"));
    }

    #[test]
    fn socket_validated_port_clears_slot_one() {
        crate::install_surfaces();
        // f5-dialect: TCP::client_port (PORT) clears T104 in the port slot; the
        // generic host still warns.
        let ws = of_code(
            "set p [TCP::client_port]\nset h [read $fd]\nsocket $h $p",
            D,
            "T104",
        );
        assert!(ws.iter().any(|w| w.variable == "h"));
        assert!(!ws.iter().any(|w| w.variable == "p"));
    }

    #[test]
    fn socket_option_value_not_in_positional_slot() {
        crate::install_surfaces();
        // `socket -myaddr 1.2.3.4 $h 80` — the `-myaddr` value is consumed, so
        // the positional slot 0 is `$h`. Only `$h` warns (the literal `1.2.3.4`
        // option value is not a tainted var anyway, but this pins the
        // option-skipping in `positional_arg_strings`).
        let ws = of_code("set h [read $fd]\nsocket -myaddr 1.2.3.4 $h 80", D, "T104");
        assert!(ws.iter().any(|w| w.variable == "h"));
    }

    #[test]
    fn http_geturl_url_slot_warns() {
        crate::install_surfaces();
        // tcllib `http::geturl` — slot 0 (the URL) is the SSRF vector. tclsh has
        // no `http::geturl` until `package require http`, and errors on an
        // undefined `$fd`.
        let ws = of_code(
            "package require http\nset fd stdin\nset u [read $fd]\nhttp::geturl $u",
            D,
            "T104",
        );
        assert!(ws.iter().any(|w| w.variable == "u"));
    }

    #[test]
    fn http_geturl_fqdn_clears() {
        crate::install_surfaces();
        // f5-dialect source: an SSL::sni FQDN clears T104.
        assert_eq!(
            of_code("set s [SSL::sni]\nhttp::geturl $s", D, "T104"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn irules_connect_any_arg_warns() {
        crate::install_surfaces();
        // Dialect build: a standalone unit without an invocation dialect stays opaque.
        // f5-dialect: `connect` declares `taint_network_sink_args=()` (empty
        // positions ⇒ no slot filter), so any tainted argument is SSRF.
        let ws = dialect_of_code("set h [HTTP::header Host]\nconnect $h", IR, "T104");
        assert!(ws.iter().any(|w| w.variable == "h"));
        assert!(ws[0].sink_command.contains("connect"));
    }
}

// T105 cross-interpreter eval — `interp eval` AND `interp invokehidden`, plus
// the literal-`[list <known-cmd>]` head suppression vs the propagated-list case.
// tclsh: `interp eval $i {expr 6*7}` → 42 (runs in the child).
mod t105_cross_interp {
    use super::*;

    #[test]
    fn interp_eval_tainted_script_warns() {
        crate::install_surfaces();
        let ws = of_code("set x [read $fd]\ninterp eval child $x", D, "T105");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert_eq!(ws[0].variable, "x");
        assert_eq!(ws[0].sink_command, "interp eval");
    }

    #[test]
    fn interp_invokehidden_tainted_warns() {
        crate::install_surfaces();
        let ws = of_code("set x [read $fd]\ninterp invokehidden child $x", D, "T105");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert_eq!(ws[0].sink_command, "interp invokehidden");
    }

    #[test]
    fn interp_eval_literal_list_known_cmd_head_suppressed() {
        crate::install_surfaces();
        // `interp eval child [list puts $x]` — the constructed list's command
        // word is the literal known command `puts`, so the tainted `$x` is a
        // quoted argument, not the command word. No T105.
        assert_eq!(
            of_code(
                "set x [read $fd]\ninterp eval child [list puts $x]",
                D,
                "T105"
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn interp_eval_propagated_plain_var_warns() {
        crate::install_surfaces();
        // `set l [list $x]; interp eval child $l` — the `[list]` head suppression
        // requires a *literal* `[list <known-cmd>]` at the call site, invisible
        // through a propagated variable. `$l` is plain tainted (the `list`
        // command stamps no LIST_CANONICAL colour) → T105 fires.
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code(
            "set x [read $fd]\nset l [list $x]\ninterp eval child $l",
            D,
            "T105",
        );
        assert!(ws.iter().any(|w| w.variable == "l"));
    }

    #[test]
    fn interp_eval_subcommand_only_other_subcommands_clean() {
        crate::install_surfaces();
        // `interp share`/`interp delete` are not in `taint_interp_eval_subcommands`
        // → no T105 even with a tainted argument.
        assert_eq!(
            of_code("set x [read $fd]\ninterp share {} $x child", D, "T105"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }
}

// T106 double-encode — every encoder family (URL via URI::encode /
// URI::encode_component / URI::escape, HTML via HTML::encode / html_encode /
// html_escape, regex via the four quote spellings) re-applied to its own
// already-stamped colour. taint.rs covers URI::encode; this adds the
// sibling spellings and the message label.
// f5-dialect for URI::/HTML::; regex quotes are core/tcllib.
mod t106_double_encode_breadth {
    use super::*;

    #[test]
    fn uri_encode_component_double_warns() {
        crate::install_surfaces();
        // f5-dialect.
        let ws = of_code(
            "set x [HTTP::query]\nset a [URI::encode_component $x]\nset b [URI::encode_component $a]",
            IR,
            "T106",
        );
        assert!(ws.iter().any(|w| w.variable == "a"));
    }

    #[test]
    fn uri_escape_double_warns() {
        crate::install_surfaces();
        // f5-dialect.
        let ws = of_code(
            "set x [HTTP::query]\nset a [URI::escape $x]\nset b [URI::escape $a]",
            IR,
            "T106",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
    }

    #[test]
    fn url_then_url_via_mixed_spellings_warns() {
        crate::install_surfaces();
        // URI::encode stamps URL_ENCODED; URI::escape's double-encode colour is
        // also URL_ENCODED → re-encoding across spellings is still T106.
        let ws = of_code(
            "set x [HTTP::query]\nset a [URI::encode $x]\nset b [URI::escape $a]",
            IR,
            "T106",
        );
        assert!(ws.iter().any(|w| w.variable == "a"));
    }

    #[test]
    fn html_encode_double_warns_with_label() {
        crate::install_surfaces();
        // f5-dialect: the T106 message labels the prior encoding "HTML-escaped".
        let ws = of_code(
            "set x [HTTP::query]\nset a [HTML::encode $x]\nset b [HTML::encode $a]",
            IR,
            "T106",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert!(ws[0].message.contains("HTML-escaped"));
    }

    #[test]
    fn html_escape_alias_double_warns() {
        crate::install_surfaces();
        // f5-dialect: `html_escape` alias carries the same HTML_ESCAPED colour.
        let ws = of_code(
            "set x [HTTP::query]\nset a [html_escape $x]\nset b [html_escape $a]",
            IR,
            "T106",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
    }

    #[test]
    fn requoting_regsub_double_warns_with_label() {
        crate::install_surfaces();
        // Re-quoting a regex-escaped value escapes its backslashes again →
        // T106, labelled "regex-escaped". tclsh 8.6 and 9.0: one pass turns
        // `a.b` into `a\.b`, a second into `a\\\.b`.
        let ws = channel_of_code(
            "set x [read $fd]\n\
             set a [regsub -all {[][{}()*+?.\\\\^$|]} $x {\\\\&}]\n\
             set b [regsub -all {[][{}()*+?.\\\\^$|]} $a {\\\\&}]",
            D,
            "T106",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert!(ws[0].message.contains("regex-escaped"));
    }

    #[test]
    fn single_encode_is_not_double() {
        crate::install_surfaces();
        // f5-dialect: one pass through the encoder is fine — T106 needs the
        // colour already present on the input.
        assert_eq!(
            of_code("set x [HTTP::query]\nset a [URI::encode $x]", IR, "T106",),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn url_encode_then_html_encode_is_not_double() {
        crate::install_surfaces();
        // Different colours: URL_ENCODED input into an HTML encoder is a
        // different transform, not a re-encode → no T106.
        assert_eq!(
            of_code(
                "set x [HTTP::query]\nset a [URI::encode $x]\nset b [HTML::encode $a]",
                IR,
                "T106",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }
}
