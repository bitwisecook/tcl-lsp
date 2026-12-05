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
use tcl_ide_tokens::SemanticTokens;
use tcl_ide_tokens::semantic_tokens::standalone_token_analysis;
use tcl_ide_tokens::semantic_tokens::{TokenAnalysis, TokenHighlighter};
fn reg() -> CommandRegistry {
    CommandRegistry::build_default()
}
fn token_kind(name: &str) -> u32 {
    u32::try_from(
        legend_token_types()
            .iter()
            .position(|item| *item == name)
            .unwrap(),
    )
    .unwrap()
}
fn kinds(
    src: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> Vec<u32> {
    full(src, dialect, registry.facts())
        .data
        .chunks(5)
        .map(|c| c[3])
        .collect()
}

fn decode(
    src: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> Vec<(u32, u32, u32)> {
    let st = full(src, dialect, registry.facts());
    let mut line = 0u32;
    let mut col = 0u32;
    let mut out = Vec::new();
    for c in st.data.chunks(5) {
        let (dl, dc, len) = (c[0], c[1], c[2]);
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.push((line, col, len));
    }
    out
}

fn decode_full(
    src: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> Vec<(u32, u32, u32, u32, u32)> {
    let st = full(src, dialect, registry.facts());
    let mut line = 0u32;
    let mut col = 0u32;
    let mut out = Vec::new();
    for c in st.data.chunks(5) {
        let (dl, dc, len, kind, mods) = (c[0], c[1], c[2], c[3], c[4]);
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.push((line, col, len, kind, mods));
    }
    out
}

fn decode_semantic(st: &SemanticTokens) -> Vec<(u32, u32, u32, u32, u32)> {
    let mut line = 0u32;
    let mut col = 0u32;
    let mut out = Vec::new();
    for c in st.data.chunks(5) {
        let (dl, dc, len, kind, mods) = (c[0], c[1], c[2], c[3], c[4]);
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.push((line, col, len, kind, mods));
    }
    out
}

#[test]
fn lsearch_regexp_pattern_uses_the_registry_selected_language() {
    super::super::install_surfaces();
    let ks = kinds("lsearch -regexp {a b} {a+}\n", tcl(), &reg());
    assert!(ks.contains(&(token_kind("regexp"))), "{ks:?}");
    // The default glob form must not acquire regex subtokens merely
    // because lsearch also supports -regexp.
    let glob = kinds("lsearch {a b} {a+}\n", tcl(), &reg());
    assert!(!glob.contains(&(token_kind("regexp"))), "{glob:?}");
}

#[test]
fn lsearch_pattern_tokens_abstain_for_invalid_profiled_option_prefixes() {
    super::super::install_surfaces();
    // A dash-prefixed word inside lsearch's outer option scan is not a
    // positional list operand when it cannot resolve in that release.
    // In each invalid call the old fallback would put the regex override
    // on `{a+}`; the registry must instead abstain entirely.
    let registry = reg();
    let kinds_at_claimed_pattern = |source: &str, dialect: &str| {
        let claimed_pattern = u32::try_from(source.find("a+").expect("claimed pattern")).unwrap();
        let tokens = full(
            source,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            registry.facts(),
        );
        let mut line = 0u32;
        let mut column = 0u32;
        tokens
            .data
            .chunks(5)
            .filter_map(|chunk| {
                if chunk[0] > 0 {
                    line += chunk[0];
                    column = chunk[1];
                } else {
                    column += chunk[1];
                }
                (line == 0 && column <= claimed_pattern && claimed_pattern < column + chunk[2])
                    .then_some(chunk[3])
            })
            .collect::<Vec<_>>()
    };

    for (dialect, option) in [("tcl8.6", "-str"), ("tcl9.0", "-st"), ("tcl9.0", "--")] {
        let source = format!("lsearch -regexp {option} {{a+}} {{a b}} x\n");
        let kinds = kinds_at_claimed_pattern(&source, dialect);
        assert!(
            !kinds.contains(&(token_kind("regexp"))),
            "{dialect} {option} is invalid inside the option scan: {kinds:?}"
        );
    }

    // Tcl 9's unique -str abbreviation does consume its stride value,
    // so the real final pattern remains regex-classified.
    let source = "lsearch -regexp -str 2 {a b} {a+}\n";
    let kinds = kinds_at_claimed_pattern(source, "tcl9.0");
    assert!(
        kinds.contains(&(token_kind("regexp"))),
        "tcl9.0 must parse -str as -stride: {kinds:?}"
    );
}

#[test]
fn regex_pattern_with_substitution_splits_regex_and_tcl() {
    super::super::install_surfaces();
    // `regexp "abc$var.*" $s` — literal `abc` / `.*` sub-tokenise as
    // regex, but `$var` stays a Tcl variable (Tcl resolves it before
    // regexp runs), with no overlap.
    let toks = decode_full("regexp \"abc$var.*\" $s\n", tcl(), &reg());
    assert!(
        toks.iter()
            .any(|(_, _, _, k, _)| *k == token_kind("variable")),
        "expected $var as a variable; got {toks:?}"
    );
    assert!(
        !toks
            .iter()
            .any(|(_, _, _, k, _)| *k == token_kind("regexpQuantifier")),
        "a substituted value can open a bracket expression around the star: {toks:?}"
    );
    // No overlaps.
    let simple = decode("regexp \"abc$var.*\" $s\n", tcl(), &reg());
    for w in simple.windows(2) {
        let (l0, c0, len0) = w[0];
        let (l1, c1, _) = w[1];
        if l0 == l1 {
            assert!(c1 >= c0 + len0, "overlap; toks={simple:?}");
        }
    }
    // `regexp "$only" $s` — a bare-substitution pattern is just a
    // variable, not a regex anchor.
    let toks = decode_full("regexp \"$only\" $s\n", tcl(), &reg());
    assert!(
        !toks
            .iter()
            .any(|(_, _, _, k, _)| *k == token_kind("regexpAnchor")),
        "the `$` must not be a regex anchor; got {toks:?}"
    );
}

#[test]
fn regex_source_variable_highlights_def_site_literal() {
    use tcl_unit::compilation_unit::CompilationUnit;
    super::super::install_surfaces();
    let registry = release_reg("tcl9.0");
    // The subject is bound: reading an unset `$s` raises before `regexp`
    // runs, so the pattern would never be used.
    let src = "set my_re \".*abc\"\nset s subject\nregexp $my_re $s\n";
    // Without a CompilationUnit the `set` value is a plain string.
    let plain = decode_full(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        &registry,
    );
    assert!(
        !plain
            .iter()
            .any(|&(l, _, _, k, _)| l == 0 && k == token_kind("regexpQuantifier")),
        "no regex tokens without a CU; got {plain:?}"
    );
    // With a CU, the `.*abc` literal at the `set` reads as a regex.
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let st = TokenHighlighter::default().full(
        src,
        Some(&cu),
        TokenAnalysis::Standalone(&standalone_token_analysis(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            registry.facts(),
        )),
    );
    let toks = decode_semantic(&st);
    assert!(
        toks.iter()
            .any(|&(l, _, _, k, _)| l == 0 && k == token_kind("regexpQuantifier")),
        "expected the `*` from the def-site literal as a regex quantifier; got {toks:?}"
    );
    // No overlaps introduced.
    for w in toks.windows(2) {
        let (l0, c0, len0, _, _) = w[0];
        let (l1, c1, _, _, _) = w[1];
        if l0 == l1 {
            assert!(c1 >= c0 + len0, "overlap; toks={toks:?}");
        }
    }
}

/// A regex literal bound to a variable is retagged at its definition in
/// every kind of body the unit lowers on its own: a method, a
/// `namespace eval` script and an `apply` lambda. Runs under Tcl 9.0; the
/// rule does not differ between releases.
#[test]
fn regex_source_literal_is_retagged_in_every_body_kind() {
    use tcl_unit::compilation_unit::CompilationUnit;
    super::super::install_surfaces();
    let registry = release_reg("tcl9.0");
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    for (body, src) in [
        // Rooted calls: TclOO selects the receiver's private namespace at
        // run time, where a relative command may be shadowed.
        (
            "method",
            "oo::class create C {\n  method m {s} {\n    ::set re \".*x\"\n    ::regexp $re $s\n  }\n}\n",
        ),
        // The subject is bound, so the `regexp` call is reached.
        (
            "namespace eval",
            "namespace eval ::ns {\n  set s subject\n  set re \".*x\"\n  regexp $re $s\n}\n",
        ),
        (
            "apply lambda",
            "apply {{s} {\n  set re \".*x\"\n  regexp $re $s\n}} foo\n",
        ),
    ] {
        let cu = CompilationUnit::build_for(src, registry.facts(), false);
        let toks = decode_semantic(&TokenHighlighter::default().full(
            src,
            Some(&cu),
            TokenAnalysis::Standalone(&standalone_token_analysis(src, profile, registry.facts())),
        ));
        assert!(
            toks.iter()
                .any(|&(_, _, _, k, _)| k == token_kind("regexpQuantifier")),
            "{body}: expected a regex quantifier from the definition literal; got {toks:?}"
        );
        for w in toks.windows(2) {
            let (l0, c0, len0, _, _) = w[0];
            let (l1, c1, _, _, _) = w[1];
            if l0 == l1 {
                assert!(c1 >= c0 + len0, "{body}: overlap; toks={toks:?}");
            }
        }
    }
}

#[test]
fn regexp_pattern_classified_as_regexp() {
    super::super::install_surfaces();
    // `regexp {abc} $s` — the `{abc}` pattern argument is `regexp`,
    // not `string`.
    let ks = kinds("regexp {abc} $s\n", tcl(), &reg());
    assert!(
        ks.contains(&(token_kind("regexp"))),
        "expected a regexp token; got {ks:?}"
    );
    // `regsub -all {x+} $s y out` — option-skip finds the pattern.
    let ks = kinds("regsub -all {x+} $s y out\n", tcl(), &reg());
    assert!(
        ks.contains(&(token_kind("regexp"))),
        "expected a regexp token after -all; got {ks:?}"
    );
}

/// Every resolver-owned pattern layout needs the same
/// source proof as lsearch. A dynamic leading word can be a value-taking
/// switch at runtime, so it cannot make the later literal a regexp; the
/// analogous regsub query must not steal the replacement as a template.
#[test]
fn dynamic_leading_options_do_not_claim_pattern_or_regsub_replacement_tokens() {
    super::super::install_surfaces();
    let registry = reg();
    for src in [
        "regexp $mode {a+} $value\n",
        "regsub $mode {a+} $value {\\1}\n",
    ] {
        let tokens = decode_full(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            &registry,
        );
        assert!(
            !tokens.iter().any(|&(_, _, _, kind, _)| {
                matches!(
                    kind,
                    value
                        if value == token_kind("regexp")
                            || value == token_kind("regexpQuantifier")
                )
            }),
            "{src:?}: unresolved leading option must not claim a regex word: {tokens:?}",
        );
    }

    let tokens = decode_full(
        "regsub $mode {a} $value {\\1}\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        &registry,
    );
    assert!(
        !tokens.iter().any(|&(_, _, _, kind, _)| {
            kind == token_kind("number") || kind == token_kind("operator")
        }),
        "an unresolved regsub replacement is ordinary Tcl text: {tokens:?}",
    );

    for src in [
        "regsub -c {a} $value {\\1}\n",
        "regsub -command {a} $value callback\n",
    ] {
        let tokens = decode_full(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            &registry,
        );
        assert!(
            !tokens.iter().any(|&(_, _, _, kind, _)| {
                kind == token_kind("number") || kind == token_kind("operator")
            }),
            "{src:?}: only a valid template layout may receive regsub sub-tokens: {tokens:?}",
        );
    }

    let tokens = decode_full(
        "regsub -start $start {a} $value {\\1}\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        &registry,
    );
    assert!(
        tokens
            .iter()
            .any(|&(_, _, _, kind, _)| kind == token_kind("number")),
        "a known fixed-width -start option preserves the regsub replacement: {tokens:?}",
    );
}

#[test]
fn regex_pattern_subtokenised_into_components() {
    super::super::install_surfaces();
    // `(a+)+` → group `(`, literal `a`, quantifier `+`, group `)`,
    // quantifier `+`.
    let ks = kinds("regexp {(a+)+} $s\n", tcl(), &reg());
    assert!(ks.contains(&(token_kind("regexpGroup"))), "{ks:?}");
    assert!(ks.contains(&(token_kind("regexpQuantifier"))), "{ks:?}");
    // The whole-pattern `regexp` kind is replaced by sub-tokens, but
    // the literal `a` run is still `regexp`.
    assert!(ks.contains(&(token_kind("regexp"))), "{ks:?}");
}

#[test]
fn regex_char_class_and_anchor_subtokens() {
    super::super::install_surfaces();
    let ks = kinds("regexp {^[0-9]+$} $s\n", tcl(), &reg());
    assert!(ks.contains(&(token_kind("regexpCharClass"))), "{ks:?}");
    assert!(ks.contains(&(token_kind("regexpAnchor"))), "{ks:?}");
    assert!(ks.contains(&(token_kind("regexpQuantifier"))), "{ks:?}");
}

#[test]
fn regex_alternation_and_escape_subtokens() {
    super::super::install_surfaces();
    let ks = kinds("regexp {a\\d|b} $s\n", tcl(), &reg());
    assert!(ks.contains(&(token_kind("regexpAlternation"))), "{ks:?}");
    // `\d` is an ARE class shortcut → char class.
    assert!(ks.contains(&(token_kind("regexpCharClass"))), "{ks:?}");
}

#[test]
fn regex_posix_class_has_no_dangling_bracket_token() {
    super::super::install_surfaces();
    // Without the sub-bracket rule `[[:alpha:]]+` scans as `[[:alpha:]`
    // (char class) + a stray literal `]` + `+`. The whole `[[:alpha:]]` is
    // one char class and `+` its quantifier — and, per the token-overlap
    // invariant, no token may start inside another.
    let src = "regexp {[[:alpha:]]+} $s\n";
    let toks = decode_full(src, tcl(), &reg());
    assert!(
        toks.iter()
            .any(|(_, _, _, k, _)| *k == token_kind("regexpCharClass")),
        "expected a char-class token; got {toks:?}"
    );
    assert!(
        toks.iter()
            .any(|(_, _, _, k, _)| *k == token_kind("regexpQuantifier")),
        "expected the trailing `+` as a quantifier; got {toks:?}"
    );
    for w in toks.windows(2) {
        let (l0, c0, len0, _, _) = w[0];
        let (l1, c1, _, _, _) = w[1];
        if l0 == l1 {
            assert!(
                c1 >= c0 + len0,
                "token overlap in POSIX class; toks={toks:?}"
            );
        }
    }
}

#[test]
fn regex_without_metachars_stays_single_regexp() {
    super::super::install_surfaces();
    // `abc` has no metacharacters → one `regexp` token, no sub-tokens.
    let ks = kinds("regexp {abc} $s\n", tcl(), &reg());
    assert!(ks.contains(&(token_kind("regexp"))), "{ks:?}");
    assert!(!ks.contains(&(token_kind("regexpGroup"))), "{ks:?}");
    assert!(!ks.contains(&(token_kind("regexpQuantifier"))), "{ks:?}");
}

#[test]
fn regsub_replacement_backref_subtokens() {
    super::super::install_surfaces();
    // Each Tcl oracle substitutes the first two references in {\1-&-\&-\\1}.
    let ks = kinds(r"regsub {(a)} a {\1-&-\&-\\1} out", tcl(), &reg());
    assert_eq!(
        ks.iter()
            .filter(|&&kind| kind == token_kind("number"))
            .count(),
        1,
        "{ks:?}"
    );
    assert_eq!(
        ks.iter()
            .filter(|&&kind| kind == token_kind("operator"))
            .count(),
        1,
        "{ks:?}"
    );
}

#[test]
fn regsub_replacement_without_backrefs_stays_string() {
    super::super::install_surfaces();
    let ks = kinds("regsub {a} $s {plain} out\n", tcl(), &reg());
    assert!(!ks.contains(&(token_kind("operator"))), "{ks:?}");
}

#[test]
fn native_regex_subtokens_distinguish_backspace_backrefs_and_literal_mode() {
    super::super::install_surfaces();
    let registry = reg();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let escape = kinds("regexp {é(a)\\1\\b} subject", profile, &registry);
    assert!(
        escape.contains(&(token_kind("regexpBackref"))),
        "{escape:?}"
    );
    assert!(escape.contains(&(token_kind("regexpEscape"))), "{escape:?}");
    assert!(
        !escape.contains(&(token_kind("regexpAnchor"))),
        "{escape:?}"
    );
    let literal = kinds("regexp {***=a.*} subject", profile, &registry);
    assert!(
        !literal.contains(&(token_kind("regexpQuantifier"))),
        "{literal:?}"
    );
}
