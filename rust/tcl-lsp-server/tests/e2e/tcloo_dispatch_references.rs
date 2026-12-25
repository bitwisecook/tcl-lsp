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
    assert_eq!(title.trim_start_matches("at least "), "1 reference");
    assert_eq!(lens_sites, without_decl);

    // The override itself is referenced by nothing: its `next` reaches Shape.
    assert_eq!(sites(&lsp.references(&b, 2, 12, true)), at(&b, &[(2, 11)]));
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
    assert_eq!(title.trim_start_matches("at least "), "3 references");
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
    assert_eq!(title.trim_start_matches("at least "), "2 references");
    assert_eq!(lens_sites, expected);
    assert_eq!(sites(&lsp.definition(&uri, 2, 33)), at(&uri, &[(1, 16)]));
    assert_eq!(sites(&lsp.definition(&uri, 5, 24)), at(&uri, &[(1, 16)]));
    let edits = rename_edits(&lsp.rename(&uri, 1, 17, "build"));
    assert_eq!(
        apply_edits(CLASS_OBJECT_SRC, &edits, &uri),
        "oo::class create C {\n    self method build {} { return 1 }\n    method go {} { [self class] build }\n}\nset o [C new]\n[info object class $o] build\n",
    );
}

#[test]
fn class_object_receivers_find_methods_installed_on_the_object_2599() {
    // Both substitutions dispatch the method on ::lib::C under Tcl 8.6
    // and 9.0. Another class with the same tail keeps its own method.
    let src = "namespace eval lib {\n    oo::class create C {\n        method go {} { [self class] make }\n    }\n    oo::objdefine C method make {} { return lib }\n}\nnamespace eval other {\n    oo::class create C {}\n    oo::objdefine C method make {} { return other }\n}\nset o [::lib::C new]\nputs [[info object class $o] make]\nputs [$o go]\nputs [::other::C make]\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    let decl = at(&uri, &[(4, 27)]);
    let expected = at(&uri, &[(2, 36), (11, 29)]);
    assert_eq!(sites(&lsp.references(&uri, 4, 27, false)), expected);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 4));
    assert_eq!(title.trim_start_matches("at least "), "2 references");
    assert_eq!(lens_sites, expected);
    assert_eq!(sites(&lsp.definition(&uri, 2, 37)), decl);
    assert_eq!(sites(&lsp.definition(&uri, 11, 30)), decl);
    assert_eq!(sites(&lsp.definition(&uri, 13, 18)), at(&uri, &[(8, 27)]));
    let edits = rename_edits(&lsp.rename(&uri, 4, 27, "build"));
    let renamed = apply_edits(src, &edits, &uri);
    let expected = src
        .replace(
            "method make {} { return lib }",
            "method build {} { return lib }",
        )
        .replace("[self class] make", "[self class] build")
        .replace(
            "[info object class $o] make",
            "[info object class $o] build",
        );
    assert_eq!(renamed, expected);
}

#[test]
fn class_object_methods_follow_an_explicit_class_import_2599() {
    // Tcl 8.6.18, 9.0.5 and 9.1.0 print `lib`: the imported `C` is ::lib::C.
    let src = "namespace eval lib {\n    namespace export C\n    oo::class create C {}\n    oo::objdefine C method make {} { return lib }\n}\nnamespace eval user {\n    namespace import ::lib::C\n    puts [C make]\n}\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    let expected = at(&uri, &[(7, 12)]);
    assert_eq!(sites(&lsp.references(&uri, 3, 27, false)), expected);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 3));
    assert_eq!(title.trim_start_matches("at least "), "1 reference");
    assert_eq!(lens_sites, expected);
    assert_eq!(sites(&lsp.definition(&uri, 7, 13)), at(&uri, &[(3, 27)]));
    let edits = rename_edits(&lsp.rename(&uri, 3, 27, "build"));
    assert_eq!(apply_edits(src, &edits, &uri), src.replace("make", "build"));
}

// #2596 — a constructor substitution (`[C new]`, `[C create NAME]`) is an
// instance receiver: `[C new] m` dispatches `m` on the fresh object.

const NEW_RECEIVER_SRC: &str = "oo::class create Base {\n    method greet {} { return b }\n}\noo::class create Kid {\n    superclass Base\n    method greet {} { return \"kid>[next]\" }\n}\nputs [[Kid new] greet]\n";

/// The issue's oracle program: tclsh 8.6.18, 9.0.5 and 9.1.0 print
/// `kid>b`, before and after either rename.
#[test]
fn constructor_substitution_receiver_is_a_method_reference_2596() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, NEW_RECEIVER_SRC);
    let expected = at(&uri, &[(7, 16)]);
    assert_eq!(sites(&lsp.references(&uri, 5, 11, false)), expected);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 5));
    assert_eq!(title.trim_start_matches("at least "), "1 reference");
    assert_eq!(lens_sites, expected);
    assert_eq!(
        sites(&lsp.references(&uri, 7, 17, true)),
        at(&uri, &[(5, 11), (7, 16)])
    );
    // `Base::greet` keeps its `next` and, like `$k greet` on a `Kid`, the
    // override family's direct call.
    let base = at(&uri, &[(5, 35), (7, 16)]);
    assert_eq!(sites(&lsp.references(&uri, 1, 11, false)), base);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 1));
    assert_eq!(title.trim_start_matches("at least "), "2 references");
    assert_eq!(lens_sites, base);
    assert_eq!(sites(&lsp.definition(&uri, 7, 17)), at(&uri, &[(5, 11)]));
    let renamed = NEW_RECEIVER_SRC.replace("greet", "hello");
    for (line, character) in [(5, 11), (7, 17)] {
        let edits = rename_edits(&lsp.rename(&uri, line, character, "hello"));
        assert_eq!(apply_edits(NEW_RECEIVER_SRC, &edits, &uri), renamed);
    }
}

/// tclsh 8.6.18, 9.0.5 and 9.1.0 print `o b b o 1 1`: both inherited calls
/// reach `Base::greet`, `other`'s `Kid` keeps its own method, and neither an
/// unexported manufacturer nor a non-manufacturer word makes an instance.
#[test]
fn constructor_substitution_receivers_follow_class_resolution_2596() {
    let src = "oo::class create Base {\n    method greet {} { return b }\n}\noo::class create Kid {\n    superclass Base\n}\noo::class create Sealed {\n    self unexport new\n    method greet {} { return s }\n}\nnamespace eval other {\n    oo::class create Kid {\n        method greet {} { return o }\n    }\n    puts [[Kid new] greet]\n}\nproc run {} { return [[Kid create k1] greet] }\nputs [[Kid new] greet]\nputs [run]\nputs [[other::Kid new] greet]\nputs [catch {[Sealed new] greet}]\nputs [catch {[Kid make] greet}]\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    let base = at(&uri, &[(16, 38), (17, 16)]);
    assert_eq!(sites(&lsp.references(&uri, 1, 11, false)), base);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 1));
    assert_eq!(title.trim_start_matches("at least "), "2 references");
    assert_eq!(lens_sites, base);
    let other = at(&uri, &[(14, 20), (19, 23)]);
    assert_eq!(sites(&lsp.references(&uri, 12, 15, false)), other);
    assert!(sites(&lsp.references(&uri, 8, 11, false)).is_empty());
    assert_eq!(sites(&lsp.definition(&uri, 16, 39)), at(&uri, &[(1, 11)]));
    assert_eq!(sites(&lsp.definition(&uri, 17, 17)), at(&uri, &[(1, 11)]));
    assert_eq!(sites(&lsp.definition(&uri, 14, 21)), at(&uri, &[(12, 15)]));
    assert_eq!(sites(&lsp.definition(&uri, 19, 24)), at(&uri, &[(12, 15)]));
    assert!(sites(&lsp.definition(&uri, 20, 27)).is_empty());
    assert!(sites(&lsp.definition(&uri, 21, 25)).is_empty());
    let edits = rename_edits(&lsp.rename(&uri, 1, 11, "hello"));
    let expected = src
        .replace(
            "method greet {} { return b }",
            "method hello {} { return b }",
        )
        .replace(
            "}\nproc run {} { return [[Kid create k1] greet] }\nputs [[Kid new] greet]\n",
            "}\nproc run {} { return [[Kid create k1] hello] }\nputs [[Kid new] hello]\n",
        );
    assert_eq!(apply_edits(src, &edits, &uri), expected);
}

const XF_CLASSES_SRC: &str = "oo::class create Base {\n    method greet {} { return b }\n}\noo::class create Kid {\n    superclass Base\n}\n";

const XF_CONSUMER_SRC: &str = "set k [Kid new]\nputs [$k greet]\nputs [[Kid new] greet]\nproc run {} { return [[Kid create k1] greet] }\nputs [run]\nnamespace eval other {\n    oo::class create Kid {\n        method greet {} { return o }\n    }\n    puts [[Kid new] greet]\n}\n";

/// A document that only uses the classes: the two files sourced together
/// print `b b b o` under tclsh 8.6.18, 9.0.5 and 9.1.0, before and after the
/// rename.  `other`'s own `Kid` keeps its call.
#[test]
fn cross_file_constructor_substitution_receivers_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, XF_CLASSES_SRC);
    lsp.open_ready(&b, XF_CONSUMER_SRC);
    let expected = at(&b, &[(1, 9), (2, 16), (3, 38)]);
    assert_eq!(sites(&lsp.references(&a, 1, 11, false)), expected);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &a, 1));
    assert_eq!(title.trim_start_matches("at least "), "3 references");
    assert_eq!(lens_sites, expected);
    assert_eq!(sites(&lsp.references(&b, 2, 17, false)), expected);
    assert_eq!(sites(&lsp.definition(&b, 2, 17)), at(&a, &[(1, 11)]));
    assert_eq!(sites(&lsp.definition(&b, 3, 39)), at(&a, &[(1, 11)]));
    assert_eq!(sites(&lsp.definition(&b, 9, 21)), at(&b, &[(7, 15)]));
    let renamed_consumer = XF_CONSUMER_SRC.replacen("greet", "hello", 3);
    for (uri, line, character) in [(&a, 1, 11), (&b, 2, 17)] {
        let edits = rename_edits(&lsp.rename(uri, line, character, "hello"));
        assert_eq!(
            apply_edits(XF_CLASSES_SRC, &edits, &a),
            XF_CLASSES_SRC.replace("greet", "hello")
        );
        assert_eq!(apply_edits(XF_CONSUMER_SRC, &edits, &b), renamed_consumer);
    }
}

const XF_OTHER_KID_SRC: &str = "namespace eval other {\n    oo::class create Kid {\n        method greet {} { return o }\n    }\n}\n";

const XF_AMBIGUOUS_CONSUMER_SRC: &str =
    "puts [[Kid new] greet]\nnamespace eval other {\n    puts [[Kid new] greet]\n}\n";

/// A consumer resolves `Kid` against every workspace class: inside
/// `namespace eval other` it is the third file's `::other::Kid`.  The files
/// sourced together print `b o` under tclsh 8.6.18, 9.0.5 and 9.1.0, before
/// and after the rename; renaming the `other` call too fails with `unknown
/// method "hello"`.
#[test]
fn consumer_constructor_substitution_resolves_against_workspace_classes_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let c = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, XF_CLASSES_SRC);
    lsp.open_ready(&c, XF_OTHER_KID_SRC);
    lsp.open_ready(&b, XF_AMBIGUOUS_CONSUMER_SRC);
    let base = at(&b, &[(0, 16)]);
    assert_eq!(sites(&lsp.references(&a, 1, 11, false)), base);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &a, 1));
    assert_eq!(title.trim_start_matches("at least "), "1 reference");
    assert_eq!(lens_sites, base);
    assert_eq!(sites(&lsp.references(&c, 2, 15, false)), at(&b, &[(2, 20)]));
    assert_eq!(sites(&lsp.definition(&b, 0, 17)), at(&a, &[(1, 11)]));
    assert_eq!(sites(&lsp.definition(&b, 2, 21)), at(&c, &[(2, 15)]));
    let edits = rename_edits(&lsp.rename(&a, 1, 11, "hello"));
    assert_eq!(
        apply_edits(XF_AMBIGUOUS_CONSUMER_SRC, &edits, &b),
        XF_AMBIGUOUS_CONSUMER_SRC.replacen("greet", "hello", 1)
    );
    assert_eq!(apply_edits(XF_OTHER_KID_SRC, &edits, &c), XF_OTHER_KID_SRC);
}

/// A backslash-newline between the substitution and the method word is one
/// separator: tclsh 8.6.18, 9.0.5 and 9.1.0 print `k`, before and after the
/// rename.
#[test]
fn constructor_substitution_receiver_across_a_line_continuation_2596() {
    let src = "oo::class create Kid {\n    method greet {} { return k }\n}\nputs [[Kid new] \\\n    greet]\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    let expected = at(&uri, &[(4, 4)]);
    assert_eq!(sites(&lsp.references(&uri, 1, 11, false)), expected);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 1));
    assert_eq!(title.trim_start_matches("at least "), "1 reference");
    assert_eq!(lens_sites, expected);
    let edits = rename_edits(&lsp.rename(&uri, 1, 11, "hello"));
    assert_eq!(
        apply_edits(src, &edits, &uri),
        src.replace("greet", "hello")
    );
}

const XF_SHADOW_PROC_SRC: &str = "oo::class create Actual {\n    method greet {} { return a }\n}\nnamespace eval other {\n    proc Kid {args} { return [Actual new] }\n}\n";

/// A workspace proc shadows a class just as a class does: inside `namespace
/// eval other`, `Kid` is the third file's `::other::Kid` proc.  The files
/// sourced together print `b a` under tclsh 8.6.18, 9.0.5 and 9.1.0, before
/// and after the rename.
#[test]
fn consumer_constructor_substitution_respects_workspace_procs_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let d = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, XF_CLASSES_SRC);
    lsp.open_ready(&d, XF_SHADOW_PROC_SRC);
    lsp.open_ready(&b, XF_AMBIGUOUS_CONSUMER_SRC);
    let base = at(&b, &[(0, 16)]);
    assert_eq!(sites(&lsp.references(&a, 1, 11, false)), base);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &a, 1));
    assert_eq!(title.trim_start_matches("at least "), "1 reference");
    assert_eq!(lens_sites, base);
    assert_ne!(sites(&lsp.definition(&b, 2, 21)), at(&a, &[(1, 11)]));
    let edits = rename_edits(&lsp.rename(&a, 1, 11, "hello"));
    assert_eq!(
        apply_edits(XF_AMBIGUOUS_CONSUMER_SRC, &edits, &b),
        XF_AMBIGUOUS_CONSUMER_SRC.replacen("greet", "hello", 1)
    );
    assert_eq!(
        apply_edits(XF_SHADOW_PROC_SRC, &edits, &d),
        XF_SHADOW_PROC_SRC
    );
}

const MIXED_SRC: &str = "oo::class create Kid {\n    method greet {} { return k }\n}\nputs [[Kid new] greet]\nnamespace eval other {\n    puts [[Kid new] greet]\n}\n";

/// A document that declares `::Kid` and also calls `[Kid new] greet` inside
/// `namespace eval other`, where a second file declares `::other::Kid`: the
/// files print `k o` under tclsh 8.6.18, 9.0.5 and 9.1.0, before and after
/// either rename.
#[test]
fn mixed_document_constructor_substitution_follows_the_program_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let c = unique_uri("tcl");
    lsp.open_ready(&a, MIXED_SRC);
    lsp.open_ready(&c, XF_OTHER_KID_SRC);
    let kid = at(&a, &[(3, 16)]);
    assert_eq!(sites(&lsp.references(&a, 1, 11, false)), kid);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &a, 1));
    assert_eq!(title.trim_start_matches("at least "), "1 reference");
    assert_eq!(lens_sites, kid);
    let edits = rename_edits(&lsp.rename(&a, 1, 11, "hello"));
    assert_eq!(
        apply_edits(MIXED_SRC, &edits, &a),
        MIXED_SRC.replacen("greet", "hello", 2)
    );
    assert_eq!(apply_edits(XF_OTHER_KID_SRC, &edits, &c), XF_OTHER_KID_SRC);
    assert_eq!(sites(&lsp.definition(&a, 5, 21)), at(&c, &[(2, 15)]));
    assert_eq!(sites(&lsp.references(&a, 5, 21, false)), at(&a, &[(5, 20)]));
    let edits = rename_edits(&lsp.rename(&a, 5, 21, "hello"));
    assert_eq!(
        apply_edits(MIXED_SRC, &edits, &a),
        "oo::class create Kid {\n    method greet {} { return k }\n}\nputs [[Kid new] greet]\nnamespace eval other {\n    puts [[Kid new] hello]\n}\n"
    );
    assert_eq!(
        apply_edits(XF_OTHER_KID_SRC, &edits, &c),
        XF_OTHER_KID_SRC.replace("greet", "hello")
    );
}

const XF_SELF_NEW_CLASS_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Kid {\n    self method new {} { return [Actual new] }\n    method greet {} { return k }\n}\n";

const XF_SELF_NEW_CONSUMER_SRC: &str = "puts [[Kid new] greet]\n";

/// The same override seen from a pure consumer: the class file publishes
/// its class-side `new`, so the consumer's `[Kid new] greet` is not
/// `Kid::greet`'s.
#[test]
fn consumer_class_side_manufacturer_override_constructs_nothing_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, XF_SELF_NEW_CLASS_SRC);
    lsp.open_ready(&b, XF_SELF_NEW_CONSUMER_SRC);
    assert_eq!(sites(&lsp.references(&a, 3, 11, false)), Sites::new());
    let edits = rename_edits(&lsp.rename(&a, 3, 11, "hello"));
    assert_eq!(
        apply_edits(XF_SELF_NEW_CONSUMER_SRC, &edits, &b),
        XF_SELF_NEW_CONSUMER_SRC
    );
}

const XF_MIXIN_NEW_CLASS_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create M { method new {} { return [Actual new] } }\noo::class create Kid {\n    self mixin M\n    method greet {} { return k }\n}\n";

const XF_FILTER_NEW_CLASS_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Kid {\n    self {\n        method swap args { return [Actual new] }\n        filter swap\n    }\n    method greet {} { return k }\n}\n";

/// A class-side mixin or filter seen from a pure consumer: with the class
/// file sourced first, tclsh 8.6.18, 9.0.5 and 9.1.0 print `a` for the
/// consumer's `[Kid new] greet`, so it is not `Kid::greet`'s.
#[test]
fn consumer_class_side_mixin_or_filter_constructs_nothing_2596() {
    for (class_src, greet_line) in [(XF_MIXIN_NEW_CLASS_SRC, 4), (XF_FILTER_NEW_CLASS_SRC, 6)] {
        let mut lsp = Lsp::tcl();
        let a = unique_uri("tcl");
        let b = unique_uri("tcl");
        lsp.open_ready(&a, class_src);
        lsp.open_ready(&b, XF_SELF_NEW_CONSUMER_SRC);
        assert_eq!(
            sites(&lsp.references(&a, greet_line, 11, false)),
            Sites::new(),
            "{class_src}"
        );
        assert_ne!(
            sites(&lsp.definition(&b, 0, 17)),
            at(&a, &[(i64::from(greet_line), 11)]),
            "{class_src}"
        );
        let edits = rename_edits(&lsp.rename(&a, greet_line, 11, "hello"));
        assert_eq!(
            apply_edits(XF_SELF_NEW_CONSUMER_SRC, &edits, &b),
            XF_SELF_NEW_CONSUMER_SRC,
            "{class_src}"
        );
    }
}

const XF_META_MIXIN_NEW_CLASS_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create M { method new {} { return [Actual new] } }\noo::class create Meta { superclass oo::class; mixin M }\nMeta create Kid {\n    method greet {} { return k }\n}\n";

const XF_META_FILTER_NEW_CLASS_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Swap {\n    superclass oo::class\n    method swap args { return [Actual new] }\n    filter swap\n}\noo::class create Meta { superclass Swap }\nMeta create Kid {\n    method greet {} { return k }\n}\n";

/// A metaclass's mixin, or a filter its superclass declares, seen from a
/// pure consumer: with the class file sourced first, tclsh 8.6.18, 9.0.5 and
/// 9.1.0 print `a` for the consumer's `[Kid new] greet`.
#[test]
fn consumer_metaclass_mixin_or_filter_constructs_nothing_2596() {
    for (class_src, greet_line) in [
        (XF_META_MIXIN_NEW_CLASS_SRC, 4),
        (XF_META_FILTER_NEW_CLASS_SRC, 8),
    ] {
        let mut lsp = Lsp::tcl();
        let a = unique_uri("tcl");
        let b = unique_uri("tcl");
        lsp.open_ready(&a, class_src);
        lsp.open_ready(&b, XF_SELF_NEW_CONSUMER_SRC);
        assert_eq!(
            sites(&lsp.references(&a, greet_line, 11, false)),
            Sites::new(),
            "{class_src}"
        );
        assert_ne!(
            sites(&lsp.definition(&b, 0, 17)),
            at(&a, &[(i64::from(greet_line), 11)]),
            "{class_src}"
        );
        let edits = rename_edits(&lsp.rename(&a, greet_line, 11, "hello"));
        assert_eq!(
            apply_edits(XF_SELF_NEW_CONSUMER_SRC, &edits, &b),
            XF_SELF_NEW_CONSUMER_SRC,
            "{class_src}"
        );
    }
}

const XF_NAMESPACED_META_CLASS_SRC: &str = "oo::class create Actual { method greet {} { return a } }\nnamespace eval lib {\n    oo::class create Meta { superclass oo::class; method new args { return [::Actual new] } }\n    Meta create Kid {\n        method greet {} { return k }\n    }\n}\n";

const XF_NAMESPACED_META_CONSUMER_SRC: &str = "puts [[::lib::Kid new] greet]\n";

/// A metaclass written relatively inside `namespace eval lib` is `::lib::Meta`,
/// whose `method new` answers `::lib::Kid new`: with the class file sourced
/// first, tclsh 8.6.18, 9.0.5 and 9.1.0 print `a`.
#[test]
fn consumer_namespaced_metaclass_manufacturer_constructs_nothing_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, XF_NAMESPACED_META_CLASS_SRC);
    lsp.open_ready(&b, XF_NAMESPACED_META_CONSUMER_SRC);
    assert_eq!(sites(&lsp.references(&a, 4, 15, false)), Sites::new());
    assert_ne!(sites(&lsp.definition(&b, 0, 24)), at(&a, &[(4, 15)]));
    let edits = rename_edits(&lsp.rename(&a, 4, 15, "hello"));
    assert_eq!(
        apply_edits(XF_NAMESPACED_META_CONSUMER_SRC, &edits, &b),
        XF_NAMESPACED_META_CONSUMER_SRC
    );
}

const XF_OBJDEFINE_NEW_CLASS_SRC: &str = "oo::class create Actual { method greet {} { return a } }\noo::class create Kid {\n    method greet {} { return k }\n}\noo::objdefine Kid method new {} { return [Actual new] }\n";

/// `oo::objdefine Kid method new` seen from a pure consumer: with the class
/// file sourced first, tclsh 8.6.18, 9.0.5 and 9.1.0 print `a`.
#[test]
fn consumer_objdefine_manufacturer_override_constructs_nothing_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, XF_OBJDEFINE_NEW_CLASS_SRC);
    lsp.open_ready(&b, XF_SELF_NEW_CONSUMER_SRC);
    assert_eq!(sites(&lsp.references(&a, 2, 11, false)), Sites::new());
    assert_ne!(sites(&lsp.definition(&b, 0, 17)), at(&a, &[(2, 11)]));
    let edits = rename_edits(&lsp.rename(&a, 2, 11, "hello"));
    assert_eq!(
        apply_edits(XF_SELF_NEW_CONSUMER_SRC, &edits, &b),
        XF_SELF_NEW_CONSUMER_SRC
    );
}

const PREPEND_ALIAS_HEAD_SRC: &str = "oo::class create Actual {\n    method greet {} { return a }\n    self method make args { return [Actual new] }\n}\noo::class create Kid { method greet {} { return k } }\ninterp alias {} Kid {} Actual make\nputs [[Kid new] greet]\n";

/// An alias that prepends arguments runs `Actual make new`, not a
/// manufacturer of `Kid`: tclsh 8.6.18, 9.0.5 and 9.1.0 print `a`, and fail
/// with `unknown method "hello"` if the call is renamed with `Kid::greet`.
#[test]
fn constructor_head_through_an_argument_prepending_alias_constructs_nothing_2596() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, PREPEND_ALIAS_HEAD_SRC);
    assert_eq!(sites(&lsp.references(&uri, 4, 30, false)), Sites::new());
    assert_ne!(sites(&lsp.definition(&uri, 6, 17)), at(&uri, &[(4, 30)]));
    // Nothing here says what `Actual make` returns, so the rename is refused
    // and leaves no call behind.
    assert_ne!(
        lsp.rename_error(&uri, 4, 30, "hello"),
        serde_json::Value::Null
    );
}

const IMPORT_ORDER_HEAD_SRC: &str = "oo::class create Kid { method greet {} { return global } }\nnamespace eval pkg {\n    oo::class create Kid { method greet {} { return pkg } }\n    namespace export Kid\n}\nnamespace eval other {\n    puts [[Kid new] greet]\n    namespace import ::pkg::Kid\n    puts [[Kid new] greet]\n    namespace forget ::pkg::Kid\n    puts [[Kid new] greet]\n}\n";

/// An imported class command exists from the `namespace import` until the
/// `namespace forget`: tclsh 8.6.18, 9.0.5 and 9.1.0 print `global pkg
/// global`, and still do after either `greet` is renamed with the edits
/// asserted here.
#[test]
fn constructor_heads_honour_import_order_2596() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, IMPORT_ORDER_HEAD_SRC);
    assert_eq!(
        sites(&lsp.references(&uri, 0, 30, false)),
        at(&uri, &[(6, 20), (10, 20)])
    );
    assert_eq!(
        sites(&lsp.references(&uri, 2, 34, false)),
        at(&uri, &[(8, 20)])
    );
    assert_eq!(sites(&lsp.definition(&uri, 8, 21)), at(&uri, &[(2, 34)]));
    // The other two fall back to the global class this file declares, which
    // definition leaves to the program; they are never the import's.
    for line in [6, 10] {
        assert_ne!(
            sites(&lsp.definition(&uri, line, 21)),
            at(&uri, &[(2, 34)]),
            "line {line}"
        );
    }
    let mut rename_lines = |line: u32, character: u32, lines: &[usize]| {
        let edits = rename_edits(&lsp.rename(&uri, line, character, "hello"));
        let expected: Vec<String> = IMPORT_ORDER_HEAD_SRC
            .split('\n')
            .enumerate()
            .map(|(i, text)| {
                if lines.contains(&i) {
                    text.replacen("greet", "hello", 1)
                } else {
                    text.to_owned()
                }
            })
            .collect();
        assert_eq!(
            apply_edits(IMPORT_ORDER_HEAD_SRC, &edits, &uri),
            expected.join("\n")
        );
    };
    rename_lines(2, 34, &[2, 8]);
    rename_lines(0, 30, &[0, 6, 10]);
}

// #2588 — objects a constructor names, in another file and by qualified name.

const BROWSER_SRC: &str =
    "oo::class create Browser {\n    method startBrowser {exe address tmpfile} { return 0 }\n}\n";

const NAMED_BROWSER_SRC: &str = "Browser create br\nbr startBrowser 1 2 3\nset o [Browser create ::br2]\n::br2 startBrowser 1 2 3\n$o startBrowser 1 2 3\n";

/// tclsh 8.6.18, 9.0.5 and 9.1.0 print `0` for all three calls.
#[test]
fn named_objects_are_method_receivers_2588() {
    let mut lsp = Lsp::tcl();
    let class = unique_uri("tcl");
    let consumer = unique_uri("tcl");
    lsp.open_ready(&class, BROWSER_SRC);
    lsp.open_ready(&consumer, NAMED_BROWSER_SRC);
    assert_eq!(
        sites(&lsp.references(&class, 1, 12, false)),
        at(&consumer, &[(1, 3), (3, 6), (4, 3)])
    );
    let mut lsp = Lsp::tcl();
    let single = unique_uri("tcl");
    lsp.open_ready(&single, &format!("{BROWSER_SRC}{NAMED_BROWSER_SRC}"));
    assert_eq!(
        sites(&lsp.references(&single, 1, 12, false)),
        at(&single, &[(4, 3), (6, 6), (7, 3)])
    );
}

// #2590 — `tailcall my m`, `forward … my m` and `filter m`.

const MEMBER_WORDS_SRC: &str = "oo::class create Browser {\n    method StartBrowser {exe address tmpfile} { return 0 }\n    method Go {} { tailcall my StartBrowser a b c }\n}\noo::define Browser forward Fwd my StartBrowser\noo::define Browser filter StartBrowser\n";

#[test]
fn tailcall_forward_and_filter_words_are_method_references_2590() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, MEMBER_WORDS_SRC);
    assert_eq!(
        sites(&lsp.references(&uri, 1, 12, false)),
        at(&uri, &[(2, 31), (4, 34), (5, 26)])
    );
    let edits = rename_edits(&lsp.rename(&uri, 1, 12, "OpenBrowser"));
    assert_eq!(
        apply_edits(MEMBER_WORDS_SRC, &edits, &uri),
        MEMBER_WORDS_SRC.replace("StartBrowser", "OpenBrowser")
    );
}

const XF_SAVED_CLASS_SRC: &str = "oo::class create Base {\n    method greet {} { return b }\n}\nset ::saved [Base new]\noo::class create Kid {}\n";

/// `[Kid new]` in `::other` may be the object made in the class's own file:
/// the files sourced together print `b` under tclsh 8.6.18, 9.0.5 and 9.1.0,
/// so a rename that left `greet` behind would break the call.
#[test]
fn a_method_rename_is_refused_where_a_command_may_hand_back_an_instance() {
    let own_new =
        "oo::class create ::other::Kid {\n    self method new {} { return $::saved }\n}\n";
    let redefined = "oo::class create Actual {}\nnamespace eval other {\n    oo::class create Kid { self method new {} { return $::saved } }\n    oo::define Kid self method extra {} { return [Actual new] }\n}\n";
    for maker in [
        "namespace eval other {\n    proc Kid {args} { return $::saved }\n}\n",
        "namespace eval other {\n    proc Kid {args} { set k $::saved; return $k }\n}\n",
        own_new,
        redefined,
    ] {
        let mut lsp = Lsp::tcl();
        let a = unique_uri("tcl");
        let d = unique_uri("tcl");
        let b = unique_uri("tcl");
        lsp.open_ready(&a, XF_SAVED_CLASS_SRC);
        lsp.open_ready(&d, maker);
        lsp.open_ready(&b, "namespace eval other { puts [[Kid new] greet] }\n");
        let refusal = lsp.rename_error(&a, 1, 11, "hello");
        assert!(refusal["message"].is_string(), "{maker}: {refusal}");
    }
}
