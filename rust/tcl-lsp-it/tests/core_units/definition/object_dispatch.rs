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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_nav::definition::definition;

fn analyse(source: &str) -> tcl_diagnostics::analyser::AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6")
}

#[test]
fn definition_resolves_a_method_return_captured_dispatch() {
    crate::install_surfaces();
    // `instance_classes` never binds `b` from a method return, so
    // go-to-definition on the consuming `$b greet` has only the lattice's
    // scope-keyed singleton to resolve through — the same accessor every
    // dispatch consumer reads.
    let src = "oo::class create A { method make {} { ::return [::B new] } }\n\
                       oo::class create B { method greet {} { ::return \"hi\" } }\n\
                       set a [A new]\n\
                       set b [$a make]\n\
                       $b greet\n";
    let analysis = analyse(src);
    // Cursor on `greet` at the `$b greet` call site (line 4, col 4).
    let locs = definition(src, 4, 4, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(
        locs[0].start_line, 1,
        "must resolve to ::B::greet's declaration: {locs:?}"
    );
}

#[test]
fn definition_bare_sibling_method_call_without_link_abstains() {
    crate::install_surfaces();
    // FP — a bareword sibling method call is NOT
    // actually reachable from another method's body unless `link`
    // exposed it that way; real tclsh: "invalid command name". Must
    // abstain rather than falsely resolve.
    let src =
        "oo::class create C {\n    method greet {} {}\n    method twice {} { greet ; greet }\n}\n";
    let analysis = analyse(src);
    // Cursor on the first `greet` in the `twice` body.
    // Line 2: `    method twice {} { greet ; greet }`
    // Col 22 lands on the `g` of the first `greet`.
    let locs = definition(src, 2, 22, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn definition_linked_sibling_method_call_resolves() {
    crate::install_surfaces();
    // TP — `link greet` (called from the constructor) makes `greet`
    // genuinely bareword-callable from every method body of this class, so
    // the bare call resolves to the method's declaration.
    let src = "oo::class create C {\n    constructor {} { link greet }\n    method greet {} {}\n    method twice {} { greet ; greet }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0");
    // Line 3: `    method twice {} { greet ; greet }` — same text/col
    // as the un-linked test above, one line further down.
    let locs = definition(src, 3, 22, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // The method declaration is now on line 2.
    assert_eq!(locs[0].start_line, 2);
}

#[test]
fn definition_my_dispatch_resolves_when_class_extended_via_separate_oo_define() {
    crate::install_surfaces();
    // `Gadget` is
    // created via `oo::class create` with no body, then every method —
    // including the `my Helper` call site itself — is added via a
    // *separate*, later `oo::define Gadget { ... }` block. This is
    // exactly the real corpus shape (`ticklecharts::chart`: `oo::class
    // create` at one line, all methods added via a later `oo::define`).
    // tclsh9.0/8.6 both prove `my Helper` genuinely dispatches to
    // `Helper` here — go-to-definition must resolve it, not abstain.
    let src = "oo::class create Gadget {\n    variable _x\n}\noo::define Gadget {\n    method Helper {} { return hi }\n    method Caller {} { my Helper }\n}\n";
    let analysis = analyse(src);
    // Line 5: `    method Caller {} { my Helper }` — cursor on the
    // `Helper` word inside `my Helper` (col 26).
    let locs = definition(src, 5, 26, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // The `Helper` method declaration is on line 4.
    assert_eq!(locs[0].start_line, 4);
}

#[test]
fn definition_bare_sibling_classmethod_call_without_link_abstains() {
    crate::install_surfaces();
    // FP — same shape as the method case above,
    // for `classmethod`.
    let src =
        "oo::class create C {\n    classmethod factory {} {}\n    method use {} { factory }\n}\n";
    let analysis = analyse(src);
    // Line 2: `    method use {} { factory }`
    // Cursor on `factory` (col 20).
    let locs = definition(src, 2, 20, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn definition_linked_sibling_classmethod_call_resolves() {
    crate::install_surfaces();
    // TP — `link factory` makes the classmethod
    // call resolve.
    let src = "oo::class create C {\n    constructor {} { link factory }\n    classmethod factory {} {}\n    method use {} { factory }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0");
    // Line 3: `    method use {} { factory }` — same text/col as the
    // un-linked test above, one line further down.
    let locs = definition(src, 3, 20, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // The classmethod declaration is now on line 2.
    assert_eq!(locs[0].start_line, 2);
}

#[test]
fn definition_jumps_to_constructor_keyword() {
    crate::install_surfaces();
    // Bare `constructor` inside a class body jumps to the
    // constructor's declaration.
    let src = "oo::class create C {\n    constructor {arg} {}\n    method touch_ctor {} { constructor }\n}\n";
    let analysis = analyse(src);
    // Cursor on `constructor` in the `touch_ctor` body
    // (line 2 col 27).
    let locs = definition(src, 2, 27, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // The analyser anchors the constructor's ``name_span``
    // on the ``constructor`` keyword token (declared on
    // line 1).  The provider keeps a body-span fallback
    // for the empty-span case, but the keyword span is
    // populated here, so the jump lands on line 1.
    assert_eq!(locs[0].start_line, 1);
}

#[test]
fn definition_bare_sibling_property_call_without_link_abstains() {
    crate::install_surfaces();
    // FP — same rationale as the method/classmethod
    // cases above, for a Tcl 9.0+ `oo::configurable` `property`
    // accessor bareword call: `[length]` is not actually reachable
    // without a `link`; real tclsh: "invalid command name".
    let src = "oo::configurable create Widget {\n    property length -get {return 42}\n    method use {} { return [length] }\n}\n";
    let analysis = analyse(src);
    // Line 2: `    method use {} { return [length] }` — col 27 lands
    // on the `l` of `length`.
    let locs = definition(src, 2, 27, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn definition_member_lookup_skipped_outside_class_body() {
    crate::install_surfaces();
    // Same word outside the class body must not surface
    // the method definition.
    let src = "oo::class create C {\n    method greet {} {}\n}\ngreet\n";
    let analysis = analyse(src);
    // Cursor on the bare `greet` on line 3.
    let locs = definition(src, 3, 2, &analysis);
    // No proc / class / member named `greet` is in scope
    // here — the class-member lookup must not leak.
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn definition_resolves_obj_method_call() {
    crate::install_surfaces();
    // `set d [Dog new]` then `$d bark` — cursor on `bark`
    // jumps to the method declaration on Dog.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\n";
    let analysis = analyse(src);
    // Line 4 `$d bark` — `bark` starts at col 3.
    let locs = definition(src, 4, 3, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // `method bark` is on line 1.
    assert_eq!(locs[0].start_line, 1);
}

#[test]
fn definition_resolves_a_literal_foreach_installed_method() {
    crate::install_surfaces();
    // `alpha` has no written `method alpha` word anywhere —
    // its only textual appearance is inside the loop's own literal list
    // — but go-to-definition must still land somewhere real rather than
    // finding nothing, exactly as hover/outline/completion do.
    let src = concat!(
        "oo::class create Widget {\n",
        "    foreach m {alpha beta gamma} {\n",
        "        method $m {args} { return $args }\n",
        "    }\n",
        "}\n",
        "set d [Widget new]\n",
        "$d alpha\n",
    );
    let analysis = analyse(src);
    // Line 6 `$d alpha` — `alpha` starts at col 3.
    let locs = definition(src, 6, 3, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // The list `{alpha beta gamma}` is on line 1.
    assert_eq!(locs[0].start_line, 1, "{locs:?}");
}

#[test]
fn definition_resolves_obj_method_in_bracket() {
    crate::install_surfaces();
    // `[$d bark]` bracketed form.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\nputs [$d bark]\n";
    let analysis = analyse(src);
    // Line 4 `puts [$d bark]` — `bark` starts at col 9.
    let locs = definition(src, 4, 9, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 1);
}

#[test]
fn definition_obj_method_unknown_instance_falls_through() {
    crate::install_surfaces();
    // `$x bark` where `x` has no recorded class — no
    // instance-method resolution, falls through (and finds
    // nothing here).
    let src = "oo::class create Dog {\n    method bark {} {}\n}\n$x bark\n";
    let analysis = analyse(src);
    let locs = definition(src, 3, 3, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn definition_resolves_bare_created_instance_command_method() {
    crate::install_surfaces();
    // `Dog create rex` then `rex bark` — cursor on the bare
    // `bark` jumps to the method declaration, mirroring `$obj bark`.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nDog create rex\nrex bark\n";
    let analysis = analyse(src);
    // Line 4 `rex bark` — `bark` starts at col 4.
    let locs = definition(src, 4, 4, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 1);
}

#[test]
fn definition_bare_var_receiver_without_dollar_does_not_resolve() {
    crate::install_surfaces();
    // `set d [Dog new]` binds `d` as a variable; a bare `d bark` (no `$`)
    // is not a valid dispatch, so it must not resolve to the method.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\nd bark\n";
    let analysis = analyse(src);
    let locs = definition(src, 4, 2, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn classmethod_call_on_its_own_class_resolves() {
    crate::install_surfaces();
    // Native C9 classmethod on its original declaring class.
    let src = "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\nActiveRecord find foo bar\n";
    let analysis = Analyser::new().analyse(src, "tcl9.1").clone();
    let locs = definition(src, 3, 14, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 1);
    assert_eq!(locs[0].start_character, 16);
}

#[test]
fn classmethod_call_on_an_inheriting_subclass_resolves() {
    crate::install_surfaces();
    // Native C9 delegates inherit the original declaring-class method.
    let src = "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\noo::class create Table {\n    superclass ActiveRecord\n}\nTable find foo bar\n";
    let analysis = Analyser::new().analyse(src, "tcl9.1").clone();
    let locs = definition(src, 6, 7, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 1);
    assert_eq!(locs[0].start_character, 16);
}

#[test]
fn self_method_call_on_its_own_class_resolves() {
    crate::install_surfaces();
    // TP — requires BOTH Part 1 (self recognised at all) and Part 2
    // (the class-command receiver path).
    let src = "oo::class create Widget {\n    self method make {n} { return \"made $n\" }\n}\nWidget make gadget\n";
    let analysis = analyse(src);
    let locs = definition(src, 3, 8, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 1);
    assert_eq!(locs[0].start_character, 16);
}

#[test]
fn self_method_not_inherited_by_a_non_overriding_subclass() {
    crate::install_surfaces();
    // TN — the critical precision test for `is_self_method`: unlike
    // `ooutil`'s `classmethod`, a plain `self method` is NOT inherited
    // by a subclass's own bound command (confirmed against tclsh:
    // `Gadget make` raises `unknown method "make"`). A naive reuse of
    // the ordinary MRO walk (which DOES include Widget in Gadget's
    // MRO) would incorrectly resolve this.
    let src = "oo::class create Widget {\n    self method make {n} { return \"made $n\" }\n}\noo::class create Gadget {\n    superclass Widget\n}\nGadget make foo\n";
    let analysis = analyse(src);
    let locs = definition(src, 6, 8, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn instance_calling_a_classmethod_does_not_resolve() {
    crate::install_surfaces();
    // C8.6 provides no native classmethod worker or package extension.
    // C9's instance-side delegate is a distinct native forwarding protocol.
    let src = "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\nActiveRecord create rec1\nrec1 find foo bar\n";
    let analysis = analyse(src);
    let locs = definition(src, 4, 5, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn native_classmethod_requires_the_selected_engine_or_a_provider() {
    crate::install_surfaces();
    let source = "oo::class create C {classmethod find {} {return OK}}\nC find\n";
    let unavailable = Analyser::new().analyse(source, "tcl8.6").clone();
    assert_eq!(
        definition(source, 1, 2, &unavailable),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    let provided = Analyser::new().analyse(source, "tcl9.1").clone();
    let locations = definition(source, 1, 2, &provided);
    assert_eq!(locations.len(), 1, "{locations:?}");
    assert_eq!(locations[0].start_line, 0);
    assert_eq!(locations[0].start_character, 32);
}

#[test]
fn bare_var_receiver_without_a_bound_command_does_not_resolve_class_dispatch() {
    crate::install_surfaces();
    // TN — mirrors
    // `logical_receiver_candidates_keep_instance_and_class_buckets_together`: `d` is
    // a plain variable (never bound as a command by `create`), so
    // neither the instance-command branch nor the
    // class-command branch may fire for it.
    let src = "oo::class create ActiveRecord {\n    classmethod find {args} {}\n}\nset d [ActiveRecord new]\nd find foo bar\n";
    let analysis = Analyser::new().analyse(src, "tcl9.1").clone();
    let locs = definition(src, 4, 2, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}
