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

use super::*;

fn min(src: &str) -> String {
    let registry = CommandRegistry::build_default();
    minify_tcl(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &registry,
    )
}

/// A `${…}` whose name is not a bare `$name` word may never shed its
/// braces, whatever follows it: `${a{b}c}` reads the variable `a{b}c`,
/// while `$a{b}c` reads `a` and appends the literal `{b}c`.
///
/// Found while pinning the plumb above — minify dropped the braces
/// because it only asked whether the *next* token would extend the
/// reference, never whether the name itself could be written bare.

/// The **plumb**: minify must take the `${…}` rule from the document's
/// own dialect, not a constant. A quoted `"${a{b}c}"` may shed its
/// quotes on 9.x (the whole word is one variable reference) but not on
/// 8.x, where the reference stops at the first `}` and the residual `c}`
/// is a bare brace.

/// Minify decides whether a quoted word may drop its
/// quotes by checking for braces left over after `${…}` references are
/// removed, so the removal must use the document's own `${…}` close
/// rule.
///
/// Oracle: `puts ${a{b}c}` prints `NINE` on tclsh 9.0.4 (the whole thing
/// is one reference, so nothing brace-like remains) and `EIGHTc}` on
/// 8.6.16 (the reference ends at the first `}` and the residual `c}`
/// really is a bare brace).
#[test]
fn braced_var_stripping_follows_the_documents_release() {
    use tcl_dialect::BracedVarStyle;
    // 9.x: one reference, nothing left behind.
    assert_eq!(
        strip_braced_var_refs("${a{b}c}", BracedVarStyle::Tcl9Nesting),
        ""
    );
    // 8.x: the reference is `${a{b}`, so `c}` survives as a bare brace.
    assert_eq!(
        strip_braced_var_refs("${a{b}c}", BracedVarStyle::FirstClose),
        "c}"
    );
    // …which is exactly what decides whether the quotes may go.
    assert!(can_strip_quotes("${a{b}c}", BracedVarStyle::Tcl9Nesting));
    assert!(!can_strip_quotes("${a{b}c}", BracedVarStyle::FirstClose));
}

/// The `$var` reader behind constant folding and the live-name sweep
/// splits the same bytes at the same release-dependent point.
#[test]
fn parse_var_ref_reads_braced_names_by_the_documents_release() {
    use tcl_dialect::BracedVarStyle;
    let text = "${a{b}c}";
    assert_eq!(
        parse_var_ref(text, 0, BracedVarStyle::Tcl9Nesting),
        (8, Some("a{b}c"))
    );
    assert_eq!(
        parse_var_ref(text, 0, BracedVarStyle::FirstClose),
        (6, Some("a{b"))
    );
    // An unterminated `${` yields no name under either rule.
    assert_eq!(
        parse_var_ref("${abc", 0, BracedVarStyle::Tcl9Nesting),
        (1, None)
    );
}

/// `minify_body`'s recursive
/// descent (shared with `render_command`, `reconstruct_arg`/
/// `reconstruct_raw`, `minify_switch_case_list`, `minify_lambda_literal`,
/// `compress_expr`/`tokenise_expr`) is capped at `MAX_MINIFY_DEPTH`
/// (128), mirroring `formatting::engine`'s `MAX_FORMAT_DEPTH` and the
/// same empirical crash-range reasoning documented there (this
/// recursion's per-level shape is close enough not to warrant a
/// separate calibration run). 2000 is comfortably past the cap; the
/// assertion is that minifying returns at all, not what it returns.

/// A moderately nested body (well under `MAX_MINIFY_DEPTH`) still
/// minifies normally — the safety net must not fire on realistic
/// nesting depths.

fn check(input: &str, expected: &str) {
    let got = min(input);
    assert_eq!(
        got, expected,
        "\ninput:    {input:?}\ngot:      {got:?}\nexpected: {expected:?}"
    );
}

fn min_dialect(src: &str, dialect: &'static tcl_dialect::DialectProfile) -> String {
    let registry = CommandRegistry::build_default();
    minify_tcl(src, dialect, &registry)
}

fn min_compact(src: &str) -> String {
    let registry = CommandRegistry::build_default();
    minify_tcl_compact(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        false,
        &registry,
    )
    .0
}

fn min_compact_isolated(src: &str) -> String {
    let registry = CommandRegistry::build_default();
    minify_tcl_compact(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        true,
        &registry,
    )
    .0
}

#[test]
fn unminify_error_round_trips_via_symbol_map() {
    // The compact tier renames nothing until a shared rename planner exists,
    // so the map an earlier minification would have reported is built here.
    let mut sym = SymbolMap::default();
    sym.procs.insert("greet".to_owned(), "a".to_owned());
    sym.variables.insert(
        "::greet".to_owned(),
        BTreeMap::from([("name".to_owned(), "a".to_owned())]),
    );
    // Procs win the bare-name reverse entry, so `a` -> `greet`.
    assert_eq!(
        unminify_error("can't read \"a\": no such variable", &sym),
        "can't read \"greet\": no such variable",
    );
    assert_eq!(
        unminify_error("invalid command name \"a\"", &sym),
        "invalid command name \"greet\"",
    );
}

#[test]
fn remap_line_references_maps_proportionally() {
    let orig = "proc f {} {\n    set x 1\n    set y 2\n    set z 3\n}\n";
    let mini = "proc f {} {set x 1;set y 2;set z 3}";
    // min_commands = 3; line 2 -> proportional original line 3.
    assert_eq!(
        remap_line_references("error at line 2", mini, orig),
        "error at line 3 (minified line 2)",
    );
}

#[test]
fn remap_line_references_procline_single_pass() {
    let orig = "proc f {} {\n    set x 1\n    set y 2\n    set z 3\n}\n";
    let mini = "proc f {} {set x 1;set y 2;set z 3}";
    // Single pass: line 3 -> 5.
    assert_eq!(
        remap_line_references("(procedure \"f\" line 3)", mini, orig),
        "(procedure \"f\" line 5, minified line 3)",
    );
}

#[test]
fn unminify_error_parse_round_trip() {
    let mut sym = SymbolMap::default();
    sym.procs.insert("greet".to_owned(), "a".to_owned());
    let text = sym.format();
    let parsed = SymbolMap::parse(&text);
    assert_eq!(parsed.procs.get("greet").map(String::as_str), Some("a"));
    assert_eq!(
        unminify_error("calling $a now", &parsed),
        "calling $greet now"
    );
}

fn agg(src: &str) -> String {
    let registry = CommandRegistry::build_default();
    minify_tcl_aggressive(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        false,
        &registry,
    )
    .source
}

/// The quoted word embeds a command substitution whose own
/// argument is quoted. The shared close-quote scanner skips the whole
/// `[…]`, so no edit is ever anchored on the inner `"b"` — a scanner
/// stopping there would splice a replacement over `"a[string toupper "`
/// and leave `b"] $x"` dangling.

/// The multiline shape: the `]` sitting in a command-position comment
/// inside the substitution is inert in C Tcl (verified against tclsh
/// 8.6/9.0), so the quoted word runs to the final `"`.  A scanner that
/// stopped at that `]` would report the quote opening the inner `"b"` as
/// the closer, and any fold edge anchored there would splice over the
/// middle of valid source.

#[test]
fn string_alias_reference_preserves_original_six_provider_suffix_values() {
    // Controlled original providers: experiments/name-handling/results/minifier-alias-reference/oracles/controlled,
    // manifest 756df4fa5b54ea09a6c2310da741cfc215a94a4481b4a8e972c5f23179e0461b.
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).unit_profile();
        let config = LexerConfig::for_profile(Some(profile));
        for (suffix, braced) in [
            ("::tail", true),
            (":tail", false),
            ("x", true),
            ("(k)", true),
            ("é", dialect == "jim"),
        ] {
            let source = format!("ALIAS{suffix}");
            let fragment = StringLiteralFragment {
                span: Span::new(0, u32::try_from(source.len()).unwrap()),
                text: source.clone(),
                config,
                following_end: source.len(),
            };
            let expected = if braced { "${a}" } else { "$a" };
            assert_eq!(
                alias_string_reference(&source, &fragment, 0, 5, "a", "ALIAS").as_deref(),
                Some(expected),
                "{dialect}: {suffix}",
            );
        }
    }
}

#[test]
fn string_alias_reference_rejects_escaped_insertion_and_split_unicode() {
    let config = LexerConfig::for_profile(Some(tcl_dialect::DialectProfile::plain_tcl()));
    for (source, start, end, value) in [(r"\ALIAS!", 1, 6, "ALIAS"), ("éALIAS!", 1, 7, "ALIAS")] {
        let fragment = StringLiteralFragment {
            span: Span::new(0, u32::try_from(source.len()).unwrap()),
            text: source.to_owned(),
            config,
            following_end: source.len(),
        };
        assert!(alias_string_reference(source, &fragment, start, end, "a", value).is_none());
    }
}

/// `!($a < $b)` is not `$a >= $b` when an operand may be NaN
/// (`expr {!(NaN < 1)}` is 1, `expr {NaN >= 1}` is 0). The minifier rewrites
/// source text with no type information, so it can never prove an operand
/// NaN-free and must leave the ordered four alone — the parenthesised form
/// survives verbatim even though inverting would be shorter.

/// The string and membership operators never compare numerically, so no NaN
/// rule reaches them and their inversions remain available.

/// Shared TIP 461 word-operator spellings retain canonical spacing.

/// `apply`'s lambda-literal argument (`ArgRole::LambdaLiteral`,
/// not `Body`) must have its real body element minified — not the whole
/// `{argList} {body}` blob re-segmented as one script (which misreads
/// the parameter word as a command name and never reaches the real
/// body, leaving comments / extra whitespace inside it untouched). The
/// parameter-list element itself stays verbatim, matching how a plain
/// `proc` parameter list is never specially minified either.

/// A bare body element's backslash
/// escape must be decoded before minification, not pasted through raw —
/// `puts\ hi`'s real runtime body is the two-word command `puts hi`, and
/// the minified output must preserve that (not keep the backslash, which
/// would change what `apply` actually runs).

/// A multi-word parameter list is itself a *nested* list element
/// (`{x y}`) — reassembling it without its own braces would collapse it
/// into separate top-level elements and corrupt the lambda's arity.

// Keyword abbreviations.
//
// tclsh ground truth (8.6.16): `string le abc` → `3`, `string eq a a` → `1`,
// `lsearch -noc {A b} a` → `0`; `string l abc` → `unknown or ambiguous
// subcommand "l"`, so an ambiguous prefix must never be emitted.
mod abbreviations {
    use super::*;

    fn aggressive(src: &str) -> String {
        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        minify_tcl_aggressive(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            registry,
        )
        .source
    }

    fn aggressive_no_abbrev(src: &str) -> String {
        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        minify_tcl_aggressive_with(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            registry,
            false,
        )
        .source
    }

    // tclsh-proof (8.6.16): `string equal -n ABC abc` -> 1 -- `-n` is the
    // minimal unique prefix in `string equal`'s two-option table
    // (`-nocase`, `-length`).
}

/// Minification must resolve a command head's *effective
/// identity*, not its written spelling.
///
/// A body-role argument is re-minified as the script it is (comments
/// stripped, whitespace collapsed); an unrecognised command's braced word
/// is emitted verbatim.  That difference is the witness.
///
/// tclsh oracle (8.6.16 and 9.0.4, byte-identical): `interp alias {} maybe
/// {} if` makes `maybe` run `if`; `rename if maybe` moves it and leaves
/// `if` gone; a top-level `proc if …` takes the name over.
fn body_was_minified(src: &str) -> bool {
    !min(src).contains("# c")
}

const BODY_CALL: &str = " {$x} {\n    # c\n    puts a\n}\n";

/// The aggressive tier's keyword-abbreviation phase reads the resolved
/// head too: the subcommand table it shortens against belongs to the
/// command the head *is*.

/// The aggressive tier's rename-*barrier* scan reads the resolved head:
/// `upvar`'s "aliases the caller's frame" trait bars local-name compaction
/// in every scope, and that trait belongs to the command a head *is*.
///
/// The witness is whether `set local 1` survives: barred, the local keeps
/// its name; unbarred, it compacts to a single letter.

#[test]
fn report_scope_collisions_preserve_every_selected_mapping() {
    let mut map = SymbolMap::default();
    let first = BTreeMap::from([("longfirst".to_owned(), "a".to_owned())]);
    let second = BTreeMap::from([("longsecond".to_owned(), "b".to_owned())]);
    record_variable_report(&mut map, "::same", first.clone());
    record_variable_report(&mut map, "::same [source 2]", second.clone());
    record_variable_report(&mut map, "::same", second.clone());
    assert_eq!(map.variables.len(), 3);
    assert_eq!(map.variables["::same"], first);
    assert_eq!(map.variables["::same [source 2]"], second);
    assert_eq!(map.variables["::same [source 3]"], second);
}
