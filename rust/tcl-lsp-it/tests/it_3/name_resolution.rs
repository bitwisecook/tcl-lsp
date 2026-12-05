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

//! TP/FP/TN/FN matrix for name resolution in the Rust LSP, unit level.
//!
//! Each dispatch shape is exercised across the confusion matrix:
//!   * **TP** — the feature fires where it should (the call *is* a reference,
//!     the token *is* a parameter, the read *is* suppressed).
//!   * **FP guard** — a look-alike that must *not* fire (a different class /
//!     method / function, a non-`pkgIndex` file, a `$lambda` variable).
//!   * **TN** — nothing relevant present, nothing emitted.
//!   * **FN** — the shape most easily missed, which must still resolve.
//!
//! References come from `tcl-ide-nav`, semantic tokens from `tcl-ide-tokens`,
//! and W210 diagnostics from the `tcl-compiler` analyser.

#![allow(clippy::cast_possible_truncation)]

use crate::token_host::full;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_diagnostics::compiler_checks::DiagCode;
use tcl_ide_model::positions::LspRange;
use tcl_ide_nav::references::references;
use tcl_ide_tokens::legend_token_types;
use tcl_registry::model::ingress::static_context_for;

fn analyse(source: &str) -> AnalysisResult {
    tcl_irules::analyser().analyse(source, "tcl8.6").clone()
}

/// Sorted, de-duplicated 0-based line numbers of a reference result.
fn ref_lines(ranges: &[LspRange]) -> Vec<u32> {
    let mut v: Vec<u32> = ranges.iter().map(|r| r.start_line).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Reference lines for the cursor at (`line`, `col`), declaration included.
fn refs_at(src: &str, line: u32, col: u32) -> Vec<u32> {
    let analysis = analyse(src);
    ref_lines(&references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        line,
        col,
        &analysis,
        true,
    ))
}

fn refs_at_dialect(src: &str, dialect: &str, line: u32, col: u32) -> Vec<u32> {
    let analysis = tcl_irules::analyser().analyse(src, dialect).clone();
    ref_lines(&references(
        src,
        tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        line,
        col,
        &analysis,
        true,
    ))
}

/// Reference lines for a fixture that declares a `TclOO` `classmethod`.
///
/// Test-input correction (user decision 2026-10-17T20:30Z, `non_tcl_tests`:
/// classmethod under tcl8.6 follows tclsh). `classmethod` is a Tcl 9.0
/// definition command: tclsh 8.6.18 rejects the class body with
/// `invalid command name "classmethod"`, while tclsh 9.0.4 and 9.1.0 install
/// the class-object method (`Factory make` returns a new object). These
/// fixtures therefore run under tcl9.0; the assertions are unchanged, and
/// `classmethod_dispatch::tcl86_rejects_classmethod_so_nothing_resolves`
/// keeps the tclsh 8.6 result.
fn classmethod_refs_at(src: &str, line: u32, col: u32) -> Vec<u32> {
    refs_at_dialect(src, "tcl9.0", line, col)
}

/// W210 (read-before-set) diagnostic codes for `src` analysed as `path`.
fn has_w210(src: &str, path: Option<&str>) -> bool {
    let mut a = tcl_irules::analyser().with_file_path(path.map(str::to_string));
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .any(|d| d.code == DiagCode::W210)
}

/// The semantic-token *type name* covering the first byte of the first
/// **whole-word** occurrence of `needle` in `src` (via the public legend),
/// or `None`.  Word-bounded so a needle like `a` matches the standalone
/// parameter, not the `a` inside `apply`.
fn kind_of(src: &str, dialect: &str, needle: &str) -> Option<String> {
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b':';
    let bytes = src.as_bytes();
    let byte = (0..=src.len().saturating_sub(needle.len())).find(|&p| {
        src[p..].starts_with(needle)
            && (p == 0 || !is_word(bytes[p - 1]))
            && (p + needle.len() == src.len() || !is_word(bytes[p + needle.len()]))
    })?;
    let before = &src[..byte];
    let line = before.matches('\n').count() as u32;
    let col = (byte - before.rfind('\n').map_or(0, |n| n + 1)) as u32;
    let registry = static_context_for(dialect).commands();
    let st = full(
        src,
        tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        registry.facts(),
    );
    let legend = legend_token_types();
    let (mut l, mut c) = (0u32, 0u32);
    for chunk in st.data.chunks(5) {
        let (dl, dc, len, ty) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        if dl > 0 {
            l += dl;
            c = dc;
        } else {
            c += dc;
        }
        if l == line && c <= col && col < c + len {
            return Some(legend[ty as usize].to_string());
        }
    }
    None
}

// `$obj method` references.

mod obj_method_dispatch {
    use super::*;

    /// FN→TP: the reported shape — `$b get` dispatches to `Bar956::get`, so the
    /// call site is a reference to the method declaration.
    #[test]
    fn tp_obj_dispatch_is_a_reference() {
        crate::common::install_surfaces();
        let src = "oo::class create Bar956 {\n    method get {key} { return $key }\n}\nset b [Bar956 new]\nputs [$b get foo]\n";
        // cursor on the `get` declaration name (line 1, col 11).
        assert_eq!(refs_at(src, 1, 11), vec![1, 4], "decl + $b dispatch");
    }

    /// TP: `CLASS create NAME` binds an object *command*; the bare `NAME method`
    /// dispatch is a reference too.
    #[test]
    fn tp_object_command_dispatch_is_a_reference() {
        crate::common::install_surfaces();
        let src = "oo::class create Dog {\n    method bark {} { return woof }\n}\nDog create rex\nrex bark\n";
        assert_eq!(refs_at(src, 1, 11), vec![1, 4], "decl + `rex bark`");
    }

    /// TP: `$b get` embedded in a quoted / compound word
    /// (`"result: [$b get foo]"`) is still a reference — the merged word's
    /// substitution is recovered by re-lexing its slice.
    #[test]
    fn tp_obj_dispatch_in_quoted_word() {
        crate::common::install_surfaces();
        let src = "oo::class create Bar {\n    method get {key} { return $key }\n}\nset b [Bar new]\nputs \"result: [$b get foo]\"\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 4],
            "decl + `$b` dispatch in a quote"
        );
    }

    /// FP guard: a same-named method on an *unrelated* class must not be pulled
    /// into `Bar`'s reference set — `$b get` resolves to `Bar`, never `Foo`.
    #[test]
    fn fp_unrelated_class_same_method_excluded() {
        crate::common::install_surfaces();
        let src = "oo::class create Bar {\n    method get {} { return 1 }\n}\noo::class create Foo {\n    method get {} { return 2 }\n}\nset b [Bar new]\nputs [$b get]\n";
        // cursor on Bar::get (line 1). References must be Bar's decl + the `$b
        // get` site (line 7), never Foo's decl (line 4).
        let got = refs_at(src, 1, 11);
        assert!(
            got.contains(&1) && got.contains(&7),
            "Bar decl + dispatch: {got:?}"
        );
        assert!(!got.contains(&4), "Foo::get must be excluded: {got:?}");
    }

    /// TN: a declared-but-never-dispatched method has only its declaration.
    #[test]
    fn tn_no_dispatch_only_declaration() {
        crate::common::install_surfaces();
        let src = "oo::class create Solo {\n    method ping {} { return pong }\n}\n";
        assert_eq!(refs_at(src, 1, 11), vec![1], "declaration only");
    }

    /// FN→TP: an external `$obj method` /
    /// `NAME method` dispatch nested inside `if` / `foreach` at the
    /// top level (not inside any proc/method) is a reference too — the
    /// top-level scan region gets the same `Plain`-`BodyKind` recursion
    /// as every proc / method body scan.
    #[test]
    fn tp_obj_dispatch_nested_in_top_level_control_flow() {
        crate::common::install_surfaces();
        let src = "oo::class create Bar {\n    method get {key} { return $key }\n}\nset b [Bar new]\nif {1} {\n    $b get foo\n}\nforeach x {1 2} {\n    $b get foo\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 5, 8],
            "decl + if-nested + foreach-nested dispatch"
        );
    }

    /// FP guard: a control-flow-nested dispatch of a *different* method on
    /// the same class must not count toward `get`.
    #[test]
    fn fp_obj_dispatch_other_method_excluded_when_control_flow_nested() {
        crate::common::install_surfaces();
        let src = "oo::class create Bar {\n    method get {key} { return $key }\n    method other {key} { return $key }\n}\nset b [Bar new]\nif {1} {\n    $b other foo\n}\n";
        assert_eq!(refs_at(src, 1, 11), vec![1], "no `other` leakage");
    }

    /// FN→TP: a `variable` and `constructor` declared before the `method`,
    /// with the method body reading the instance variable.  A fixture without
    /// those members gets the reference count right while leaving the
    /// codeLens *command* empty, which is decided in
    /// `tcl_ide_nav::code_lens` / `tcl-lsp-server`; this locks in that
    /// find-references itself was never affected by the extra members.
    #[test]
    fn fn_to_tp_exact_issue_956_repro_with_constructor_and_variable() {
        crate::common::install_surfaces();
        let src = "oo::class create Bar {\n   variable _options\n    constructor {args} {\n         set _options $args\n    }\n\n    method get {key} {\n        return [dict get $_options $key]\n    }\n\n}\nset b [Bar new]\nputs [$b get foo]\n";
        // cursor on the `get` declaration name (line 6, col 11).
        assert_eq!(
            refs_at(src, 6, 11),
            vec![6, 12],
            "decl + `puts [$b get foo]`"
        );
    }
}

// Classmethod dispatch on the class's own command.

mod classmethod_dispatch {
    use super::*;

    /// FN→TP: a `classmethod` dispatches on the *class's own* command
    /// (`Factory make`) — never on an instance.  Tracking instance handles
    /// alone leaves `find_obj_method_call_sites` reporting "0 references" for
    /// a classmethod however often it is called, since that is its only
    /// dispatch shape.
    #[test]
    fn tp_bare_class_command_dispatch_is_a_reference() {
        crate::common::install_surfaces();
        let src = "oo::class create Factory {\n    classmethod make {} {\n        return [Factory new]\n    }\n}\nFactory make\n";
        // cursor on the `make` declaration name (line 1, col 16); the bare
        // `Factory make` dispatch is on line 5.
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(
            classmethod_refs_at(src, 1, 16),
            vec![1, 5],
            "decl + `Factory make`"
        );
    }

    /// FN→TP: the reverse direction of the previous test — cursor on the
    /// *call site* itself (`Factory make`, line 5), not the declaration.
    /// `$obj`/`my` resolution doesn't match a bare two-word receiver, and
    /// the declaration-side resolver requires the cursor inside the class
    /// body, so Find References / Rename triggered from the actual dispatch
    /// site silently did nothing.
    #[test]
    fn tp_bare_class_command_dispatch_resolves_from_the_call_site_itself() {
        crate::common::install_surfaces();
        let src = "oo::class create Factory {\n    classmethod make {} {\n        return [Factory new]\n    }\n}\nFactory make\n";
        // cursor on `make` in `Factory make` (line 5, col 8).
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(
            classmethod_refs_at(src, 5, 8),
            vec![1, 5],
            "decl + `Factory make`"
        );
    }

    /// TP: a subclass that inherits (does not override) the classmethod
    /// dispatches on its *own* command and still counts as a reference to
    /// the ancestor's declaration — mirrors the existing instance-method
    /// inheritance handling.
    #[test]
    fn tp_inheriting_subclass_own_command_dispatch_is_a_reference() {
        crate::common::install_surfaces();
        let src = "oo::class create Factory {\n    classmethod make {} { return [Factory new] }\n}\noo::class create SubFactory {\n    superclass Factory\n}\nSubFactory make\n";
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(
            classmethod_refs_at(src, 1, 16),
            vec![1, 6],
            "decl + inheriting subclass's own-command dispatch"
        );
    }

    /// FP guard: an *overriding* subclass's own dispatch must attribute to
    /// its own declaration, not the ancestor's — the ancestor's reference
    /// set must not include it.
    #[test]
    fn fp_overriding_subclass_dispatch_excluded_from_ancestor() {
        crate::common::install_surfaces();
        let src = "oo::class create Factory {\n    classmethod make {} { return 1 }\n}\noo::class create SubFactory {\n    superclass Factory\n    classmethod make {} { return 2 }\n}\nSubFactory make\n";
        // cursor on Factory::make (line 1). References must be its
        // declaration only — `SubFactory make` resolves to SubFactory's own
        // override, never Factory's.
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(
            classmethod_refs_at(src, 1, 16),
            vec![1],
            "override excluded"
        );
    }

    /// FP guard: a regular *instance* method must never gain bare
    /// class-command dispatch — `Factory get` (no `$obj`/instance) is not a
    /// valid `TclOO` call for an instance method, so it must not be
    /// synthesised as a reference just because the class's own command
    /// shares a name-set entry point with classmethod dispatch.
    #[test]
    fn fp_instance_method_gets_no_bare_class_command_dispatch() {
        crate::common::install_surfaces();
        let src = "oo::class create Factory {\n    method get {} { return 1 }\n}\nFactory get\n";
        // `Factory get` is not a `$obj`/instance dispatch, so it must not be
        // pulled in — declaration only.
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1],
            "no phantom class-command dispatch"
        );
    }

    /// TN: a declared-but-never-dispatched classmethod has only its
    /// declaration.
    #[test]
    fn tn_uncalled_classmethod_only_declaration() {
        crate::common::install_surfaces();
        let src = "oo::class create Factory {\n    classmethod make {} { return 1 }\n}\n";
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(classmethod_refs_at(src, 1, 16), vec![1], "declaration only");
    }

    /// tclsh 8.6 control for the classmethod fixtures above (user decision
    /// 2026-10-17T20:30Z): tclsh 8.6.18 raises `invalid command name
    /// "classmethod"` while creating `Factory`, so the class body installs no
    /// class-object method and `Factory make` reaches nothing. Under tcl8.6
    /// the declaration is not a method, and find-references stays empty.
    /// Control for the Tcl 9.0+ class-delegate chain: only a `classmethod`
    /// (a delegate member) is inherited by a subclass's class object; a
    /// `self method` is the class object's own and is not. tclsh 8.6.18,
    /// 9.0.4 and 9.1.0 all answer `SubFactory make` with
    /// `unknown method "make"` and `Factory make` with a new object, so the
    /// declaration keeps only its own `Factory make` dispatch on every
    /// profile, and tcl8.6 (no delegates at all) uses no chain.
    #[test]
    fn a_superclass_self_method_is_not_inherited_by_the_subclass_object() {
        crate::common::install_surfaces();
        let src = "oo::class create Factory {\n    self method make {} { return [Factory new] }\n}\noo::class create SubFactory {\n    superclass Factory\n}\nSubFactory make\nFactory make\n";
        for dialect in ["tcl8.6", "tcl9.0"] {
            assert_eq!(
                refs_at_dialect(src, dialect, 1, 17),
                vec![1, 7],
                "{dialect}: decl + `Factory make`, never `SubFactory make`"
            );
        }
    }

    #[test]
    fn tcl86_rejects_classmethod_so_nothing_resolves() {
        crate::common::install_surfaces();
        let src = "oo::class create Factory {\n    classmethod make {} {\n        return [Factory new]\n    }\n}\nFactory make\n";
        assert_eq!(refs_at(src, 1, 16), Vec::<u32>::new(), "declaration site");
        assert_eq!(refs_at(src, 5, 8), Vec::<u32>::new(), "call site");
    }

    /// FN→TP: snit's `typemethod` is snit's equivalent of `TclOO`'s
    /// `classmethod` — dispatched the same way, on the type's own command
    /// (`Factory make`), never an instance. The definition-body grammar maps
    /// both to the same `class_methods` map (a registry-driven fact, not a
    /// TclOO-specific hardcoded check), so this generalises for free with no
    /// snit-specific code in `find_obj_method_call_sites`.
    #[test]
    fn tp_snit_typemethod_bare_dispatch_is_a_reference() {
        crate::common::install_surfaces();
        let src = "snit::type Factory {\n    typemethod make {} {\n        return [Factory create x]\n    }\n}\nFactory make\n";
        assert_eq!(
            refs_at(src, 1, 15),
            vec![1, 5],
            "decl + `Factory make` (snit typemethod)"
        );
    }

    /// FN→TP: [incr Tcl]'s class-scoped `proc` maps to the same
    /// `class_methods` bucket as `classmethod`/`typemethod`, but itcl
    /// dispatches it as a single `::`-qualified identifier
    /// (`Factory::make`), never the two-word `Factory make` form the
    /// `cmd_set` scan matches.  It resolves through the qualified-name path
    /// instead, keyed on the definer family; the two-word scan never matches
    /// it.
    #[test]
    fn fn_to_tp_itcl_class_proc_colon_dispatch_is_a_reference() {
        crate::common::install_surfaces();
        let src = "itcl::class Factory {\n    proc make {} {\n        return 1\n    }\n}\nFactory::make\n";
        assert_eq!(
            refs_at(src, 1, 9),
            vec![1, 5],
            "decl + the `Factory::make` class-proc dispatch"
        );
    }

    /// FP guard: a bare two-word `Factory make` must not be treated as a
    /// class-proc dispatch either — itcl's real syntax for creating (and
    /// naming) a new instance is `ClassName instanceName`, so `Factory make`
    /// in real itcl code names a *new object* called `make`, never a call to
    /// the class-scoped `proc make`.  Folding every `class_methods` entry
    /// into the bare two-word `cmd_set` regardless of definer family would
    /// wrongly count (and rewrite, under rename) this unrelated construct.
    #[test]
    fn fp_itcl_bare_two_word_text_is_not_confused_with_class_proc_dispatch() {
        crate::common::install_surfaces();
        let src =
            "itcl::class Factory {\n    proc make {} {\n        return 1\n    }\n}\nFactory make\n";
        assert_eq!(
            refs_at(src, 1, 9),
            vec![1],
            "declaration only — `Factory make` is itcl instance creation, not a class-proc dispatch"
        );
    }
}

// [incr Tcl] `Factory::make` class-proc dispatch.

/// itcl gives every class a real namespace of the same name and installs its
/// class-scoped `proc`s as ordinary commands inside it, so `Factory`'s `proc
/// make` is genuinely the command `::app::Factory::make`.
///
/// Oracle (tclsh 8.6.14 + Itcl 3.4), for a class declared in `::app`:
///
/// | spelling | from | result |
/// |---|---|---|
/// | `::app::Factory::make` | anywhere | dispatches |
/// | `app::Factory::make` | global / any namespace | dispatches |
/// | `Factory::make` | inside `namespace eval ::app` | dispatches |
/// | `Factory::make` | global or `::other` | `invalid command name` |
/// | `Factory::make` | inside the class's own body | dispatches (itcl's own class-namespace resolver) |
/// | `Other::omake` | inside `Factory`'s body | `invalid command name` |
/// | bare `make` | inside any of the class's bodies | dispatches |
/// | `::Factory::inst` (an *instance* method) | anywhere | `namespace "::" is not a class namespace` |
mod itcl_class_proc_dispatch {
    use super::*;

    fn itcl_src() -> String {
        concat!(
            "namespace eval ::app {\n",
            "    itcl::class Factory {\n",
            "        proc make {} { return 1 }\n",
            "        proc other {} { return [make] }\n",
            "        method inst {} { return [Factory::make] }\n",
            "    }\n",
            "    proc caller {} { return [Factory::make] }\n",
            "}\n",
            "::app::Factory::make\n",
            "app::Factory::make\n",
        )
        .to_owned()
    }

    /// FN→TP: every real dispatch spelling is a reference to the declaration.
    #[test]
    fn tp_every_dispatch_spelling_is_a_reference() {
        crate::common::install_surfaces();
        assert_eq!(
            refs_at(&itcl_src(), 2, 14),
            vec![2, 3, 4, 6, 8, 9],
            "decl + bare sibling + self-qualified + namespace-relative + absolute + global-relative"
        );
    }

    /// FN→TP: the reverse direction — the cursor on a call site finds the
    /// same set.
    #[test]
    fn tp_references_from_the_call_site_match_the_declaration() {
        crate::common::install_surfaces();
        let src = itcl_src();
        assert_eq!(refs_at(&src, 8, 18), refs_at(&src, 2, 14));
    }

    /// TN: the same text written where the class is *not* reachable resolves
    /// to nothing — real Tcl answers `invalid command name` there.
    #[test]
    fn tn_unreachable_spelling_is_not_a_reference() {
        crate::common::install_surfaces();
        let src = concat!(
            "namespace eval ::app {\n",
            "    itcl::class Factory {\n",
            "        proc make {} { return 1 }\n",
            "    }\n",
            "}\n",
            "Factory::make\n",
        );
        assert_eq!(refs_at(src, 2, 14), vec![2], "declaration only");
    }

    /// TN: an ordinary `::`-qualified proc call is untouched — `Factory` here
    /// is a plain namespace, not a class, so this stays a proc reference and
    /// never routes through the class-proc resolver.
    #[test]
    fn tn_plain_namespace_qualified_proc_call_is_still_a_proc_reference() {
        crate::common::install_surfaces();
        let src = "namespace eval ::Factory {\n    proc make {} { return 1 }\n}\nFactory::make\n";
        assert_eq!(refs_at(src, 1, 9), vec![1, 3], "decl + the proc call site");
    }

    /// FP guard: a *sibling* itcl class's simple name does not resolve from
    /// inside another class's body — itcl's class-namespace resolver covers
    /// the enclosing class only (`Other::omake` errors there).
    #[test]
    fn fp_sibling_class_simple_name_does_not_resolve_from_another_class_body() {
        crate::common::install_surfaces();
        let src = concat!(
            "namespace eval ::app {\n",
            "    itcl::class Other {\n",
            "        proc omake {} { return 1 }\n",
            "    }\n",
            "    itcl::class Factory {\n",
            "        proc probe {} { return [Other::omake] }\n",
            "    }\n",
            "}\n",
        );
        assert_eq!(refs_at(src, 2, 14), vec![2], "declaration only");
    }

    /// FP guard: an itcl *instance* method is not addressable as
    /// `Class::method` — only class-scoped `proc`s are — so that spelling
    /// resolves to nothing.
    #[test]
    fn fp_instance_method_is_not_addressable_as_a_qualified_name() {
        crate::common::install_surfaces();
        let src = concat!(
            "itcl::class Factory {\n",
            "    method inst {} { return 1 }\n",
            "}\n",
            "Factory::inst\n",
        );
        assert_eq!(refs_at(src, 1, 12), vec![1], "declaration only");
    }

    /// FN→TP: itcl's class-namespace resolver **pre-empts** the stock global
    /// fallback.  A global `::Factory::make` proc exists here, which stock
    /// resolution reaches from inside the class's own namespace — but itcl
    /// installs a custom command resolver on every class namespace and Tcl
    /// consults it first, so the class's own bodies still dispatch the class
    /// proc.
    ///
    /// Oracle (tclsh 8.6 + Itcl 3.4, probe `itcl2.tcl` — this script's exact
    /// shape):
    ///
    /// ```text
    /// A) from inside class proc  : ITCL-CLASSPROC
    /// B) from inside method      : ITCL-CLASSPROC
    /// C) from ::app              : ITCL-CLASSPROC
    /// D) from global             : GLOBAL-NS-PROC
    /// E) from ::other            : GLOBAL-NS-PROC
    /// ```
    #[test]
    fn fn_to_tp_the_class_resolver_pre_empts_a_global_namespace_proc() {
        crate::common::install_surfaces();
        let src = concat!(
            "namespace eval ::Factory { proc make {} { return \"GLOBAL-NS-PROC\" } }\n",
            "namespace eval ::app {\n",
            "    itcl::class Factory {\n",
            "        proc make {} { return \"ITCL-CLASSPROC\" }\n",
            "        proc probeSelf {} { return [Factory::make] }\n",
            "        method viaSelf {} { return [Factory::make] }\n",
            "    }\n",
            "}\n",
            "Factory::make\n",
        );
        let analysis = analyse(src);
        // Inside the class's own bodies (a class `proc` body and a `method`
        // body) the class proc wins, even though `::Factory::make` exists.
        for (line, character) in [(4, 37), (5, 39)] {
            assert_eq!(
                tcl_ide_names::itcl_class_procs::itcl_class_proc_target_at(
                    src,
                    tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                    line,
                    character,
                    &analysis
                ),
                Some(("::app::Factory".to_owned(), "make".to_owned())),
                "line {line}: itcl's class resolver must pre-empt the global proc",
            );
            // Go-to-definition lands on the class proc's declaration (line 3),
            // not the global proc's (line 0).
            assert_eq!(
                ref_lines(&tcl_ide_nav::definition::definition(
                    src, line, character, &analysis
                )),
                vec![3],
                "line {line}: go-to-definition must reach the class proc",
            );
        }
        // From the global namespace the ordinary proc wins (oracle rows D/E).
        assert_eq!(
            tcl_ide_names::itcl_class_procs::itcl_class_proc_target_at(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                8,
                2,
                &analysis
            ),
            None,
            "from global, `Factory::make` is the plain ::Factory::make proc",
        );
        assert_eq!(
            ref_lines(&tcl_ide_nav::definition::definition(src, 8, 2, &analysis)),
            vec![0],
            "go-to-definition from global reaches the plain proc",
        );
    }

    /// FP guard: a real proc at a higher-priority resolution candidate
    /// shadows the class proc, exactly as it would at runtime — oracle
    /// (tclsh 8.6.14 + Itcl 3.4): this exact script prints
    /// `from ::app -> shadowing-proc` and `from global -> class-proc`.
    #[test]
    fn fp_a_shadowing_proc_wins_over_the_class_proc() {
        crate::common::install_surfaces();
        let src = concat!(
            "itcl::class Factory {\n",
            "    proc make {} { return \"class-proc\" }\n",
            "}\n",
            "namespace eval ::app {\n",
            "    namespace eval Factory {}\n",
            "    proc Factory::make {} { return \"shadowing-proc\" }\n",
            "    Factory::make\n",
            "}\n",
            "Factory::make\n",
        );
        assert_eq!(
            refs_at(src, 6, 14),
            vec![5, 6],
            "the shadowing proc's declaration + the `::app` call — not the class proc, \
             and not the global call that still reaches the class proc"
        );
    }
}

// `my method` references.

mod my_method_dispatch {
    use super::*;

    /// FN→TP: the reported shape — `my getOptions` nested in `return [ … ]`.
    #[test]
    fn tp_my_dispatch_in_command_substitution() {
        crate::common::install_surfaces();
        let src = "oo::class create Bar957 {\n    method getOptions {key} { return $key }\n    method get {key} { return [my getOptions $key] }\n}\n";
        // cursor on `getOptions` declaration (line 1, col 11).
        assert_eq!(refs_at(src, 1, 11), vec![1, 2], "decl + `my` in [ … ]");
    }

    /// TP: a bare top-level `my getOptions` (not inside `[ … ]`) is also a ref.
    #[test]
    fn tp_my_dispatch_top_level() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method run {} { my getOptions x }\n}\n";
        assert_eq!(refs_at(src, 1, 11), vec![1, 2], "decl + bare `my`");
    }

    /// TP: `my getOptions` embedded in a quoted / compound word
    /// (`"opts: [my getOptions $k]"`) is still a reference — the segmenter
    /// merges the whole word into one token, so the substitution is recovered
    /// by re-lexing the word slice.
    #[test]
    fn tp_my_dispatch_in_quoted_word() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} { return \"opts: [my getOptions $k]\" }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 2],
            "decl + `my` inside a quote"
        );
    }

    /// TP: `my getOptions` in a bareword concatenation (`[my getOptions]x`).
    #[test]
    fn tp_my_dispatch_in_compound_word() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} { return [my getOptions $k]-tail }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 2],
            "decl + `my` in a compound word"
        );
    }

    /// FP guard: `my other` must not count as a reference to `getOptions`.
    #[test]
    fn fp_my_other_method_excluded() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method other {k} { return $k }\n    method run {} { my other 1 }\n}\n";
        // references to `getOptions` (line 1) must be its declaration only.
        assert_eq!(refs_at(src, 1, 11), vec![1], "no `my other` leakage");
    }

    /// FP guard: a bare `getOptions` head (no `my`, no object) is *not* a call —
    /// a `TclOO` method is not a command in the body namespace.
    #[test]
    fn fp_bare_head_is_not_a_call() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method run {} { getOptions 1 }\n}\n";
        assert_eq!(refs_at(src, 1, 11), vec![1], "bare head is not a dispatch");
    }

    /// FN→TP: a `my method` dispatch nested inside `if` / `while` /
    /// `foreach` / `try` / `catch` / `eval` bodies is a reference.  The
    /// registry-driven `Plain`-`BodyKind` recursion (`plain_body_arg_indices`)
    /// covers every same-frame body generically — no per-command-name
    /// branch is needed for any of these.
    #[test]
    fn tp_my_dispatch_nested_in_if() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        if {1} {\n            my getOptions $k\n        }\n    }\n}\n";
        assert_eq!(refs_at(src, 1, 11), vec![1, 4], "decl + `my` inside `if`");
    }

    #[test]
    fn tp_my_dispatch_nested_in_while() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        while {1} {\n            my getOptions $k\n            break\n        }\n    }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 4],
            "decl + `my` inside `while`"
        );
    }

    #[test]
    fn tp_my_dispatch_nested_in_foreach() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        foreach x $k {\n            my getOptions $x\n        }\n    }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 4],
            "decl + `my` inside `foreach`"
        );
    }

    #[test]
    fn tp_my_dispatch_nested_in_try_and_catch() {
        crate::common::install_surfaces();
        let try_src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        try {\n            my getOptions $k\n        } on error e {\n            puts $e\n        }\n    }\n}\n";
        assert_eq!(
            refs_at(try_src, 1, 11),
            vec![1, 4],
            "decl + `my` inside `try`"
        );
        let catch_src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        catch {\n            my getOptions $k\n        }\n    }\n}\n";
        assert_eq!(
            refs_at(catch_src, 1, 11),
            vec![1, 4],
            "decl + `my` inside `catch`"
        );
    }

    #[test]
    fn tp_my_dispatch_nested_in_eval() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        eval {my getOptions $k}\n    }\n}\n";
        assert_eq!(refs_at(src, 1, 11), vec![1, 3], "decl + `my` inside `eval`");
    }

    /// TP: `switch`'s inline pattern/body-pairs form (form 1) — already
    /// standalone-body-per-pair, so this worked before the fix too, but is
    /// pinned here alongside form 2 for the full switch matrix.
    #[test]
    fn tp_my_dispatch_in_switch_inline_form() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        switch -- $k a {\n            my getOptions $k\n        }\n    }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 4],
            "decl + `my` inside inline switch arm"
        );
    }

    /// FN→TP: `switch`'s single-braced clause-list form (form 2) — the
    /// registry's `switch_arg_roles` marks the *whole* clause list
    /// `ArgRole::Body`, so naively re-segmenting it as one script misreads
    /// `pattern { body }` as one bogus command and never reaches the arm
    /// body.  Splitting it via the registry's `case_list` vocabulary
    /// (never a hardcoded "switch" check) recovers each arm's own body.
    #[test]
    fn tp_my_dispatch_in_switch_braced_form() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        switch -- $k {\n            default {\n                my getOptions $k\n            }\n        }\n    }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 5],
            "decl + `my` inside braced switch arm"
        );
    }

    /// Tcl 8.4 scans the first word of this two-argument call as an option,
    /// so the call has no valid subject and its clause-list word is not a
    /// body. Tcl 8.5+ stops option scanning at the reserved trailing words;
    /// the same source then reaches the nested procedure call. The release
    /// distinction comes from the registry's CaseListSpec/profile pair, not
    /// from this LSP consumer.
    #[test]
    fn two_argument_switch_body_follows_tcl_release() {
        crate::common::install_surfaces();
        for subject in ["-regexp", "--"] {
            let src = format!(
                "proc hit {{}} {{ return hit }}\nswitch {subject} {{\n    default {{\n        hit\n    }}\n}}\n"
            );
            assert_eq!(
                refs_at_dialect(&src, "tcl8.4", 0, 5),
                vec![0],
                "Tcl 8.4 must not descend the invalid two-argument switch word {subject:?}"
            );
            for dialect in ["tcl8.5", "tcl8.6", "tcl9.0"] {
                assert_eq!(
                    refs_at_dialect(&src, dialect, 0, 5),
                    vec![0, 3],
                    "{dialect} must descend the valid two-argument switch body with subject {subject:?}"
                );
            }
        }
    }

    #[test]
    fn irules_switch_glob_body_is_followed() {
        crate::common::install_surfaces();
        let src = "proc hit {} { return hit }\nswitch -glob $value {\n    default {\n        hit\n    }\n}\n";
        // Narrow test correction (BIG-IP evidence): the rule loader rejects a
        // direct call to a rule-local proc written outside `call` —
        // scripts/dev/bigip-probes/resolution-2286 case `ordinary_literal`
        // (BIGIP_RESULTS.md: REJECT, `undefined procedure: same`). So the bare
        // `hit` in the switch arm is not a reference to the rule's `proc hit`;
        // only its declaration remains.
        assert_eq!(
            refs_at_dialect(src, "f5-irules", 0, 5),
            vec![0],
            "a bare call to a rule proc is not an iRules reference"
        );
    }

    /// TP: arbitrarily-deep combinations of control flow, `[...]`
    /// substitution, and `eval` all compose — the recursion is generic,
    /// not a fixed nesting-depth allowance.
    #[test]
    fn tp_my_dispatch_deeply_nested_combination() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        foreach x $k {\n            if {$x} {\n                switch -- $x {\n                    default {\n                        return [my getOptions $x]\n                    }\n                }\n            }\n        }\n    }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 7],
            "decl + `my` nested 4 levels deep"
        );
    }

    /// TP: the generic `Plain`-`BodyKind` mechanism covers *any* command
    /// whose registry spec declares a same-frame body — `dict for` here,
    /// not just the hand-enumerable control-flow keywords — proving the
    /// fix is registry-driven rather than a hardcoded command list.
    #[test]
    fn tp_my_dispatch_nested_in_dict_for() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {opts} {\n        dict for {k v} $opts {\n            my getOptions $k\n        }\n    }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1, 4],
            "decl + `my` inside `dict for`"
        );
    }

    /// FP guard: `my other` nested arbitrarily deep in control flow must
    /// still not count as a reference to `getOptions` — the recursion must
    /// not blur distinct method names together just because it now looks
    /// inside more constructs.
    #[test]
    fn fp_my_other_method_excluded_when_control_flow_nested() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method other {k} { return $k }\n    method run {k} {\n        if {1} {\n            switch -- $k {\n                default {\n                    my other $k\n                }\n            }\n        }\n    }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1],
            "no `my other` leakage through nested control flow"
        );
    }

    /// TN / documented limitation: `uplevel 1 { my getOptions }` runs in a
    /// *different* call frame (the registry marks `uplevel`'s body
    /// `BodyKind::Structural` for exactly this reason — level `0` and
    /// level `1`+ can't be told apart from the static spec alone), and a
    /// bare `apply {{} { my getOptions }}` lambda likewise gets its own
    /// frame with no route back to the enclosing object's `my` unless the
    /// lambda is explicitly constructed with the object's namespace
    /// (confirmed Tcl semantics: `apply`'s body runs in the *global*
    /// namespace by default). Both are conservatively **not** followed —
    /// matching this codebase's "fall through rather than guess wrong"
    /// rule — rather than guessing whether the frame still resolves `my`.
    #[test]
    fn tn_uplevel_and_apply_bodies_conservatively_not_followed() {
        crate::common::install_surfaces();
        let uplevel_src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        uplevel 1 {my getOptions $k}\n    }\n}\n";
        assert_eq!(
            refs_at(uplevel_src, 1, 11),
            vec![1],
            "uplevel body not followed"
        );
        let apply_src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        apply {{} {my getOptions $k}}\n    }\n}\n";
        assert_eq!(
            refs_at(apply_src, 1, 11),
            vec![1],
            "apply lambda body not followed"
        );
    }
}

// `next` / `nextto` references.

mod next_dispatch {
    use super::*;

    /// FN→TP: `next` inside `Bar::getOptions`'s own body is a polymorphic
    /// reference to `Bar::getOptions` itself (the established attribution:
    /// a `next`/`nextto` site counts toward whichever method's body it is
    /// *written inside*, not the ancestor it dispatches to at runtime —
    /// `next` never mentions a method name for a rename to rewrite, so
    /// there is nothing there to attribute to the ancestor). This must be
    /// found however deeply the `next` call is nested in control flow.
    #[test]
    fn tp_next_dispatch_nested_in_if() {
        crate::common::install_surfaces();
        let src = "oo::class create Base {\n    method getOptions {key} { return $key }\n}\noo::class create Bar {\n    superclass Base\n    method getOptions {key} {\n        if {1} {\n            next $key\n        }\n    }\n}\n";
        // cursor on Bar's own `getOptions` declaration (line 5, col 11).
        assert_eq!(
            refs_at(src, 5, 11),
            vec![5, 7],
            "Bar decl + nested `next` site"
        );
    }

    /// TP: same for `nextto CLASS`, and at the top level (no extra nesting).
    #[test]
    fn tp_nextto_dispatch_top_level() {
        crate::common::install_surfaces();
        let src = "oo::class create Base {\n    method getOptions {key} { return $key }\n}\noo::class create Bar {\n    superclass Base\n    method getOptions {key} {\n        nextto Base $key\n    }\n}\n";
        assert_eq!(refs_at(src, 5, 11), vec![5, 6], "Bar decl + `nextto` site");
    }

    /// FP guard: cursor on the *superclass*'s own declaration does not pick
    /// up a subclass override's `next` call — `Base::getOptions`'s own
    /// body has no `next`/`nextto` of its own.
    #[test]
    fn fp_superclass_declaration_excludes_subclass_next_site() {
        crate::common::install_surfaces();
        let src = "oo::class create Base {\n    method getOptions {key} { return $key }\n}\noo::class create Bar {\n    superclass Base\n    method getOptions {key} {\n        next $key\n    }\n}\n";
        assert_eq!(
            refs_at(src, 1, 11),
            vec![1],
            "Base decl only — Bar's `next` is not Base's own"
        );
    }
}

// `::tcl::mathfunc` expr functions.

mod mathfunc_expr {
    use super::*;

    /// FN→TP: the reported shape — `Pi958()` inside `[expr { … }]` dispatches to
    /// the command `::tcl::mathfunc::Pi958`.
    #[test]
    fn tp_mathfunc_in_nested_expr_subst() {
        crate::common::install_surfaces();
        let src = "namespace eval ::tcl::mathfunc {\n    proc Pi958 {} { return 3.14 }\n}\nset x [expr {Pi958() / 2.0}]\n";
        // cursor on the `Pi958` proc name (line 1, col 9).
        assert_eq!(refs_at(src, 1, 9), vec![1, 3], "decl + expr-fn call");
    }

    /// TP: the same via a top-level `expr` command (not nested in `[ … ]`).
    #[test]
    fn tp_mathfunc_in_top_level_expr() {
        crate::common::install_surfaces();
        let src = "namespace eval ::tcl::mathfunc {\n    proc Half {x} { return [expr {$x / 2.0}] }\n}\nexpr {Half(4)}\n";
        let got = refs_at(src, 1, 9);
        assert!(got.contains(&1) && got.contains(&3), "decl + call: {got:?}");
    }

    /// FP guard: a *different* math function must not be pulled in — `Tau()`
    /// is not a reference to `Pi958`.
    #[test]
    fn fp_other_mathfunc_excluded() {
        crate::common::install_surfaces();
        let src = "namespace eval ::tcl::mathfunc {\n    proc Pi958 {} { return 3.14 }\n    proc Tau958 {} { return 6.28 }\n}\nset x [expr {Tau958()}]\n";
        assert_eq!(refs_at(src, 1, 9), vec![1], "only Pi958's declaration");
    }

    /// TN: a math-func proc that is never applied has only its declaration.
    #[test]
    fn tn_unused_mathfunc_only_declaration() {
        crate::common::install_surfaces();
        let src = "namespace eval ::tcl::mathfunc {\n    proc Unused {} { return 0 }\n}\n";
        assert_eq!(refs_at(src, 1, 9), vec![1], "declaration only");
    }
}

// `pkgIndex.tcl` `$dir` W210.

mod pkgindex_dir {
    use super::*;

    const READ_DIR: &str = "set f [file join $dir pkg.tcl]\nsource $f\n";

    /// FN→(no diagnostic): reading `$dir` in a `pkgIndex.tcl` is not
    /// read-before-set — the loader sets it before the script runs.
    #[test]
    fn tp_dir_read_in_pkgindex_suppressed() {
        crate::common::install_surfaces();
        assert!(
            !has_w210(READ_DIR, Some("/proj/pkgIndex.tcl")),
            "$dir in pkgIndex.tcl must not draw W210"
        );
    }

    /// FP guard: the suppression is filename-scoped — the same `$dir` read in
    /// an ordinary file is a genuine read-before-set.
    #[test]
    fn fp_dir_read_in_ordinary_file_still_fires() {
        crate::common::install_surfaces();
        assert!(
            has_w210(READ_DIR, Some("/proj/other.tcl")),
            "$dir outside pkgIndex.tcl is still read-before-set"
        );
    }

    /// FP guard: only `dir` is implicit — an unrelated undefined read in a
    /// `pkgIndex.tcl` still draws W210.
    #[test]
    fn fp_other_undefined_var_in_pkgindex_still_fires() {
        crate::common::install_surfaces();
        let src = "set f [file join $dir $missing]\nsource $f\n";
        assert!(
            has_w210(src, Some("/proj/pkgIndex.tcl")),
            "an undefined `$missing` is still read-before-set in pkgIndex.tcl"
        );
    }

    /// FP guard: the gate matches the *basename* exactly, so a look-alike
    /// filename that merely ends in `pkgIndex.tcl` (`notpkgIndex.tcl`) is not
    /// a package index and its `$dir` read still fires.
    #[test]
    fn fp_lookalike_filename_still_fires() {
        crate::common::install_surfaces();
        assert!(
            has_w210(READ_DIR, Some("/proj/notpkgIndex.tcl")),
            "a file merely ending in `pkgIndex.tcl` is not a package index"
        );
    }

    /// TN: a `dir` the script sets itself reads cleanly everywhere.
    #[test]
    fn tn_locally_set_dir_is_clean() {
        crate::common::install_surfaces();
        let src = "set dir /tmp\nset f [file join $dir pkg.tcl]\n";
        assert!(
            !has_w210(src, Some("/proj/other.tcl")),
            "a locally-set var is defined before read"
        );
    }
}

// Apply lambda tokens.

mod apply_lambda {
    use super::*;

    /// FN→TP: commands inside an `apply` lambda body are highlighted as a
    /// script (the reported bug), and the bare arg-list name is a parameter.
    #[test]
    fn tp_bare_arglist_param_and_body() {
        crate::common::install_surfaces();
        let src = "apply {dir {\n    puts $dir\n}} /tmp\n";
        assert_eq!(
            kind_of(src, "tcl", "dir").as_deref(),
            Some("parameter"),
            "bare arg-list `dir` is a parameter declaration"
        );
        assert_eq!(
            kind_of(src, "tcl", "puts").as_deref(),
            Some("function"),
            "the body command `puts` is highlighted as a function"
        );
    }

    /// TP: a braced arg-list keeps its parameter names.
    #[test]
    fn tp_braced_arglist_params() {
        crate::common::install_surfaces();
        let src = "apply {{a b} { expr {$a + $b} }} 1 2\n";
        assert_eq!(kind_of(src, "tcl", "a").as_deref(), Some("parameter"));
        assert_eq!(kind_of(src, "tcl", "b").as_deref(), Some("parameter"));
    }

    /// FP guard: `apply $lambda` is a runtime value, not a literal — the
    /// `$lambda` word stays a variable and is never split into a lambda.
    #[test]
    fn fp_variable_lambda_not_recursed() {
        crate::common::install_surfaces();
        let src = "apply $lambda a b\n";
        assert_eq!(
            kind_of(src, "tcl", "lambda").as_deref(),
            Some("variable"),
            "`$lambda` is a variable, not a lambda literal"
        );
    }
}

// Non-identifier method names.

/// Tcl puts no character restriction on a method name.  A cursor-word rule
/// stopping at `-`, `<`, and `>` truncates a hyphenated method, and TIP 558's
/// generated property accessors (`<ReadProp-NAME>` / `<WriteProp-NAME>`), to
/// a name no class declares, so neither resolves from a call site.
///
/// Oracle (tclsh 8.6.14 + 9.0.4): `method with-dash`, `method a.b`, and
/// `method <ReadProp-x>` all define real, dispatchable methods, and
/// `oo::configurable`'s `property x` generates exactly `<ReadProp-x>` /
/// `<WriteProp-x>`.  Only `with-dash` / `a.b` are *exported* (`TclOO` exports
/// a method iff its name starts with an ASCII lowercase letter), so the
/// angle-bracketed pair is reachable through `my` only.
mod non_identifier_method_names {
    use super::*;

    /// FN→TP: a hyphenated method's external call site is a reference.
    #[test]
    fn tp_hyphenated_method_call_site_is_a_reference() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method with-dash {} { return 1 }\n}\nC create rex\nrex with-dash\n";
        assert_eq!(refs_at(src, 1, 13), vec![1, 4], "decl + `rex with-dash`");
    }

    /// FN→TP: the cursor *on the call site* resolves back to the declaration
    /// too — the reverse direction, which shares the same word rule.
    #[test]
    fn tp_hyphenated_method_references_from_the_call_site() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method with-dash {} { return 1 }\n}\nC create rex\nrex with-dash\n";
        assert_eq!(refs_at(src, 4, 7), vec![1, 4]);
    }

    /// FN→TP: the TIP 558 accessor shape, dispatched internally via `my`.
    #[test]
    fn tp_angle_bracketed_property_accessor_my_dispatch_is_a_reference() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method <ReadProp-x> {} { return 2 }\n    method probe {} { my <ReadProp-x> }\n}\n";
        assert_eq!(refs_at(src, 1, 13), vec![1, 2], "decl + `my <ReadProp-x>`");
    }

    /// TP: a dotted method name is one word too.
    #[test]
    fn tp_dotted_method_call_site_is_a_reference() {
        crate::common::install_surfaces();
        let src =
            "oo::class create C {\n    method a.b {} { return 1 }\n}\nC create rex\nrex a.b\n";
        assert_eq!(refs_at(src, 1, 12), vec![1, 4]);
    }

    /// FP guard: `$x-1` is arithmetic, not a `-1` method on `$x`, even when
    /// `x` really does hold an object whose class has methods.
    #[test]
    fn fp_subtraction_on_an_object_variable_is_not_a_method_call() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method with-dash {} { return 1 }\n}\nset x [C new]\nset y [expr {$x-1}]\n";
        assert_eq!(refs_at(src, 1, 13), vec![1], "declaration only");
    }

    /// TN: a hyphenated *option flag* written after an unrelated command is
    /// not a reference to a same-named method.
    #[test]
    fn tn_option_flag_is_not_a_method_reference() {
        crate::common::install_surfaces();
        let src = "oo::class create C {\n    method with-dash {} { return 1 }\n}\nputs -nonewline with-dash\n";
        assert_eq!(refs_at(src, 1, 13), vec![1], "declaration only");
    }
}

// Namespace-aware bare class-command dispatch matching.

/// A bare `Factory make` is resolved the way Tcl resolves it — current
/// namespace first, then global — instead of by matching the class's simple
/// name as text.  Two classes sharing a tail name in different namespaces are
/// therefore not cross-linked, which matters because this
/// one scanner feeds references, rename (including consumer-document edits),
/// the code lens count and click, and call hierarchy: a wrong match rewrites
/// real code.
///
/// Oracle, identical on tclsh 8.6.14 and 9.0.4, for classes in `::a` and
/// `::b` each declaring `make`:
///
/// | written | in | result |
/// |---|---|---|
/// | `Factory make` | `::b` | `b-made` — `::b::Factory`, never `::a::Factory` |
/// | `Factory make` | `::a` | `a-made` |
/// | `Factory make` | `::c`, with no `::c::Factory` and no `::Factory` | `invalid command name "Factory"` |
/// | `Factory make` | `::d`, with a global `::Factory` | the global class |
/// | `::a::Factory make` | global | `a-made` |
mod namespace_scoped_class_dispatch {
    use super::*;

    /// Two same-tailed classes, one dispatch each.
    fn two_namespaces() -> &'static str {
        concat!(
            "namespace eval ::a {\n",
            "    oo::class create Factory {\n",
            "        classmethod make {} { return 1 }\n",
            "    }\n",
            "    Factory make\n",
            "}\n",
            "namespace eval ::b {\n",
            "    oo::class create Factory {\n",
            "        classmethod make {} { return 2 }\n",
            "    }\n",
            "    Factory make\n",
            "}\n",
            "::a::Factory make\n",
        )
    }

    /// TN (the issue's own repro) + TP in one: `::a::Factory::make` counts
    /// its own namespace's bare dispatch and the absolute spelling, and does
    /// **not** count `::b`'s bare dispatch.
    #[test]
    fn tn_bare_dispatch_in_a_sibling_namespace_is_not_cross_linked() {
        crate::common::install_surfaces();
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(
            classmethod_refs_at(two_namespaces(), 2, 20),
            vec![2, 4, 12],
            "decl + the `::a` bare dispatch + the absolute `::a::Factory make`"
        );
    }

    /// TN, the mirror direction: `::b::Factory::make` likewise keeps only its
    /// own sites.
    #[test]
    fn tn_the_mirror_direction_is_scoped_too() {
        crate::common::install_surfaces();
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(
            classmethod_refs_at(two_namespaces(), 8, 20),
            vec![8, 10],
            "decl + the `::b` bare dispatch only"
        );
    }

    /// TP: the global-fallback case still matches — a bare `Factory make`
    /// inside a namespace that declares no `Factory` reaches the global class.
    #[test]
    fn tp_global_fallback_dispatch_still_matches() {
        crate::common::install_surfaces();
        let src = concat!(
            "oo::class create Factory {\n",
            "    classmethod make {} { return 1 }\n",
            "}\n",
            "namespace eval ::d {\n",
            "    Factory make\n",
            "}\n",
            "Factory make\n",
        );
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(
            classmethod_refs_at(src, 1, 16),
            vec![1, 4, 6],
            "decl + the `::d` fallback dispatch + the top-level one"
        );
    }

    /// TN: where neither the current namespace nor the global namespace has a
    /// `Factory`, the call is `invalid command name` in real Tcl — so it is
    /// not a reference to the class in some *other* namespace.
    #[test]
    fn tn_dispatch_with_no_reachable_candidate_matches_nothing() {
        crate::common::install_surfaces();
        let src = concat!(
            "namespace eval ::a {\n",
            "    oo::class create Factory {\n",
            "        classmethod make {} { return 1 }\n",
            "    }\n",
            "}\n",
            "namespace eval ::c {\n",
            "    Factory make\n",
            "}\n",
        );
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(classmethod_refs_at(src, 2, 20), vec![2], "declaration only");
    }

    /// FP guard: a same-named *proc* in the calling namespace shadows the
    /// class, so the bare call is not a class dispatch at all.
    #[test]
    fn fp_a_shadowing_proc_in_the_calling_namespace_wins() {
        crate::common::install_surfaces();
        let src = concat!(
            "oo::class create Factory {\n",
            "    classmethod make {} { return 1 }\n",
            "}\n",
            "namespace eval ::e {\n",
            "    proc Factory {args} { return 2 }\n",
            "    Factory make\n",
            "}\n",
        );
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(classmethod_refs_at(src, 1, 16), vec![1], "declaration only");
    }

    /// TP: the object-command (`CLASS create NAME`) matcher keeps working —
    /// a bare `rex make` on an instance command still resolves.
    #[test]
    fn tp_object_command_dispatch_still_matches() {
        crate::common::install_surfaces();
        let src = concat!(
            "namespace eval ::a {\n",
            "    oo::class create Factory {\n",
            "        method make {} { return 1 }\n",
            "    }\n",
            "    Factory create rex\n",
            "    rex make\n",
            "}\n",
        );
        assert_eq!(refs_at(src, 2, 15), vec![2, 5], "decl + `rex make`");
    }

    /// TN + TP, the object-command half.
    ///
    /// `CLASS create NAME` binds `NAME` in the **creation site's** namespace,
    /// so `::a::Factory create rex` and `::b::Widget create rex` are two
    /// coexisting commands.  Oracle, identical on tclsh 9.0.4 and 8.6.16:
    ///
    /// ```text
    /// in ::a -> a-made
    /// in ::b -> b-made
    /// global a: a-made        ;# ::a::rex make
    /// global b: b-made        ;# ::b::rex make
    /// ```
    ///
    /// A flat bare-name `created_instance_commands` set would have
    /// `::b::Widget::make` count (and rename) `::a`'s `rex make`, while
    /// `::a::Factory::make` loses its own call site to last-write-wins.
    #[test]
    fn tn_object_command_dispatch_is_scoped_to_its_creation_namespace() {
        crate::common::install_surfaces();
        let src = concat!(
            "namespace eval ::a {\n",
            "    oo::class create Factory {\n",
            "        method make {} { return 1 }\n",
            "    }\n",
            "    Factory create rex\n",
            "    rex make\n",
            "}\n",
            "namespace eval ::b {\n",
            "    oo::class create Widget {\n",
            "        method make {} { return 2 }\n",
            "    }\n",
            "    Widget create rex\n",
            "    rex make\n",
            "}\n",
        );
        assert_eq!(
            refs_at(src, 2, 15),
            vec![2, 5],
            "::a::Factory::make: decl + its OWN `rex make`, never ::b's"
        );
        assert_eq!(
            refs_at(src, 9, 15),
            vec![9, 12],
            "::b::Widget::make: decl + its OWN `rex make`, never ::a's"
        );
    }

    /// FN→TP: an **explicit** `namespace import` creates a real command in the
    /// importing namespace, so a bare dispatch through the imported name is a
    /// reference to the source class's method.  This one scanner
    /// also drives rename, so missing it leaves the call site stale.
    ///
    /// Oracle (tclsh 9.0.4, probe `ns981.tcl`):
    ///
    /// ```text
    /// 1) import+bare in ::b : A-MADE
    ///    info commands ::b::Factory = ::b::Factory
    /// ```
    #[test]
    fn fn_to_tp_an_explicit_namespace_import_is_followed() {
        crate::common::install_surfaces();
        let src = concat!(
            "namespace eval ::a {\n",
            "    oo::class create Factory {\n",
            "        classmethod make {} { return 1 }\n",
            "    }\n",
            "    namespace export Factory\n",
            "}\n",
            "namespace eval ::b {\n",
            "    namespace import ::a::Factory\n",
            "    Factory make\n",
            "}\n",
        );
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(
            classmethod_refs_at(src, 2, 20),
            vec![2, 8],
            "decl + the bare dispatch through the imported name"
        );
    }

    /// TN (deliberate boundary): a **wildcard** import is not followed.
    /// Reproducing it needs the export-gated import snapshot —
    /// which commands existed in `::a` when the import ran — and inventing
    /// aliases without it would match sites the runtime never dispatches.
    /// Documented in this module's limitations list.
    #[test]
    fn tn_a_wildcard_import_is_not_followed() {
        crate::common::install_surfaces();
        let src = concat!(
            "namespace eval ::a {\n",
            "    oo::class create Factory {\n",
            "        classmethod make {} { return 1 }\n",
            "    }\n",
            "    namespace export Factory\n",
            "}\n",
            "namespace eval ::b {\n",
            "    namespace import ::a::*\n",
            "    Factory make\n",
            "}\n",
        );
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(
            classmethod_refs_at(src, 2, 20),
            vec![2],
            "declaration only — the wildcard-import model is out of scope (#1027)"
        );
    }

    /// FP guard: importing a *different* command does not make an unrelated
    /// bare `Factory make` a reference — the alias only maps the name it
    /// really imports.
    #[test]
    fn fp_an_unrelated_import_does_not_match() {
        crate::common::install_surfaces();
        let src = concat!(
            "namespace eval ::a {\n",
            "    oo::class create Factory {\n",
            "        classmethod make {} { return 1 }\n",
            "    }\n",
            "    proc helper {} { return 2 }\n",
            "    namespace export helper\n",
            "}\n",
            "namespace eval ::b {\n",
            "    namespace import ::a::helper\n",
            "    Factory make\n",
            "}\n",
        );
        // tclsh 8.6.18: `invalid command name "classmethod"`; tclsh 9.0.4/9.1.0
        // accept it, so this fixture runs under tcl9.0 (see `classmethod_refs_at`).
        assert_eq!(classmethod_refs_at(src, 2, 20), vec![2], "declaration only");
    }
}

#[test]
fn class_commands_follow_each_invocations_namespace_path_before_kind_selection() {
    crate::common::install_surfaces();
    // Review N10: a class command uses ordinary site-level command lookup.
    // A nearer procedure remains an occupant even though it is not a class.
    let source = concat!(
        "namespace eval left {oo::class create C {}}\n",
        "namespace eval right {oo::class create C {}}\n",
        "oo::class create C {}\n",
        "namespace eval app {\n",
        "    namespace path {::left ::right}\n",
        "    set one [C new]\n",
        "    puts [info object class $one]\n",
        "    namespace path {::right ::left}\n",
        "    set two [C new]\n",
        "    puts [info object class $two]\n",
        "    proc C {args} {return LOCAL}\n",
        "    puts [C new]\n",
        "}\n",
    );
    for (dialect, version) in [
        ("tcl8.6", tcl_dialect::TclVersion::V8_6),
        ("tcl9.0", tcl_dialect::TclVersion::V9_0),
        ("tcl9.1", tcl_dialect::TclVersion::V9_1),
    ] {
        if let Some(oracle) = tcl_test_support::witness_tclsh(version) {
            let result = tcl_test_support::run_script(&oracle.path, source.as_bytes())
                .expect("namespace-path oracle execution");
            assert!(result.success(), "{dialect}: {:?}", result.stderr);
            assert_eq!(result.stdout, b"::left::C\n::right::C\nLOCAL\n");
        }
        let analysis = tcl_irules::analyser().analyse(source, dialect);
        for (line, character, declaration, owner) in
            [(5, 13, 0, "::left::C"), (8, 13, 1, "::right::C")]
        {
            let definitions =
                tcl_ide_nav::definition::definition(source, line, character, &analysis);
            assert_eq!(
                ref_lines(&definitions),
                vec![declaration],
                "{dialect}: {owner}"
            );
            let hover = tcl_ide_assist::hover::hover(source, line, character, &analysis, None)
                .expect("class command hover");
            assert!(hover.value.contains(owner), "{dialect}: {}", hover.value);
            let hierarchy =
                tcl_ide_nav::type_hierarchy::prepare(source, line, character, &analysis);
            assert_eq!(hierarchy.len(), 1, "{dialect}: {owner}: {hierarchy:?}");
            assert_eq!(hierarchy[0].name, owner);
            assert_eq!(hierarchy[0].selection_range.start_line, declaration);
        }
        let definitions = tcl_ide_nav::definition::definition(source, 11, 10, &analysis);
        assert_eq!(
            ref_lines(&definitions),
            vec![10],
            "{dialect}: nearer procedure"
        );
        assert!(
            tcl_ide_nav::type_hierarchy::prepare(source, 11, 10, &analysis).is_empty(),
            "{dialect}: a nearer procedure must block all class candidates"
        );
        if let Some(hover) = tcl_ide_assist::hover::hover(source, 11, 10, &analysis, None) {
            assert!(
                !hover.value.contains("oo::class create"),
                "{dialect}: {}",
                hover.value
            );
        }
    }
}

#[test]
fn nested_class_hover_uses_the_original_namespace_path() {
    crate::common::install_surfaces();
    let source = concat!(
        "namespace eval left {oo::class create C {}}\n",
        "namespace eval right {oo::class create C {}}\n",
        "oo::class create C {}\n",
        "namespace eval app {\n",
        "    namespace path {::left ::right}\n",
        "    set one [C new]\n",
        "    puts [info object class $one]\n",
        "    namespace path {::right ::left}\n",
        "    set two [C new]\n",
        "    puts [info object class $two]\n",
        "    proc C {args} {return LOCAL}\n",
        "    puts [C new]\n",
        "}\n",
    );
    let analysis = analyse(source);
    let hover =
        tcl_ide_assist::hover::hover(source, 5, 13, &analysis, None).expect("class command hover");
    assert!(hover.value.contains("::left::C"), "{}", hover.value);
    let hierarchy = tcl_ide_nav::type_hierarchy::prepare(source, 5, 13, &analysis);
    assert_eq!(hierarchy.len(), 1);
    assert_eq!(hierarchy[0].name, "::left::C");
    assert_eq!(hierarchy[0].selection_range.start_line, 0);
    assert_eq!(
        tcl_ide_nav::type_hierarchy::prepare(source, 11, 10, &analysis),
        [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
    );
    if let Some(hover) = tcl_ide_assist::hover::hover(source, 11, 10, &analysis, None) {
        assert!(!hover.value.contains("oo::class create"), "{}", hover.value);
    }
}

#[test]
fn constructor_hover_does_not_reuse_a_moved_or_deleted_class_head() {
    crate::common::install_surfaces();
    let source = concat!(
        "oo::class create C {}\n",
        "C new\n",
        "rename C D\n",
        "C new\n",
        "rename D {}\n",
        "D new\n",
        "proc C {args} {return LOCAL}\n",
        "C new\n",
        "set text {C new}\n",
        "{*}{C} new\n",
    );
    let analysis = analyse(source);
    assert!(!analysis.allows_lexical_declaration_advice());
    let hover = tcl_ide_assist::hover::hover(source, 1, 0, &analysis, None)
        .expect("original constructor head");
    assert!(hover.value.contains("::C"), "{}", hover.value);
    for (line, character) in [(1, 1), (1, 2), (3, 0), (5, 0), (7, 0), (8, 10), (9, 3)] {
        if let Some(hover) = tcl_ide_assist::hover::hover(source, line, character, &analysis, None)
        {
            assert!(
                !hover.value.contains("oo::class create ::C"),
                "line {line}, column {character}: {}",
                hover.value
            );
        }
    }
}

#[test]
fn class_hover_does_not_borrow_a_stale_or_other_call_reference() {
    crate::common::install_surfaces();
    let source = "oo::class create C {}\noo::class create D {}\nC new\nD new\n";
    let mut analysis = analyse(source);
    let other = analysis
        .command_invocations
        .iter()
        .find(|call| call.name == "D")
        .and_then(|call| call.resolved_command_reference.clone())
        .expect("D invocation reference");
    analysis
        .command_invocations
        .iter_mut()
        .find(|call| call.name == "C")
        .expect("C invocation")
        .resolved_command_reference = Some(other);
    if let Some(hover) = tcl_ide_assist::hover::hover(source, 2, 0, &analysis, None) {
        assert!(
            !hover.value.contains("oo::class create ::D"),
            "another invocation's reference must not select D: {}",
            hover.value,
        );
    }
    assert!(
        tcl_ide_nav::type_hierarchy::prepare(source, 2, 0, &analysis)
            .iter()
            .all(|item| item.name != "::D")
    );
    let stale = source.replace("C new", "D new");
    assert!(tcl_ide_assist::hover::hover(&stale, 2, 0, &analysis, None).is_none());
    assert_eq!(
        tcl_ide_nav::type_hierarchy::prepare(&stale, 2, 0, &analysis),
        [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
    );
}
#[test]
fn class_navigation_does_not_ignore_info_object_execution_trace() {
    crate::common::install_surfaces();
    let source = concat!(
        "namespace eval left {oo::class create C {}}\n",
        "namespace eval right {oo::class create C {}}\n",
        "proc observe {args} {\n",
        "    trace remove execution ::oo::InfoObject::class enter ::observe\n",
        "    rename ::right::C ::right::moved\n",
        "}\n",
        "trace add execution ::oo::InfoObject::class enter ::observe\n",
        "namespace eval app {\n",
        "    namespace path {::left ::right}\n",
        "    set one [C new]\n",
        "    puts [info object class $one]\n",
        "    namespace path {::right ::left}\n",
        "    set two [C new]\n",
        "    puts [info object class $two]\n",
        "}\n",
    );
    if let Some(oracle) = tcl_test_support::witness_tclsh(tcl_dialect::TclVersion::V8_6) {
        let result = tcl_test_support::run_script(&oracle.path, source.as_bytes())
            .expect("execution trace oracle");
        assert!(result.success(), "{:?}", result.stderr);
        assert_eq!(result.stdout, b"::left::C\n::left::C\n");
        let untraced = source.replace(
            "trace add execution ::oo::InfoObject::class enter ::observe\n",
            "# no execution trace\n",
        );
        let result = tcl_test_support::run_script(&oracle.path, untraced.as_bytes())
            .expect("untraced oracle");
        assert!(result.success(), "{:?}", result.stderr);
        assert_eq!(result.stdout, b"::left::C\n::right::C\n");
    }
    let analysis = analyse(source);
    let definitions = tcl_ide_nav::definition::definition(source, 12, 13, &analysis);
    assert!(!ref_lines(&definitions).contains(&1));
    if let Some(hover) = tcl_ide_assist::hover::hover(source, 12, 13, &analysis, None) {
        assert!(!hover.value.contains("::right::C"), "{}", hover.value);
    }
    assert!(
        tcl_ide_nav::type_hierarchy::prepare(source, 12, 13, &analysis)
            .iter()
            .all(|item| item.name != "::right::C")
    );
}

/// #1778. `a:`/`p`, `a`/`:p` and `a` -> `:` -> `p` are three commands whose
/// rendered names collide. tclsh 8.6.18, 9.0.4 and 9.1.0 run each relative
/// call to its own definition (`A`, `B`, `N`); 8.4 and 8.5 cannot create
/// the non-global `:p`, so the vector starts at 8.6.
#[test]
fn colon_edge_commands_keep_their_own_definitions_and_references() {
    crate::common::install_surfaces();
    let src = "namespace eval a: {proc p {} {return A}}\n\
               namespace eval a {proc :p {} {return B}}\n\
               namespace eval a {namespace eval : {proc p {} {return N}}}\n\
               namespace eval a: {p}\n\
               namespace eval a {:p}\n\
               namespace eval a {namespace eval : {p}}\n";
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let analysis = tcl_irules::analyser().analyse(src, dialect).clone();
        for (call_line, call_col, def_line, def_col) in
            [(3, 19, 0, 24), (4, 18, 1, 23), (5, 36, 2, 41)]
        {
            let defs = tcl_ide_nav::definition::definition(src, call_line, call_col, &analysis);
            let starts: Vec<_> = defs
                .iter()
                .map(|range| (range.start_line, range.start_character))
                .collect();
            assert_eq!(
                starts,
                [(def_line, def_col)],
                "{dialect}: call on line {call_line}"
            );
        }
        assert_eq!(
            refs_at_dialect(src, dialect, 0, 24),
            [0, 3],
            "{dialect}: a:/p"
        );
        assert_eq!(
            refs_at_dialect(src, dialect, 1, 23),
            [1, 4],
            "{dialect}: a/:p"
        );
        assert_eq!(
            refs_at_dialect(src, dialect, 2, 41),
            [2, 5],
            "{dialect}: a/:/p"
        );
    }
}
