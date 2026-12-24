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

//! Find All References for `next` / `nextto` dispatch, end to end. Runtime
//! behaviour of every snippet is pinned against tclsh 8.6.18 and 9.0.4.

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

const SHAPE_SRC: &str = "oo::class create Shape {\n    method area {} { return 0 }\n}\n";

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

#[test]
fn class_object_methods_from_a_braced_objdefine_are_not_inherited_2599() {
    // Tcl 8.6, 9.0 and 9.1 print c three times: `[self class]` names the
    // defining class C even from a D instance. D's class object has no
    // `make`, so `[info object class $d] make` fails; `C make` prints c.
    let src = "oo::class create C {\n    method go {} { [self class] make }\n}\noo::objdefine C {\n    method make {} { return c }\n}\noo::class create D { superclass C }\nset c [C new]\nset d [D new]\nputs [[info object class $c] make]\nputs [$c go]\nputs [$d go]\nputs [catch {[info object class $d] make} msg]\nputs $msg\nputs [C make]\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    let expected = at(&uri, &[(1, 32), (9, 29), (14, 8)]);
    assert_eq!(sites(&lsp.references(&uri, 4, 11, false)), expected);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 4));
    assert_eq!(title, "3 references");
    assert_eq!(lens_sites, expected);
    assert_eq!(sites(&lsp.definition(&uri, 9, 30)), at(&uri, &[(4, 11)]));
    assert!(sites(&lsp.definition(&uri, 12, 37)).is_empty());
}

const INHERITED_NEW_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Base {\n    self method new {} { return [Actual new] }\n    method greet {} { return b }\n}\noo::class create Kid {\n    superclass Base\n    method greet {} { return k }\n}\nputs [[Kid new] greet]\n";

const SELF_CREATE_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Kid {\n    self method create {name} { return [Actual new] }\n    method greet {} { return k }\n}\nputs [[Kid create x] greet]\nputs [[Kid new] greet]\n";

/// Controls: a `self method new` on a superclass is not inherited, and a
/// `self method create` leaves `new` alone. tclsh prints `k` and `a k`.
#[test]
fn class_side_manufacturer_override_controls_2596() {
    let mut lsp = Lsp::tcl();
    let inherited = unique_uri("tcl");
    lsp.open_ready(&inherited, INHERITED_NEW_SRC);
    assert_eq!(
        sites(&lsp.references(&inherited, 7, 11, false)),
        at(&inherited, &[(9, 16)])
    );
    let mut lsp = Lsp::tcl();
    let create = unique_uri("tcl");
    lsp.open_ready(&create, SELF_CREATE_SRC);
    assert_eq!(
        sites(&lsp.references(&create, 3, 11, false)),
        at(&create, &[(6, 16)])
    );
}

const SELF_NEW_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Kid {\n    self method new {} { return [Actual new] }\n    method greet {} { return k }\n}\nputs [[Kid new] greet]\n";

const OBJDEFINE_NEW_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Kid {\n    method greet {} { return k }\n}\noo::objdefine Kid method new {} { return [Actual new] }\nputs [[Kid new] greet]\n";

const META_NEW_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Meta {\n    superclass oo::class\n    method new {} { return [Actual new] }\n}\nMeta create Kid {\n    method greet {} { return k }\n}\nputs [[Kid new] greet]\n";

const MIXIN_NEW_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create M { method new {} { return [Actual new] } }\noo::class create Kid {\n    self mixin M\n    method greet {} { return k }\n}\nputs [[Kid new] greet]\n";

const FILTER_NEW_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Kid {\n    self {\n        method swap args { return [Actual new] }\n        filter swap\n    }\n    method greet {} { return k }\n}\nputs [[Kid new] greet]\n";

const META_MIXIN_NEW_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create M { method new {} { return [Actual new] } }\noo::class create Meta { superclass oo::class; mixin M }\nMeta create Kid {\n    method greet {} { return k }\n}\nputs [[Kid new] greet]\n";

const META_FILTER_NEW_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Meta {\n    superclass oo::class\n    method swap args { return [Actual new] }\n    filter swap\n}\nMeta create Kid {\n    method greet {} { return k }\n}\nputs [[Kid new] greet]\n";

/// A class object that answers the manufacturer word itself — a `self
/// method new`, `oo::objdefine Kid method new`, a metaclass `method new`, a
/// class-side mixin or filter, or a metaclass's mixin or filter — makes
/// `[Kid new]` run that method, so the call constructs no `Kid`. tclsh 8.6.18, 9.0.5 and 9.1.0
/// print `a` for each program: the call reaches `Actual::greet`.
#[test]
fn class_side_manufacturer_overrides_construct_nothing_2596() {
    for (src, greet_line, call_line) in [
        (SELF_NEW_SRC, 3, 5),
        (OBJDEFINE_NEW_SRC, 2, 5),
        (META_NEW_SRC, 6, 8),
        (MIXIN_NEW_SRC, 4, 6),
        (FILTER_NEW_SRC, 6, 8),
        (META_MIXIN_NEW_SRC, 4, 6),
        (META_FILTER_NEW_SRC, 7, 9),
    ] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, src);
        assert_eq!(
            sites(&lsp.references(&uri, greet_line, 11, false)),
            Sites::new(),
            "{src}"
        );
        assert_ne!(
            sites(&lsp.definition(&uri, call_line, 17)),
            at(&uri, &[(i64::from(greet_line), 11)]),
            "{src}"
        );
    }
}

const RENAMED_AWAY_HEAD_SRC: &str = "oo::class create Kid { method greet {} { return glob } }\nnamespace eval other {\n    oo::class create Kid { method greet {} { return oth } }\n    puts [[Kid new] greet]\n}\nrename ::other::Kid ::other::Saved\nnamespace eval other { puts [[Kid new] greet] }\n";

/// Once `rename ::other::Kid ::other::Saved` empties the nearer slot, a
/// `[Kid new]` in `other` reaches the global `::Kid`: tclsh 8.6.18, 9.0.5 and
/// 9.1.0 print `oth glob`, before and after `::other::Kid::greet` is renamed
/// with the edits asserted here.
#[test]
fn constructor_head_after_its_class_is_renamed_away_2596() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, RENAMED_AWAY_HEAD_SRC);
    assert_eq!(
        sites(&lsp.references(&uri, 2, 34, false)),
        at(&uri, &[(3, 20)])
    );
    assert_ne!(sites(&lsp.definition(&uri, 6, 40)), at(&uri, &[(2, 34)]));
    let edits = rename_edits(&lsp.rename(&uri, 2, 34, "hello"));
    assert_eq!(
        apply_edits(RENAMED_AWAY_HEAD_SRC, &edits, &uri),
        RENAMED_AWAY_HEAD_SRC
            .replacen(
                "method greet {} { return oth }",
                "method hello {} { return oth }",
                1
            )
            .replacen("[[Kid new] greet]\n}", "[[Kid new] hello]\n}", 1)
    );
}

const INDIRECT_HEAD_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Kid { method greet {} { return k } }\nputs [[Kid new] greet]\nrename Kid Saved\ninterp alias {} Kid {} Actual\nputs [[Kid new] greet]\nputs [[Saved new] greet]\n";

/// A constructor head follows the `rename` / `interp alias` in effect at the
/// call: tclsh 8.6.18, 9.0.5 and 9.1.0 print `k a k`, and still do after
/// `Kid::greet` is renamed with the edits asserted here.
#[test]
fn constructor_substitution_heads_follow_rename_and_alias_2596() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, INDIRECT_HEAD_SRC);
    assert_eq!(
        sites(&lsp.references(&uri, 1, 30, false)),
        at(&uri, &[(2, 16), (6, 18)])
    );
    assert_eq!(
        sites(&lsp.references(&uri, 0, 33, false)),
        at(&uri, &[(5, 16)])
    );
    assert_eq!(sites(&lsp.definition(&uri, 5, 17)), at(&uri, &[(0, 33)]));
    assert_eq!(sites(&lsp.definition(&uri, 6, 19)), at(&uri, &[(1, 30)]));
    let renamed = "oo::class create Actual { method greet {} { return a } }\noo::class create Kid { method hello {} { return k } }\nputs [[Kid new] hello]\nrename Kid Saved\ninterp alias {} Kid {} Actual\nputs [[Kid new] greet]\nputs [[Saved new] hello]\n";
    for (line, character) in [(1, 30), (6, 19)] {
        let edits = rename_edits(&lsp.rename(&uri, line, character, "hello"));
        assert_eq!(apply_edits(INDIRECT_HEAD_SRC, &edits, &uri), renamed);
    }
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
