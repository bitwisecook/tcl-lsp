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

//! The parameters and literal targets bound in the caller's frame.

use super::*;

/// The exclusions: non-caller levels, `::`-qualified cells, array
/// elements, substituted sources, dynamic locals, `namespace upvar`.
#[test]
fn caller_frame_literal_targets_excludes_other_frames_and_cells() {
    let registry = CommandRegistry::build_default();
    for body in [
        "upvar 0 name name; set name 1",
        "upvar #0 name name; set name 1",
        "upvar 2 name name; set name 1",
        "upvar $lvl name name; set name 1",
        "upvar 1 ::tk::FocusGrab($i) data; set data 1",
        "upvar 1 ::ns::cell local; set local 1",
        "upvar 1 arr(k) local; set local 1",
        "upvar 1 $src local; set local 1",
        "upvar 1 name $dst",
        "namespace upvar ::cfg name local; set local 1",
    ] {
        let got = caller_frame_literal_targets(body, env_for(&registry, LexerConfig::default()));
        assert!(got.is_empty(), "{body:?} must record nothing, got {got:?}");
    }
}

/// The fact is strictly narrower than the trait: `upvar 0 $n a; set a 1`
/// still records `VarWrite` (the parameter's value *is* used as a
/// variable name through an `upvar`) while contributing no caller-frame
/// parameter — which is exactly why a call-site consumer must intersect
/// the two.
#[test]
fn caller_frame_params_is_narrower_than_the_var_traits() {
    let registry = CommandRegistry::build_default();
    let body = "upvar 0 $n a; set a 1";
    let traits = infer(&["n"], body);
    assert_trait(&traits, "n", ProcArgTrait::VarWrite);
    assert!(
        caller_frame_upvar_params(&["n"], body, env_for(&registry, LexerConfig::default()))
            .is_empty(),
        "the level fact must reject what the trait alone accepts"
    );
}

/// `upvar $lvl a b` has three words, so parity puts `$lvl` in the level
/// slot and `(a, b)` in the pair slot — the level is unplaceable, so no
/// caller-frame parameter is claimed, while the *pair* handling (and hence
/// the trait map) still applies.
#[test]
fn dynamic_level_word_keeps_parity_pairing_but_claims_no_frame() {
    let registry = CommandRegistry::build_default();
    let traits = infer(&["lvl", "v"], "upvar $lvl $v local\nset local 1");
    assert_trait(&traits, "v", ProcArgTrait::VarWrite);
    assert!(
        caller_frame_upvar_params(
            &["lvl", "v"],
            "upvar $lvl $v local\nset local 1",
            env_for(&registry, LexerConfig::default())
        )
        .is_empty(),
        "a computed level names no statically-known frame"
    );
}
