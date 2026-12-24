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

//! Keyword-abbreviation resolution over the **real** registry tables.
//!
//! The unit tests in `tcl_registry::abbrev` pin the algorithm against
//! hand-written tables; these pin it against what the registry actually
//! ships, so a registry data change that breaks an abbreviation shows up
//! here.

use tcl_registry::abbrev::{KeywordMatch, PrefixMatching, resolve_over_versions};
use tcl_registry::model::ingress::static_context_for;

/// `string le` … `string length` all resolve; `string l` is ambiguous with
/// `string last`.
///
/// tclsh-proof (8.6.16):
/// `string le abc` → `3`;
/// `string l abc` → `unknown or ambiguous subcommand "l": must be bytelength,
/// cat, compare, equal, first, index, is, last, length, …`.
#[test]
fn string_length_abbreviations_resolve_and_l_is_ambiguous() {
    crate::install_surfaces();
    let reg = static_context_for("tcl8.6").commands();
    let spec = reg.get("string").expect("string command");
    let dialect =
        tcl_dialect::DialectProfile::find("tcl8.6").map(tcl_dialect::DialectProfile::surface_query);

    for word in ["le", "len", "leng", "lengt", "length"] {
        assert_eq!(
            spec.resolve_subcommand_word(word, dialect, None, None),
            KeywordMatch::Unique("length"),
            "string {word}"
        );
        // The resolved subcommand must carry the *canonical* keyword's facts.
        let sub = spec.resolve_subcommand(word).expect("resolves");
        assert_eq!(sub.name, "length", "string {word}");
    }

    let ambiguous = spec.resolve_subcommand_word("l", dialect, None, None);
    assert!(ambiguous.is_ambiguous(), "string l: {ambiguous:?}");
    let candidates = ambiguous.candidates();
    assert!(candidates.contains(&"last"), "{candidates:?}");
    assert!(candidates.contains(&"length"), "{candidates:?}");
    // An ambiguous word never resolves to a SubCommand.
    assert!(spec.resolve_subcommand("l").is_none());
}

/// An exact spelling that is also a proper prefix of a longer keyword still
/// wins. tclsh-proof (8.6.16): `string trim " x "` → `x` (not ambiguous with
/// `trimleft`/`trimright`).
#[test]
fn an_exact_subcommand_wins_over_the_prefix_it_shares() {
    crate::install_surfaces();
    let reg = static_context_for("tcl8.6").commands();
    let spec = reg.get("string").expect("string command");
    let dialect =
        tcl_dialect::DialectProfile::find("tcl8.6").map(tcl_dialect::DialectProfile::surface_query);
    assert_eq!(
        spec.resolve_subcommand_word("trim", dialect, None, None),
        KeywordMatch::Unique("trim")
    );
    assert!(
        spec.resolve_subcommand_word("tri", dialect, None, None)
            .is_ambiguous()
    );
}

/// A keyword added in a later release shrinks what an older prefix can mean,
/// so a range spanning both must report `Ambiguous`.
///
/// tclsh-proof (8.6.16): `string c abc` → `unknown or ambiguous subcommand
/// "c"` — `cat` (8.6.2+) collides with `compare`.
#[test]
fn a_prefix_unique_in_one_version_is_ambiguous_for_a_range_that_adds_a_keyword() {
    crate::install_surfaces();
    let reg85 = static_context_for("tcl8.5").commands();
    let reg86 = static_context_for("tcl8.6").commands();
    let t85 = reg85
        .get("string")
        .expect("string in 8.5")
        .subcommand_table(
            tcl_dialect::DialectProfile::find("tcl8.5")
                .map(tcl_dialect::DialectProfile::surface_query),
            None,
            None,
        );
    let t86 = reg86
        .get("string")
        .expect("string in 8.6")
        .subcommand_table(
            tcl_dialect::DialectProfile::find("tcl8.6")
                .map(tcl_dialect::DialectProfile::surface_query),
            None,
            None,
        );

    // `cat` exists only from 8.6, so it is not resolvable for an 8.5–8.6 range.
    assert_eq!(t86.resolve("cat"), KeywordMatch::Unique("cat"));
    assert_eq!(t85.resolve("cat"), KeywordMatch::Unknown);
    assert_eq!(
        resolve_over_versions(&[t85.clone(), t86.clone()], "cat"),
        KeywordMatch::Unknown
    );

    // `c` is ambiguous once `cat` exists, so it must not be unique for a
    // range that includes 8.6 — whatever it meant in 8.5.
    assert!(t86.resolve("c").is_ambiguous());
    let ranged = resolve_over_versions(&[t85, t86], "c");
    assert!(ranged.is_ambiguous(), "{ranged:?}");

    // A keyword present in both versions still resolves for the range.
    let t85 = reg85
        .get("string")
        .expect("string in 8.5")
        .subcommand_table(
            tcl_dialect::DialectProfile::find("tcl8.5")
                .map(tcl_dialect::DialectProfile::surface_query),
            None,
            None,
        );
    let t86 = reg86
        .get("string")
        .expect("string in 8.6")
        .subcommand_table(
            tcl_dialect::DialectProfile::find("tcl8.6")
                .map(tcl_dialect::DialectProfile::surface_query),
            None,
            None,
        );
    assert_eq!(
        resolve_over_versions(&[t85, t86], "le"),
        KeywordMatch::Unique("length")
    );
}

/// Option tables prefix-match exactly like subcommand tables.
///
/// tclsh-proof (8.6.16): `lsearch -noc {a b} a` → `0`;
/// `lsearch -a {a b} a` → `ambiguous option "-a": must be -all, -ascii, …`.
#[test]
fn option_abbreviations_resolve_over_the_real_option_table() {
    crate::install_surfaces();
    let reg = static_context_for("tcl8.6").commands();
    let spec = reg.get("lsearch").expect("lsearch command");
    let dialect =
        tcl_dialect::DialectProfile::find("tcl8.6").map(tcl_dialect::DialectProfile::surface_query);

    assert_eq!(
        spec.resolve_option_word("-noc", dialect, None, None),
        KeywordMatch::Unique("-nocase")
    );
    let ambiguous = spec.resolve_option_word("-a", dialect, None, None);
    assert!(ambiguous.is_ambiguous(), "lsearch -a: {ambiguous:?}");
    assert!(ambiguous.candidates().contains(&"-all"));
    assert!(ambiguous.candidates().contains(&"-ascii"));

    let table = spec.option_table(dialect, None, None);
    assert_eq!(table.minimal_unique_prefix("-nocase"), Some("-noc"));
}

/// A strict table (a `TCL_INDEX_STRICT` command, or an ensemble the analyser
/// saw configured with `-prefixes 0`) resolves only exact spellings, and an
/// abbreviation there is *unknown*, never ambiguous.
#[test]
fn a_strict_override_disables_prefix_matching_at_the_call_site() {
    crate::install_surfaces();
    let reg = static_context_for("tcl8.6").commands();
    let spec = reg.get("string").expect("string command");
    let dialect =
        tcl_dialect::DialectProfile::find("tcl8.6").map(tcl_dialect::DialectProfile::surface_query);
    let strict = Some(PrefixMatching::Strict);

    assert_eq!(
        spec.resolve_subcommand_word("length", dialect, None, strict),
        KeywordMatch::Unique("length")
    );
    assert_eq!(
        spec.resolve_subcommand_word("le", dialect, None, strict),
        KeywordMatch::Unknown
    );
    assert_eq!(
        spec.resolve_subcommand_word("l", dialect, None, strict),
        KeywordMatch::Unknown
    );
    assert_eq!(
        spec.subcommand_table(dialect, None, strict)
            .minimal_unique_prefix("length"),
        None
    );
}

/// Every subcommand of every ensemble in every dialect has a minimal prefix
/// that round-trips to it, and no keyword's minimal prefix resolves to a
/// different keyword.
///
/// registry-metadata: a structural invariant of the derived prefix map, not a
/// C-Tcl fact.
#[test]
fn every_minimal_prefix_round_trips_to_its_keyword() {
    crate::install_surfaces();
    for dname in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "f5-irules"] {
        let reg = static_context_for(dname).commands();
        let dialect = tcl_dialect::DialectProfile::find(dname)
            .map(tcl_dialect::DialectProfile::surface_query);
        let names: Vec<String> = reg.command_names().map(ToOwned::to_owned).collect();
        for name in &names {
            let Some(spec) = reg.get(name) else { continue };
            if spec.prefix_matching == PrefixMatching::Strict {
                continue;
            }
            let table = spec.subcommand_table(dialect, None, None);
            for keyword in table.names() {
                let short = table
                    .minimal_unique_prefix(keyword)
                    .unwrap_or_else(|| panic!("{dname}/{name} {keyword}: no minimal prefix"));
                assert!(
                    keyword.starts_with(short),
                    "{dname}/{name} {keyword}: {short} is not a prefix"
                );
                assert_eq!(
                    table.resolve(short),
                    KeywordMatch::Unique(keyword),
                    "{dname}/{name} {keyword}"
                );
            }
        }
    }
}

/// Options and methods the command compares as whole words (#3324).
///
/// tclsh-proof (8.4.20–9.1.0): `puts -nonew a` → `can not find channel named
/// "-nonew"`; `unset -nocomp x` → `can't unset "-nocomp": no such variable`;
/// `return -c error m` in a procedure → `m` with no error (8.5+);
/// `oo::object crea x` → `unknown method "crea": must be create, destroy or
/// new` (8.6+).
#[test]
fn words_compared_in_full_have_no_abbreviation() {
    crate::install_surfaces();
    let reg = static_context_for("tcl9.0").commands();
    let dialect =
        tcl_dialect::DialectProfile::find("tcl9.0").map(tcl_dialect::DialectProfile::surface_query);
    for (command, subcommand, option) in [
        ("puts", None, "-nonewline"),
        ("read", None, "-nonewline"),
        ("unset", None, "-nocomplain"),
        ("return", None, "-code"),
        ("exec", None, "-keepnewline"),
        ("source", None, "-encoding"),
        ("socket", None, "-server"),
        ("chan", Some("puts"), "-nonewline"),
        ("chan", Some("read"), "-nonewline"),
        ("file", Some("delete"), "-force"),
        ("namespace", Some("import"), "-force"),
        ("binary", Some("encode"), "-maxlen"),
    ] {
        let spec = reg.get_for_surface(command, dialect).expect(command);
        let table = match subcommand {
            None => spec.option_table(dialect, None, None),
            Some(name) => spec
                .resolve_subcommand(name)
                .expect(name)
                .option_table(dialect, None, None),
        };
        assert!(
            table.names().any(|name| name == option),
            "{command} {option}"
        );
        assert_eq!(
            table.minimal_unique_prefix(option),
            None,
            "{command} {subcommand:?} {option}"
        );
    }
    for (command, method) in [
        ("oo::object", "create"),
        ("oo::class", "new"),
        ("my", "variable"),
    ] {
        let table = reg
            .get(command)
            .expect(command)
            .subcommand_table(dialect, None, None);
        assert_eq!(
            table.minimal_unique_prefix(method),
            None,
            "{command} {method}"
        );
    }
}

/// #3490: BIG-IP 21.1 reads these words in full. It refuses `class m` and
/// `log -n`, and takes `HTTP::cookie n` for the cookie named `n`.
#[test]
fn words_big_ip_reads_in_full_have_no_abbreviation() {
    crate::install_surfaces();
    let reg = static_context_for("f5-irules").commands();
    let dialect = tcl_dialect::DialectProfile::find("f5-irules")
        .map(tcl_dialect::DialectProfile::surface_query);
    for (command, word) in [
        ("class", "match"),
        ("HTTP::header", "exists"),
        ("HTTP::header", "replace"),
        ("HTTP::cookie", "names"),
        ("HTTP::uri", "-normalized"),
        ("HTTP::path", "-normalized"),
        ("HTTP::query", "-normalized"),
        ("log", "-noname"),
        ("connect", "-timeout"),
        ("send", "-status"),
        ("recv", "-timeout"),
    ] {
        let spec = reg.get(command).expect(command);
        let table = if word.starts_with('-') {
            spec.option_table(dialect, None, None)
        } else {
            spec.subcommand_table(dialect, None, None)
        };
        assert!(table.names().any(|name| name == word), "{command} {word}");
        assert_eq!(table.minimal_unique_prefix(word), None, "{command} {word}");
    }
}
