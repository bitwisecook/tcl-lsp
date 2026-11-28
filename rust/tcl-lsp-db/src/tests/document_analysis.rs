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

//! Whole-file analysis: the direct and incremental paths agree, configuration reaches both and a body edit recomputes one item.

use super::*;

#[test]
fn body_cache_gate_is_per_body_and_whitespace_aware() {
    use tcl_compiler::lowering::body_cache_eligible;
    // A plain, context-free body is eligible.
    assert!(body_cache_eligible(" set x 1 "));
    assert!(body_cache_eligible(" puts hi "));
    // A body carrying a cross-item construct is not — including the tab-
    // separated forms: the isolated lowerer drops the effect.
    assert!(!body_cache_eligible(" interp\talias {} x {} y "));
    assert!(!body_cache_eligible(" namespace\timport ::ns::* "));
    assert!(!body_cache_eligible(" rename set myset "));
    assert!(!body_cache_eligible(" oo::class create C "));
    // A nested `proc` disqualifies the enclosing body.
    assert!(!body_cache_eligible(" proc inner {} {} "));
    // The gate is per-body: a context-carrying sibling does not disable the
    // clean body — the clean body stays eligible on its own.
    assert!(body_cache_eligible(" set y 2 "));
}

#[test]
fn unchanged_body_reinterns_to_the_same_key_without_copying_its_text() {
    let db = TclDatabase::default();
    let body: Arc<str> = Arc::from("set s 1\nreturn $s\n");
    let make = || {
        ItemBodyKey::new(
            &db,
            Arc::clone(&body),
            "::".to_owned(),
            "alpha".to_owned(),
            Vec::new(),
            false,
            false,
            Vec::new(),
            None,
            ((Vec::new(), Vec::new()), None, None, None, None),
            "tcl8.6".to_owned(),
            Vec::new(),
            NonAsciiMode::Default,
        )
    };
    assert!(make() == make(), "unchanged text must re-intern to one key");
    assert!(
        Arc::ptr_eq(make().body_text(&db), &body),
        "the interned key must share the caller's body text, not copy it",
    );
    // A different body must not collide with it.
    let other: Arc<str> = Arc::from("set s 2\nreturn $s\n");
    let other_key = ItemBodyKey::new(
        &db,
        other,
        "::".to_owned(),
        "alpha".to_owned(),
        Vec::new(),
        false,
        false,
        Vec::new(),
        None,
        ((Vec::new(), Vec::new()), None, None, None, None),
        "tcl8.6".to_owned(),
        Vec::new(),
        NonAsciiMode::Default,
    );
    assert!(
        make() != other_key,
        "distinct bodies must intern distinctly"
    );
}
