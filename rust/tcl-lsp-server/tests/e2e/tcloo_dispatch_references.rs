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

//! Find All References, the code lens and go-to-definition for indirect
//! `TclOO` dispatch — `next` / `nextto` chains, object-receiver callbacks and
//! class-object receivers — end to end.  Runtime behaviour of every snippet
//! is pinned against tclsh 8.6.18 and 9.0.4.

use crate::common::helpers::rename_edits;
use crate::common::{Lsp, unique_uri};
use crate::tcloo_class_references::{
    apply_edits, lens_title_and_sites, resolve_lens_on_line, sites,
};

type Sites = std::collections::BTreeSet<(String, i64, i64)>;

fn at(uri: &str, points: &[(i64, i64)]) -> Sites {
    points
        .iter()
        .map(|&(l, c)| (uri.to_owned(), l, c))
        .collect()
}

// #2596 — cross-file `next`: the override's `next` is a reference to the
// overridden method; the override's own declaration is not.

const SHAPE_SRC: &str = "oo::class create Shape {\n    method area {} { return 0 }\n}\n";
const SQ_SRC: &str =
    "oo::class create Sq {\n    superclass Shape\n    method area {} { return [next] }\n}\n";

#[test]
fn cross_file_next_is_a_reference_to_the_overridden_method_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, SHAPE_SRC);
    lsp.open_ready(&b, SQ_SRC);

    let with_decl = sites(&lsp.references(&a, 1, 12, true));
    let mut expected = at(&a, &[(1, 11)]);
    expected.extend(at(&b, &[(2, 29)]));
    assert_eq!(with_decl, expected);

    let without_decl = sites(&lsp.references(&a, 1, 12, false));
    assert_eq!(without_decl, at(&b, &[(2, 29)]));
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &a, 1));
    assert_eq!(title, "1 reference");
    assert_eq!(lens_sites, without_decl);

    // The override itself is referenced by nothing: its `next` reaches Shape.
    assert_eq!(sites(&lsp.references(&b, 2, 12, true)), at(&b, &[(2, 11)]));
}

#[test]
fn cross_file_nextto_is_a_reference_to_the_named_class_method_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, SHAPE_SRC);
    lsp.open_ready(
        &b,
        "oo::class create Sq {\n    superclass Shape\n    method area {} { nextto Shape }\n}\n",
    );
    assert_eq!(sites(&lsp.references(&a, 1, 12, false)), at(&b, &[(2, 21)]));
}

/// A three-level chain across files: `Top`'s `next` reaches `Mid`, not
/// `Root`, so only `Mid`'s `next` is a reference to `Root::area`.
#[test]
fn cross_file_next_credits_only_the_next_provider_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(
        &a,
        "oo::class create Root {\n    method area {} { return 0 }\n}\n",
    );
    lsp.open_ready(
        &b,
        "oo::class create Mid {\n    superclass Root\n    method area {} { return [next] }\n}\noo::class create Top {\n    superclass Mid\n    method area {} { return [next] }\n}\n",
    );
    assert_eq!(sites(&lsp.references(&a, 1, 12, false)), at(&b, &[(2, 29)]));
}

// #2598 — object-receiver callbacks are method references.

const CALLBACK_SRC: &str = "oo::class create T {\n    method tick {args} { return 0 }\n}\nset o [T new]\nafter 10 [list $o tick]\nT create tt\nafter 10 tt tick\nlsort -command [list $o tick] {b a}\n";

/// References, the lens, definition and rename all reach the three
/// callbacks; the renamed program (`tock`) runs under tclsh 8.6.18 / 9.0.4.
#[test]
fn object_receiver_callbacks_are_method_references_2598() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, CALLBACK_SRC);
    let expected = at(&uri, &[(4, 18), (6, 12), (7, 24)]);
    assert_eq!(sites(&lsp.references(&uri, 1, 12, false)), expected);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 1));
    assert_eq!(title, "3 references");
    assert_eq!(lens_sites, expected);
    assert_eq!(sites(&lsp.definition(&uri, 4, 19)), at(&uri, &[(1, 11)]));
    let edits = rename_edits(&lsp.rename(&uri, 4, 19, "tock"));
    assert_eq!(
        apply_edits(CALLBACK_SRC, &edits, &uri),
        "oo::class create T {\n    method tock {args} { return 0 }\n}\nset o [T new]\nafter 10 [list $o tock]\nT create tt\nafter 10 tt tock\nlsort -command [list $o tock] {b a}\n",
    );
}

// #2599 — `[self class] m` / `[info object class $o] m` are class-method
// references.

const CLASS_OBJECT_SRC: &str = "oo::class create C {\n    self method make {} { return 1 }\n    method go {} { [self class] make }\n}\nset o [C new]\n[info object class $o] make\n";

/// tclsh 8.6.18 / 9.0.4 run both calls (`[[C new] go]` and the top-level
/// one return 1).
#[test]
fn class_object_receivers_are_class_method_references_2599() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, CLASS_OBJECT_SRC);
    let expected = at(&uri, &[(2, 32), (5, 23)]);
    assert_eq!(sites(&lsp.references(&uri, 1, 17, false)), expected);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 1));
    assert_eq!(title, "2 references");
    assert_eq!(lens_sites, expected);
    assert_eq!(sites(&lsp.definition(&uri, 2, 33)), at(&uri, &[(1, 16)]));
    assert_eq!(sites(&lsp.definition(&uri, 5, 24)), at(&uri, &[(1, 16)]));
    let edits = rename_edits(&lsp.rename(&uri, 1, 17, "build"));
    assert_eq!(
        apply_edits(CLASS_OBJECT_SRC, &edits, &uri),
        "oo::class create C {\n    self method build {} { return 1 }\n    method go {} { [self class] build }\n}\nset o [C new]\n[info object class $o] build\n",
    );
}
