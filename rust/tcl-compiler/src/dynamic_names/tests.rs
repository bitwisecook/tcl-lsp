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

/// These cases carry no `{`/`}`/`\\` in a `${…}` name, so both release
/// rules answer alike; pin them to the default document's rule.
fn dynamic_variable_word_can_spell(word: &str, cell: &str) -> bool {
    super::dynamic_variable_word_can_spell(word, cell, tcl_dialect::BracedVarStyle::default())
}

#[test]
fn literal_name_patterns_keep_closed_element_and_open_root_distinct() {
    // naming.core.original-dynamic-name-value-purpose
    // docs/design/analysis/name-resolution-proofs/core-original-dynamic-name-value-purpose.md
    // Explicit authored-C lexical compatibility, not a physical name lookup.
    assert!(!names_a_dynamic_variable("a($key)"));
    assert!(names_a_dynamic_variable("a($key"));
    assert!(names_a_dynamic_variable("a($key)tail"));
    assert!(names_a_dynamic_variable("${prefix}::v($key"));
    assert!(dynamic_variable_word_can_spell("a($key", "::ns::a(TAIL"));
    assert!(!dynamic_variable_word_can_spell("a($key)", "::ns::a(TAIL"));
}

#[test]
fn braced_substitution_is_dynamic_plain_name_is_not() {
    // `${x}` is a substitution, not a literal name — tclsh 9.0.4 / 8.6.14:
    // `set x foo; set ${x} bar; info exists foo` → 1.
    assert!(names_a_dynamic_variable("${x}"));
    assert!(!names_a_dynamic_variable("plain"));
    assert!(!names_a_dynamic_variable(""));
}

#[test]
fn qualified_name_with_a_dynamic_namespace_binds_a_static_tail() {
    // `variable ${name}::graphAttr` creates the local `graphAttr`
    // whatever `$name` holds, so no other local becomes reachable.
    assert!(!names_a_dynamic_variable("${name}::graphAttr"));
    assert!(names_a_dynamic_variable("::ns::${tail}"));
}

#[test]
fn array_element_with_dynamic_key_is_not_a_name_barrier() {
    // The base array `a` is statically named; only the element key is
    // computed, which the place model already tracks.
    assert!(!names_a_dynamic_variable("a($k)"));
    assert!(names_a_dynamic_variable("$a(k)"));
}

#[test]
fn substituted_and_bracketed_names_are_dynamic() {
    assert!(names_a_dynamic_variable("$x"));
    assert!(names_a_dynamic_variable("[string trim $x]"));
    assert!(names_a_dynamic_variable("pre$x"));
}

// Per-site provenance: which cells a dynamic name word can actually
// spell.  `true` is the abstention (could reach it), `false` is the proof
// it cannot.

/// TP (must stay refused): a bare substitution is a lone wildcard, so it
/// reaches every spelling of every cell.
#[test]
fn a_bare_substitution_can_spell_any_cell() {
    for word in ["$n", "${n}", "[pick]"] {
        assert!(dynamic_variable_word_can_spell(word, "::ns::v"), "{word}");
        assert!(
            dynamic_variable_word_can_spell(word, "::a::b::deep"),
            "{word}"
        );
    }
}

/// TN: a written namespace prefix confines the name — a substitution
/// cannot escape it.
///
/// tclsh-proof (8.6.14): `namespace eval ::ns {variable v 1}; namespace
/// eval ::other {}; set n {::ns::v}; set ::other::$n 99` fails with
/// `can't set "::other::::ns::v": parent namespace doesn't exist` — the
/// value is appended under the prefix, never resolved as an absolute
/// name.  `set ::other::$n` with `n` = `sub::x` writes `::other::sub::x`.
#[test]
fn a_written_namespace_prefix_confines_the_name() {
    assert!(!dynamic_variable_word_can_spell("::other::$n", "::ns::v"));
    assert!(!dynamic_variable_word_can_spell("::other::${n}", "::ns::v"));
    // …and still reaches cells that really are under it, at any depth.
    assert!(dynamic_variable_word_can_spell("::other::$n", "::other::v"));
    assert!(dynamic_variable_word_can_spell(
        "::other::$n",
        "::other::sub::x"
    ));
}

/// TN: a written affix constrains the name the same way.
///
/// tclsh-proof (8.6.14): `namespace eval ::ns {variable total 5}; set j
/// 1; set v$j 2` leaves `info vars ::v*` = `::v1` and `::ns::total`
/// untouched.
#[test]
fn a_written_affix_constrains_the_name() {
    assert!(!dynamic_variable_word_can_spell("v$j", "::ns::total"));
    // `${j}_count`, not `$j_count` — the latter is the single variable
    // `j_count`, so it is one wildcard with no written affix at all.
    assert!(!dynamic_variable_word_can_spell(
        "${j}_count",
        "::ns::total"
    ));
    assert!(dynamic_variable_word_can_spell("$j_count", "::ns::total"));
    // TP guard: the affix is satisfiable, so the abstention stands — an
    // empty substitution collapses (`set i {}; set v$i 1` -> `info exists
    // v` is 1 on 8.6.14).
    assert!(dynamic_variable_word_can_spell("v$j", "::ns::v"));
    assert!(dynamic_variable_word_can_spell("v$j", "::ns::verbose"));
    assert!(dynamic_variable_word_can_spell("$j", "::ns::total"));
}

/// TN: a *relative* prefix is a prefix too — `b::$m` names something
/// under some `…::b`, so a cell with no `b` segment is out of reach.
#[test]
fn a_relative_prefix_still_excludes_unrelated_cells() {
    assert!(!dynamic_variable_word_can_spell("b::$m", "::ns::v"));
    assert!(dynamic_variable_word_can_spell("b::$m", "::a::b::tail"));
}

/// The relative spellings count: a cell written from inside its own
/// namespace is a bare tail, so a wildcard-tail word reaches it.
#[test]
fn every_relative_spelling_of_the_cell_is_considered() {
    assert!(dynamic_variable_word_can_spell("ns::$t", "::ns::v"));
    assert!(dynamic_variable_word_can_spell("$t", "::ns::v"));
    assert!(!dynamic_variable_word_can_spell("nz::$t", "::ns::v"));
}

/// An element suffix is not part of the variable name.
#[test]
fn the_element_suffix_is_not_part_of_the_name() {
    assert!(dynamic_variable_word_can_spell("$a(k)", "::ns::v"));
    assert!(!dynamic_variable_word_can_spell(
        "::other::$a(k)",
        "::ns::v"
    ));
}

// A brace-quoted name is a *literal* name.
//
// tclsh 9.0.4 / 8.6.14 (identical):
//   set {$n} v; info exists {$n} → 1 ; info exists n → 0
//   set i 5; set {arr($i)} 1; array names arr → {$i} ; info exists arr(5) → 0

// A computed command head is an unknown command.

// The barrier is computed under the *document's* dialect.
//
// A tokenisation pinned to `LexerConfig::default()` would see word
// boundaries the IR was not built from under a non-default dialect.  The
// barrier is an optimisation-soundness fact — SCCP and every value-motion
// pass abstain on it — so a boundary disagreement that hides a dynamic
// write lets a constant propagate across one.

/// The two shapes the dialects disagree about, as facts about the
/// splitter now shared with the lowering.
#[test]
fn word_splitting_follows_the_dialect() {
    let words = |src: &str, dialect: &'static tcl_dialect::DialectProfile| -> Vec<Vec<String>> {
        crate::ir_helpers::tokenise_command_words(
            src,
            tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
        )
        .into_iter()
        .map(|command| command.into_iter().map(|word| word.text).collect())
        .collect()
    };

    // iRules treats `}{` as a word separator; Tcl concatenates the two
    // braced groups into one word.
    assert_eq!(
        words("cmd {a}{b}", tcl_dialect::DialectProfile::irules()),
        vec![vec!["cmd", "a", "b"]],
        "an iRule splits `{{a}}{{b}}` into two words",
    );
    assert_eq!(
        words(
            "cmd {a}{b}",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
        ),
        vec![vec!["cmd", "ab"]],
        "Tcl welds them into one",
    );

    // `{*}` expands only where the dialect has it — never in 8.4 or an
    // iRule, where it is an ordinary (literal) word.
    assert_eq!(
        words(
            "cmd {*}$args x",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
        ),
        vec![vec!["cmd", "${args}", "x"]],
        "8.5+ reads `{{*}}` as the expansion marker",
    );
    assert_eq!(
        words(
            "cmd {*}$args x",
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile()
        ),
        vec![vec!["cmd", "*${args}", "x"]],
        "tcl8.4 has no `{{*}}` expansion",
    );
    // F5 reclassification (measurements §1/§3 row 6,
    // `docs/design/f5/bigip-irule-parser-measurements.md`): on the F5
    // fork the implicit word break wins over everything — `{*}` is
    // the literal `*` word plus the *separate* unexpanded word
    // (measured `list {*}{a b}` → `* {a b}` on TMM), never the old
    // welded `*${args}` single word and never an expansion.
    assert_eq!(
        words("cmd {*}$args x", tcl_dialect::DialectProfile::irules()),
        vec![vec!["cmd", "*", "${args}", "x"]],
        "the F5 word break splits after the literal `*`",
    );
}

/// The per-word facts `scan_command` reads, as the segmenter now supplies
/// them: the written spelling (which carries the name-position `$`), the
/// brace-literal flag (which says a `$` is *not* a substitution), and the
/// substitution flag (which disqualifies a computed command head).
#[test]
fn word_facts_survive_the_segmenter_mapping() {
    let words = crate::ir_helpers::tokenise_command_words(
        "set $x {a $b}",
        tcl_lexer::LexerConfig::default(),
    )
    .remove(0);
    assert_eq!(
        words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        vec!["set", "${x}", "a $b"],
    );
    assert_eq!(
        words.iter().map(|w| w.raw.as_str()).collect::<Vec<_>>(),
        vec!["set", "$x", "{a $b}"],
        "the written span keeps both delimiters (`CommandWord::raw`)",
    );
    assert_eq!(
        words.iter().map(|w| w.substituted).collect::<Vec<_>>(),
        vec![false, true, false],
    );
    assert_eq!(
        words.iter().map(|w| w.braced_literal).collect::<Vec<_>>(),
        vec![false, false, true],
    );

    // A compound word substitutes as a whole and is not a brace literal,
    // whichever fragment carries the `$`.
    for src in ["cmd a$b", "cmd {a}$b", "cmd $b-a"] {
        let word =
            crate::ir_helpers::tokenise_command_words(src, tcl_lexer::LexerConfig::default())
                .remove(0)
                .remove(1);
        assert!(word.substituted, "{src}");
        assert!(!word.braced_literal, "{src}");
    }
}

/// Owner ruling, 17 November 2026: a computed variable name is a rename
/// barrier only when it could spell the old or the new cell. tclsh 8.4.20 and
/// 9.0.4: with n `::mypkg::version`, `mypkg::version` or `:::mypkg::version`,
/// `set ::other::$n 2` creates `::other::mypkg::version`; `namespace upvar $ns
/// counter local` with ns `::mypkg` links `counter`.
#[test]
fn a_computed_name_excludes_a_cell_only_by_its_written_prefix_or_tail() {
    let cells = ["::mypkg::version", "::mypkg::release"];
    for dialect in ["tcl8.4", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(dialect).unwrap();
        let config = LexerConfig::from_grammar(profile.grammar);
        for word in [
            "::other::$n",
            ":::other::$n",
            "::mypkg::sub::$n",
            "${ns}::counter",
            "${ns}:::counter",
            "[pick]::counter",
        ] {
            assert!(
                computed_variable_name_cannot_spell(word, &cells, config),
                "{dialect}: {word}"
            );
        }
        for word in [
            "$n",
            "::mypkg::$n",
            ":::mypkg::$n",
            "::my$n",
            "::mypkg::ver$n",
            "::mypkg::rel$n",
            "other::$n",
            "mypkg:::$n",
            "${ns}::version",
            "${ns}::release",
            "${x}a:::version",
            "::other:$n",
            "\"::other::$n\"",
            "{::other::$n}",
            "::other::version",
        ] {
            assert!(
                !computed_variable_name_cannot_spell(word, &cells, config),
                "{dialect}: {word} must stay a barrier"
            );
        }
        assert!(
            !computed_variable_name_cannot_spell("${ns}::counter", &["::mypkg::counter"], config),
            "{dialect}: the new name is checked too"
        );
    }
}
