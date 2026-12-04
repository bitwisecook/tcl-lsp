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
#[test]
fn a_boolean_value_definition_keeps_its_bytes() {
    crate::install_surfaces();
    // `set flag true` is a value-definition site: `$flag` may later meet
    // `eq "true"`, so `t` and `true` are not interchangeable.
    let out = aggressive("set flag true\nputs $flag\n");
    assert!(out.contains("true"), "{out}");
}
#[test]
fn a_keyword_with_no_shorter_unique_spelling_is_left_alone() {
    crate::install_surfaces();
    // `trim` is a proper prefix of `trimleft`/`trimright`, so it can only
    // be written in full.
    let out = aggressive("puts [string trim $x]\n");
    assert!(out.contains("string trim"), "{out}");
}
#[test]
fn a_prefix_a_later_release_makes_ambiguous_is_not_emitted_for_an_older_target() {
    crate::install_surfaces();
    // `string compare` is `co` in 8.5 but `string cat` (8.6.2) collides
    // at `c`; the emitter checks every later core-Tcl table, so whatever
    // it emits must still resolve to `compare` under 9.0.
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.5").commands();
    let out = minify_tcl_aggressive(
        "puts [string compare $a $b]\n",
        tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
        false,
        registry.facts(),
    )
    .source;
    let emitted = out.split_whitespace().find(|w| "compare".starts_with(*w));
    if let Some(word) = emitted {
        let t90 = tcl_registry::model::ingress::static_context_for("tcl9.0")
            .commands()
            .get("string")
            .expect("string in 9.0")
            .subcommand_table(None, None, None);
        assert_eq!(
            t90.resolve(word).unique(),
            Some("compare"),
            "emitted {word:?} is not `compare` under Tcl 9.0: {out}"
        );
    }
}
#[test]
fn command_names_are_never_abbreviated() {
    crate::install_surfaces();
    // Tcl does not prefix-match command names.
    let out = aggressive("puts hello\n");
    assert!(out.contains("puts"), "{out}");
    assert!(!out.contains("put "), "{out}");
}
#[test]
fn dynamic_and_expanded_words_are_never_abbreviated() {
    crate::install_surfaces();
    for src in ["puts [string $sub $x]\n", "puts [string {*}$words $x]\n"] {
        let out = aggressive(src);
        assert!(!out.contains("string le"), "{src} -> {out}");
    }
}
#[test]
fn option_words_shorten_too() {
    crate::install_surfaces();
    let out = aggressive("puts [string equal -nocase $a $b]\n");
    assert!(out.contains("-n "), "{out}");
    assert!(!out.contains("-nocase"), "{out}");
}
#[test]
fn subcommand_words_shorten_to_their_minimal_unique_prefix() {
    crate::install_surfaces();
    let out = aggressive("puts [string length $x]\n");
    assert!(out.contains("string le "), "{out}");
    assert!(!out.contains("string length"), "{out}");
}
#[test]
fn the_emitter_can_be_turned_off() {
    crate::install_surfaces();
    let out = aggressive_no_abbrev("puts [string length $x]\n");
    assert!(out.contains("string length"), "{out}");
}
