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
fn oo_class_constructor_emits_constructor_symbol() {
    crate::install_surfaces();
    let source = concat!(
        "oo::class create Dog {\n",
        "    constructor {name} { set n $name }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let cls = &symbols[0];
    let ctor: Vec<&DocumentSymbol> = cls
        .children
        .iter()
        .filter(|c| c.kind == SymbolKind::Constructor)
        .collect();
    assert_eq!(ctor.len(), 1);
    assert_eq!(ctor[0].name, "constructor");
    let detail = ctor[0].detail.as_deref().unwrap_or("");
    assert!(
        detail.contains("(name)"),
        "expected constructor detail to contain '(name)', got {detail:?}",
    );
}

#[test]
fn oo_configurable_property_emits_property_symbol() {
    crate::install_surfaces();
    // These declarations use the independently selected Tcl 9 source
    // grammar; the C8.6 refusal is asserted separately below.
    let source = concat!(
        "oo::configurable create Point {\n",
        "    property x y\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let cls = &symbols[0];
    let prop_names: Vec<&str> = cls
        .children
        .iter()
        .filter(|c| c.kind == SymbolKind::Property)
        .map(|c| c.name.as_str())
        .collect();
    assert!(prop_names.contains(&"x"), "expected property x");
    assert!(prop_names.contains(&"y"), "expected property y");
}

#[test]
fn original_outline_does_not_borrow_tcl9_member_roles_under_tcl86() {
    crate::install_surfaces();
    // docs/design/analysis/name-resolution-proofs/tcloo-configurable-bootstrap-definition-path.md

    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    // Native stock configurable availability is independently recorded by
    // naming.tcloo.configurable-bootstrap-definition-path; this test binds
    // the unavailable source factory/header and outline refusal only.
    for (source, method_name) in [
        (
            "oo::class create C {classmethod count {} {return 0}}",
            Some("count"),
        ),
        ("oo::configurable create C {property x y}", None),
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        let symbols = document_symbols_from_analysis(source, &analysis);
        assert!(
            symbols
                .iter()
                .flat_map(|symbol| &symbol.children)
                .all(|child| child.kind != SymbolKind::Property
                    && method_name != Some(child.name.as_str())),
            "unsupported source grammar must not recover UI member labels: {symbols:?}"
        );
    }
}

#[test]
fn oo_class_detail_lists_superclass() {
    crate::install_surfaces();
    let source = concat!("oo::class create Dog {\n", "    superclass Animal\n", "}\n",);
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let detail = symbols[0].detail.as_deref().unwrap_or("");
    assert!(
        detail.contains(": Animal"),
        "expected superclass in detail, got {detail:?}",
    );
}

#[test]
fn oo_class_detail_lists_non_default_metaclass() {
    crate::install_surfaces();
    let source = concat!(
        "oo::abstract create Shape {\n",
        "    method area {} {}\n",
        "}\n",
    );
    // tclsh 8.6: invalid command name "oo::abstract"; 9.0 creates ::Shape.
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let detail = symbols[0].detail.as_deref().unwrap_or("");
    assert!(
        detail.contains("oo::abstract"),
        "expected metaclass in detail, got {detail:?}",
    );
}

#[test]
fn oo_classmethod_detail_lists_classmethod_keyword() {
    crate::install_surfaces();
    // These declarations use the independently selected Tcl 9 source
    // grammar; the C8.6 refusal is asserted separately below.
    let source = concat!(
        "oo::class create Counter {\n",
        "    classmethod count {} { return 0 }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let cls = &symbols[0];
    let method = cls
        .children
        .iter()
        .find(|c| c.name == "count")
        .expect("expected classmethod 'count'");
    let detail = method.detail.as_deref().unwrap_or("");
    assert!(
        detail.contains("classmethod"),
        "expected 'classmethod' in detail, got {detail:?}",
    );
}

#[test]
fn oo_self_block_form_emits_class_side_method_symbols() {
    crate::install_surfaces();
    // TP. `self { method … }` is `self method …` spelled as
    // a block; both declare a method on the class *object*. Oracle
    // (tclsh 9.0.4 / 8.6.16, identical):
    //   oo::class create ::C { self { method make {n} {…} } }
    //   ::C make 7               -> made-7
    //   info object methods ::C  -> make      (class-object side)
    //   info class methods ::C   -> {}        (instance side untouched)
    // Only the prefix spelling reached the outline before the fix.
    for source in [
        concat!(
            "oo::class create Counter {\n",
            "    self {\n",
            "        method make {n} { return $n }\n",
            "        method reset {} { return 0 }\n",
            "    }\n",
            "    method tick {} { return 1 }\n",
            "}\n",
        ),
        concat!(
            "oo::class create Counter {}\n",
            "oo::define Counter {\n",
            "    self {\n",
            "        method make {n} { return $n }\n",
            "        method reset {} { return 0 }\n",
            "    }\n",
            "    method tick {} { return 1 }\n",
            "}\n",
        ),
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            let symbols = document_symbols(
                source,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            let cls = &symbols[0];
            let make = cls
                .children
                .iter()
                .find(|c| c.name == "make")
                .unwrap_or_else(|| panic!("expected `make` in outline for {dialect}"));
            assert_eq!(make.kind, SymbolKind::Method);
            assert_eq!(
                make.detail.as_deref(),
                Some("classmethod (n)"),
                "block-form `self method` must carry the same detail the \
                     prefix form does",
            );
            assert!(
                cls.children.iter().any(|c| c.name == "reset"),
                "every member of the block must be emitted, not just the first",
            );
            // The plain instance method alongside it is untouched.
            let tick = cls
                .children
                .iter()
                .find(|c| c.name == "tick")
                .expect("expected instance method `tick`");
            assert_eq!(tick.detail.as_deref(), Some("()"));
        }
    }
}

#[test]
fn oo_self_block_method_selection_range_covers_the_inner_name() {
    crate::install_surfaces();
    // The symbol must select the member's own name word inside the block,
    // not the enclosing `self` keyword — otherwise the outline jump lands
    // on the wrapper.
    let source = concat!(
        "oo::class create Counter {\n",
        "    self {\n",
        "        method make {n} { return $n }\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let make = symbols[0]
        .children
        .iter()
        .find(|c| c.name == "make")
        .expect("expected `make`");
    // Line 2 (0-based): `        method make {n} { return $n }`.
    assert_eq!(make.selection_range.start_line, 2);
    assert_eq!(make.selection_range.start_character, 15);
    assert_eq!(make.selection_range.end_character, 19);
}

#[test]
fn self_introspection_call_in_a_method_body_emits_no_symbol() {
    crate::install_surfaces();
    // TN. A `self` *introspection* call inside a method body
    // is not a definer member at all; it must contribute nothing to the
    // outline. (`self class` there is an ordinary command substitution —
    // tclsh returns the defining class, it declares nothing.)
    let source = concat!(
        "oo::class create Counter {\n",
        "    method whoami {} {\n",
        "        set c [self class]\n",
        "        return [self object]\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let names: Vec<&str> = symbols[0]
        .children
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["whoami"],
        "only the method itself is a symbol; `self class`/`self object` are not",
    );
}

#[test]
fn oo_self_block_deleted_member_is_not_in_the_outline() {
    crate::install_surfaces();
    // A member the same block goes on to delete must
    // not appear in the outline — a stale entry navigates to a name the
    // interpreter does not have. Oracle (tclsh 9.0.4 / 8.6.16, identical):
    //   oo::class create ::C1 {
    //       self { method gone {} {…} ; method kept {} {…} ; deletemethod gone }
    //   }
    //   info object methods ::C1  ->  kept
    //   ::C1 gone                 ->  unknown method "gone"
    let source = concat!(
        "oo::class create Counter {\n",
        "    self {\n",
        "        method gone {} { return 1 }\n",
        "        method kept {} { return 2 }\n",
        "        deletemethod gone\n",
        "    }\n",
        "}\n",
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        let symbols = document_symbols(
            source,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        let names: Vec<&str> = symbols[0]
            .children
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, ["kept"], "{dialect}: stale member in outline");
    }
}

#[test]
fn oo_self_block_non_destructive_reference_keeps_the_member_listed() {
    crate::install_surfaces();
    // TN for the same mechanism: `export` / `unexport` / `filter` name a
    // method without removing it, so the member stays in the outline.
    // Oracle: `self { method a {} {…} ; unexport a ; export a }` leaves
    // `info object methods ::A` -> a, and `::A a` -> 1.
    let source = concat!(
        "oo::class create Counter {\n",
        "    self {\n",
        "        method a {} { return 1 }\n",
        "        unexport a\n",
        "        export a\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    assert!(
        symbols[0].children.iter().any(|c| c.name == "a"),
        "export/unexport must not drop the outline entry",
    );
}

#[test]
fn oo_unwrapped_deleted_member_is_not_in_the_outline() {
    crate::install_surfaces();
    // TP, and the user-visible symptom: an *unwrapped*
    // `deletemethod` (no `self` / `private` wrapper) really removes the
    // method, so a retained outline entry navigates to a name the
    // interpreter does not have. Oracle (tclsh 9.0.4 / 8.6.14, identical):
    //   oo::class create ::I1 { method gone {} {…}; method kept {} {…}
    //                           deletemethod gone }
    //   info class methods ::I1  ->  kept
    //   oo::class create ::I4 { method gone {} {…}; method kept {} {…} }
    //   oo::define ::I4 { deletemethod gone }
    //   info class methods ::I4  ->  kept
    for source in [
        concat!(
            "oo::class create Counter {\n",
            "    method gone {} { return 1 }\n",
            "    method kept {} { return 2 }\n",
            "    deletemethod gone\n",
            "}\n",
        ),
        concat!(
            "oo::class create Counter {\n",
            "    method gone {} { return 1 }\n",
            "    method kept {} { return 2 }\n",
            "}\n",
            "oo::define Counter {\n",
            "    deletemethod gone\n",
            "}\n",
        ),
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            let symbols = document_symbols(
                source,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            let names: Vec<&str> = symbols[0]
                .children
                .iter()
                .map(|c| c.name.as_str())
                .collect();
            assert_eq!(names, ["kept"], "{dialect}: stale member in outline");
        }
    }
}

#[test]
fn oo_unwrapped_renamed_member_is_listed_under_its_new_name() {
    crate::install_surfaces();
    // `renamemethod old new`
    // is a move: `old` goes and `new` takes its place as a fully navigable
    // outline entry. Oracle, byte-identical on tclsh 9.0.4 and 8.6.14:
    //   oo::class create ::I3 { method old {} {return o}; renamemethod old new }
    //   info class methods ::I3        ->  new     ; ::I3 old -> unknown method
    //   info class definition ::I3 new ->  {} { return o }
    //   [::I3 new] new                 ->  o
    let source = concat!(
        "oo::class create Counter {\n",
        "    method old {} { return 1 }\n",
        "    method kept {} { return 2 }\n",
        "    renamemethod old new\n",
        "}\n",
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        let members = &document_symbols(
            source,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        )[0]
        .children;
        let mut names: Vec<&str> = members.iter().map(|c| c.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["kept", "new"], "{dialect}");
        // The entry's selection range is the `renamemethod` destination
        // word — the only place `new` is written — so clicking the outline
        // row lands on a real token rather than on the old declaration.
        let new_entry = members
            .iter()
            .find(|c| c.name == "new")
            .expect("`new` listed");
        let line = new_entry.selection_range.start_line as usize;
        assert!(
            source
                .lines()
                .nth(line)
                .is_some_and(|l| l.contains("renamemethod")),
            "{dialect}: selection range should sit on the renamemethod word, got line {line}",
        );
    }
}

#[test]
fn oo_unwrapped_deletemethod_leaves_the_class_side_member_listed() {
    crate::install_surfaces();
    // TN. The unwrapped word is instance-scoped, so a
    // class-object-side member of the same name keeps its outline entry.
    let source = concat!(
        "oo::class create Counter {\n",
        "    self {\n",
        "        method cm {} { return 1 }\n",
        "    }\n",
        "}\n",
        "oo::define Counter {\n",
        "    deletemethod cm\n",
        "}\n",
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert!(
            document_symbols(
                source,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile()
            )[0]
            .children
            .iter()
            .any(|c| c.name == "cm"),
            "{dialect}: an unwrapped delete must not reach the class side",
        );
    }
}

#[test]
fn oo_self_scoped_unexport_keeps_both_same_named_members_listed() {
    crate::install_surfaces();
    // TN at the outline level. Side-scoping the visibility
    // flip must not disturb which members are *listed*: the class-side and
    // instance-side `m` are separate members and both stay in the outline.
    let source = concat!(
        "oo::class create Counter {\n",
        "    method m {} { return 1 }\n",
        "    self {\n",
        "        method m {} { return 2 }\n",
        "        unexport m\n",
        "    }\n",
        "}\n",
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        let symbols = document_symbols(
            source,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        let details: Vec<Option<&str>> = symbols[0]
            .children
            .iter()
            .filter(|c| c.name == "m")
            .map(|c| c.detail.as_deref())
            .collect();
        assert_eq!(
            details.len(),
            2,
            "{dialect}: both sides' `m` must stay listed, got {details:?}",
        );
        assert!(details.contains(&Some("()")), "{dialect}: {details:?}");
        assert!(
            details.contains(&Some("classmethod ()")),
            "{dialect}: {details:?}",
        );
    }
}

#[test]
fn oo_private_block_form_emits_instance_method_symbols() {
    crate::install_surfaces();
    // The symmetric half: `private` is the other registry member
    // marked wrapper-with-block-body, so the same normalisation gives it
    // the outline node the prefix form gets.
    let source = concat!(
        "oo::class create Counter {\n",
        "    private {\n",
        "        method secret {k} { return $k }\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let secret = symbols[0]
        .children
        .iter()
        .find(|c| c.name == "secret")
        .expect("expected private method `secret` in the outline");
    assert_eq!(secret.kind, SymbolKind::Method);
    assert_eq!(secret.detail.as_deref(), Some("(k)"));
}

/// `namespace eval`'s `selectionRange` is its name word, not its whole
/// body — picking the namespace in the outline must select the name, not
/// the entire block.
#[test]
fn namespace_selection_range_is_the_name_word() {
    crate::install_surfaces();
    let source = concat!(
        "# lead-in\n",
        "namespace eval ::myns {\n",
        "    proc helper {} {\n",
        "        return 1\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let ns = find(&symbols, "::myns").expect("namespace symbol");
    assert_eq!(
        (
            ns.selection_range.start_line,
            ns.selection_range.start_character,
            ns.selection_range.end_line,
            ns.selection_range.end_character,
        ),
        (1, 15, 1, 21),
        "selectionRange must span exactly `::myns`, got {:?}",
        ns.selection_range,
    );
    assert_ne!(
        ns.selection_range, ns.range,
        "selectionRange must narrow to the name, not repeat the range",
    );
    assert!(
        range_contains(ns.range, ns.selection_range),
        "range {:?} must contain selection {:?}",
        ns.range,
        ns.selection_range,
    );
    // `range` covers the name *and* the body — it starts at the name word
    // (before the body's opening brace) and ends where the body does.
    assert_eq!(ns.range.start_line, 1);
    assert_eq!(ns.range.start_character, 15);
    assert_eq!(ns.range.end_line, 5);
}

/// The containment invariant must hold at every nesting depth, not just
/// for a top-level namespace.
#[test]
fn nested_namespace_selection_ranges_stay_inside_their_ranges() {
    fn check(symbols: &[DocumentSymbol]) {
        for sym in symbols {
            assert!(
                range_contains(sym.range, sym.selection_range),
                "{}: range {:?} must contain selection {:?}",
                sym.name,
                sym.range,
                sym.selection_range,
            );
            check(&sym.children);
        }
    }
    crate::install_surfaces();
    let source = concat!(
        "namespace eval outer {\n",
        "    namespace eval inner {\n",
        "        proc deep {} { return }\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    check(&symbols);
    let outer = find(&symbols, "outer").expect("outer namespace");
    assert_eq!(
        (
            outer.selection_range.start_line,
            outer.selection_range.start_character,
            outer.selection_range.end_character,
        ),
        (0, 15, 20),
        "{:?}",
        outer.selection_range,
    );
    let inner = find(&symbols, "inner").expect("inner namespace");
    assert_eq!(
        (
            inner.selection_range.start_line,
            inner.selection_range.start_character,
            inner.selection_range.end_character,
        ),
        (1, 19, 24),
        "{:?}",
        inner.selection_range,
    );
}

#[test]
fn foreach_rename_reinstall_idiom_outline_has_no_garbled_dollar_symbol() {
    crate::install_surfaces();
    // TP — `tk/library/accessibility.tcl`'s rename-and-reinstall idiom
    // must not show a `Function ${wtype}(args)` outline entry — the raw,
    // unresolved dynamic-name text — instead of the real per-element
    // wrapper names. Every symbol name in the outline must be real
    // Tcl identifier text; none may contain the literal `$` of an
    // unresolved substitution.
    let src = "proc button {args} {return orig_button}\n\
                   proc entry {args} {return orig_entry}\n\
                   namespace eval ::tk::accessible {\n    \
                   foreach wtype {button entry} {\n        \
                   rename ::$wtype ::tk::accessible::orig_$wtype\n        \
                   proc ::$wtype {args} {return wrapped}\n    \
                   }\n\
                   }\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let all = flat(&symbols);
    assert!(
        !all.iter().any(|(name, _)| name.contains('$')),
        "garbled dynamic-name symbol leaked into the outline: {all:?}"
    );
    assert!(find(&symbols, "button").is_some(), "{all:?}");
    assert!(find(&symbols, "entry").is_some(), "{all:?}");
}

#[test]
fn opt_proc_outline_shows_the_real_args_only_signature() {
    crate::install_surfaces();
    // TP — without the analyser hook the stub's `{}`-arity `ProcDef`
    // stays in place and the outline shows an empty (or missing)
    // signature instead of the real `(args)` one.
    let src = "::tcl::OptProc greet {child -use -display} { return $child }\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let greet = find(&symbols, "greet").expect("greet symbol");
    assert_eq!(greet.detail.as_deref(), Some("(args)"), "{greet:?}");
}

#[test]
fn oo_define_self_script_emits_class_side_method_symbol_2597() {
    crate::install_surfaces();
    let source =
        "oo::class create C {}\noo::define C self {\n    method make {} { return 1 }\n}\nC make\n";
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let class = find(&symbols, "C").expect("class C");
    let make = class
        .children
        .iter()
        .find(|child| child.name == "make")
        .expect("make under C");
    assert_eq!(make.kind, SymbolKind::Method);
    assert_eq!(make.detail.as_deref(), Some("classmethod ()"));
}
