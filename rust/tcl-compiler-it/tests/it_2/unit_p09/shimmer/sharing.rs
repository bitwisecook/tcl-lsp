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

#[allow(unused_imports)]
pub(crate) use tcl_compiler::shimmer::sharing::*;

mod tests {
    #[allow(unused_imports)]
    use self::src_scope::*;
    #[allow(unused_imports)]
    mod src_scope {
        pub use std::collections::{HashMap, HashSet};
        pub use tcl_compiler::cfg::{BlockId, Function as CfgFunction};
        pub use tcl_compiler::def_use::{DefUseFacts, UseKind, UseSite};
        pub use tcl_compiler::ir::Statement;
        pub use tcl_compiler::sccp::cfg_order;
        pub use tcl_compiler::shimmer::SharingWarning;

        pub use tcl_compiler::shimmer::sharing::*;
        pub use tcl_compiler::ssa::{SsaFunction, Symbol, Version};
        pub use tcl_core_types::DiagCode;
        pub use tcl_lexer::Span;
        pub use tcl_registry::CommandRegistry;
    }
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::side_effects::{SideEffect, SideEffectTarget};
    use tcl_registry::{ArgRole, Arity, CommandSpec, RepresentationEffect, Traits};

    /// The shipped catalogue projected for Tcl 8.6, the release these
    /// fixtures analyse.
    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
    }

    fn warnings_for_fn_with_registry(
        src: &str,
        name: &str,
        registry: &CommandRegistry,
    ) -> Vec<SharingWarning> {
        let cu = CompilationUnit::build_for(src, registry, false);
        assert!(cu.function(name).is_some(), "{name}");
        tcl_compiler::shimmer::find_sharing_warnings_for_cu(&cu, registry)
    }

    fn warnings_for_fn(src: &str, name: &str) -> Vec<SharingWarning> {
        warnings_for_fn_with_registry(src, name, &registry())
    }

    fn warnings_for(src: &str) -> Vec<SharingWarning> {
        warnings_for_fn(src, "::top")
    }

    #[test]
    fn sharing_destinations_use_original_scalar_name_data() {
        crate::install_surfaces();
        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        for (operand, expected) in [
            ("plain", Some("plain")),
            ("{$literal}", Some("$literal")),
            ("{${literal}}", Some("${literal}")),
            ("array(key)", None),
        ] {
            let source = format!(
                "proc p {{}} {{set source [list 1 2 3]; set {operand} $source; lappend {operand} y; llength $source}}"
            );
            let unit = CompilationUnit::build_for(&source, registry, false);
            let warnings = tcl_compiler::shimmer::find_sharing_warnings_for_cu(&unit, registry);
            assert_eq!(
                warnings
                    .iter()
                    .find(|warning| warning.code == DiagCode::S103)
                    .map(|warning| warning.variable.as_str()),
                expected,
                "{operand}: {warnings:?}"
            );
        }
        let unit = CompilationUnit::build_for(
            "proc p {selector} {set source [list 1 2 3]; set $selector $source; lappend $selector y; llength $source}",
            registry,
            false,
        );
        assert!(tcl_compiler::shimmer::find_sharing_warnings_for_cu(&unit, registry).is_empty());
    }

    /// TP: the tight pattern — `set b $a`, `lappend b`, `a` read afterwards.
    /// tclsh 8.6.14 (pointer identity is the evidence):
    ///
    /// ```text
    /// set a [lrepeat 1000 x]; set b $a
    ///   b before:  object pointer at 0x...eff0   (same object as a)
    ///   lappend b y
    ///   b after:   object pointer at 0x...fa10   (fresh duplicate)
    ///   a after:   object pointer at 0x...eff0   (original, untouched)
    /// ```
    #[test]
    fn s103_fires_for_copy_then_lappend_with_source_live() {
        crate::install_surfaces();
        let w = warnings_for("set a [lrepeat 1000 x]\nset b $a\nlappend b y\nputs [llength $a]");
        assert_eq!(w.len(), 1, "expected exactly one S103: {w:?}");
        assert_eq!(w[0].variable, "b");
        assert_eq!(w[0].shared_with, "a");
        assert_eq!(w[0].command, "lappend");
        assert_eq!(w[0].code, DiagCode::S103);
    }

    #[test]
    fn s103_consumes_representation_effect_without_command_name_knowledge() {
        crate::install_surfaces();
        let mut registry = registry();
        registry.insert(CommandSpec {
            name: "bagmutate",
            traits: Traits::READS_BEFORE_WRITE | Traits::FIRST_ARG_VARNAME,
            arity: Arity::at_least(2),
            arg_roles: &[(0, ArgRole::VarWrite)],
            assigns_variable_at: Some(0),
            representation_effect: Some(RepresentationEffect::copy_on_write_container(0, 2)),
            side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
                target: SideEffectTarget::Variable,
                reads: true,
                writes: true,
                ..SideEffect::DEFAULT
            }]),
            ..CommandSpec::DEFAULT
        });
        let warnings = warnings_for_fn_with_registry(
            "set a [list 1 2 3]\nset b $a\nbagmutate b y\nputs [llength $a]",
            "::top",
            &registry,
        );

        assert_eq!(
            warnings.len(),
            1,
            "registry-declared mutation: {warnings:?}"
        );
        assert_eq!(warnings[0].command, "bagmutate");
    }

    /// TP: `lset` on the copy (tclsh-verified: `set d $c; lset d 0 z` gives
    /// `d` a fresh object pointer while `c` keeps the original).
    #[test]
    fn s103_fires_for_lset_on_shared_copy() {
        crate::install_surfaces();
        let w = warnings_for("set c [list 1 2 3]\nset d $c\nlset d 0 z\nputs [llength $c]");
        assert_eq!(w.len(), 1, "expected exactly one S103: {w:?}");
        assert_eq!(w[0].command, "lset");
    }

    /// TP: `dict set` on the copy (tclsh-verified: `set f $e; dict set f k3
    /// v3` gives `f` a fresh object pointer while `e` keeps the original).
    #[test]
    fn s103_fires_for_dict_set_on_shared_copy() {
        crate::install_surfaces();
        let w = warnings_for(
            "set e [dict create k1 v1]\nset f $e\ndict set f k3 v3\nputs [dict size $e]",
        );
        assert_eq!(w.len(), 1, "expected exactly one S103: {w:?}");
        assert_eq!(w[0].command, "dict");
        assert_eq!(w[0].variable, "f");
    }

    /// TP, symmetric direction: mutating the SOURCE while the copy lives
    /// (tclsh-verified: `set h $g; lappend g z` gives `g` a fresh pointer
    /// while `h` keeps the original) — the task design's case (b).
    #[test]
    fn s103_fires_for_mutating_the_source_while_copy_lives() {
        crate::install_surfaces();
        let w = warnings_for("set g [list 1 2 3]\nset h $g\nlappend g z\nputs [llength $h]");
        assert_eq!(w.len(), 1, "expected exactly one S103: {w:?}");
        assert_eq!(w[0].variable, "g");
        assert_eq!(w[0].shared_with, "h");
    }

    /// TP: the quoted pure-copy spelling `set b "$a"` shares the same
    /// object (tclsh-verified: identical object pointer, and `lappend b`
    /// then duplicates), so it forms a pair too.
    #[test]
    fn s103_fires_for_quoted_pure_copy() {
        crate::install_surfaces();
        let w = warnings_for("set a [list 1 2 3]\nset b \"$a\"\nlappend b y\nputs [llength $a]");
        assert_eq!(w.len(), 1, "expected exactly one S103: {w:?}");
    }

    /// TP: the source may be a proc parameter — the in-proc `set b $lst`
    /// alias shares with the parameter slot, so the first `lappend b`
    /// duplicates (tclsh-verified inside a proc: `b` gets a fresh pointer).
    /// Only *direct* parameter mutation is the excluded idiom.
    #[test]
    fn s103_fires_for_copy_from_parameter_still_read() {
        crate::install_surfaces();
        let w = warnings_for_fn(
            "proc p {lst} {\n  set b $lst\n  lappend b x\n  return [llength $lst]\n}",
            "::p",
        );
        assert_eq!(w.len(), 1, "expected exactly one S103: {w:?}");
        assert_eq!(w[0].variable, "b");
        assert_eq!(w[0].shared_with, "lst");
    }

    /// TP: the live partner read may sit in a later (reachable) block.
    #[test]
    fn s103_fires_when_partner_read_in_later_block() {
        crate::install_surfaces();
        let w = warnings_for_fn(
            "proc p {c} {\n  set a [list 1 2 3]\n  set b $a\n  lappend b x\n  if {$c} { puts [llength $a] }\n  return $b\n}",
            "::p",
        );
        assert_eq!(w.len(), 1, "expected exactly one S103: {w:?}");
    }

    /// FP guard: mutating a parameter directly is the accepted idiom — the
    /// caller's copy is the normal case; silent.
    #[test]
    fn s103_silent_for_direct_parameter_mutation() {
        crate::install_surfaces();
        let w = warnings_for_fn("proc p {l} {\n  lappend l x\n  return $l\n}", "::p");
        assert!(w.is_empty(), "direct param mutation must be silent: {w:?}");
    }

    /// FP guard: an explicit copy (`lrange $a 0 end`) is not a pure-var-ref
    /// assignment — no pair, silent.
    #[test]
    fn s103_silent_for_explicit_copy() {
        crate::install_surfaces();
        let w = warnings_for(
            "set a [list 1 2 3]\nset b [lrange $a 0 end]\nlappend b y\nputs [llength $a]",
        );
        assert!(w.is_empty(), "explicit copy must be silent: {w:?}");
    }

    #[test]
    fn s103_silent_when_source_dead_after_mutation() {
        crate::install_surfaces();
        let registry = registry();
        let unit = CompilationUnit::build_for(
            "set a [list 1 2 3]\nset b $a\nlappend b y\nputs [llength $b]",
            &registry,
            false,
        );
        let warnings = tcl_compiler::shimmer::find_sharing_warnings_for_cu(&unit, &registry);
        assert!(
            warnings.is_empty(),
            "dead source must be silent: {warnings:?}"
        );
    }

    /// FP guard: the source was redefined before the mutation — `b` is the
    /// sole holder at the write (tclsh-verified: `set n $m; set m "gone";
    /// lappend n y` keeps `n`'s object pointer — no duplicate), silent.
    #[test]
    fn s103_silent_when_source_redefined_before_mutation() {
        crate::install_surfaces();
        let w = warnings_for(
            "set m [list 1 2 3]\nset n $m\nset m gone\nlappend n y\nputs [llength $n]\nputs $m",
        );
        assert!(w.is_empty(), "redefined source must be silent: {w:?}");
    }

    /// FP guard: array elements conflate onto one SSA symbol per array —
    /// a pair involving one may mix distinct runtime slots (FP-SH-13);
    /// silent.
    #[test]
    fn s103_silent_for_array_elements() {
        crate::install_surfaces();
        let w = warnings_for(
            "set arr(src) [list 1 2 3]\nset b $arr(src)\nlappend b y\nputs [llength $arr(src)]",
        );
        assert!(w.is_empty(), "array-element source must be silent: {w:?}");
        let w = warnings_for(
            "set a [list 1 2 3]\nset arr(dst) $a\nlappend arr(dst) y\nputs [llength $a]",
        );
        assert!(w.is_empty(), "array-element target must be silent: {w:?}");
    }

    /// FP guard: a second mutation of the same variable consumes the
    /// *duplicate's* version, not the copy's — only the first mutation
    /// pays the copy, so only one S103 fires.
    #[test]
    fn s103_fires_once_for_repeated_mutation() {
        crate::install_surfaces();
        let w = warnings_for(
            "set a [list 1 2 3]\nset b $a\nlappend b x\nlappend b y\nputs [llength $a]",
        );
        assert_eq!(w.len(), 1, "only the first mutation copies: {w:?}");
    }

    /// FP guard: `upvar`-aliased names abstain (another route reaches the
    /// slot), mirroring the sibling passes' alias guards.
    #[test]
    fn s103_silent_for_upvar_aliased_name() {
        crate::install_surfaces();
        let w = warnings_for_fn(
            "proc p {} {\n  upvar 1 outer b\n  set a [list 1 2 3]\n  set b $a\n  lappend b y\n  puts [llength $a]\n}",
            "::p",
        );
        assert!(w.is_empty(), "upvar-aliased target must be silent: {w:?}");
    }

    /// FP guard: an `eval` barrier between the copy and the mutation can
    /// rewrite either variable without an SSA version bump — abstain.
    #[test]
    fn s103_silent_across_barrier() {
        crate::install_surfaces();
        let w = warnings_for(
            "set a [list 1 2 3]\nset b $a\neval $::code\nlappend b y\nputs [llength $a]",
        );
        assert!(
            w.is_empty(),
            "a barrier between copy and mutation must abstain: {w:?}"
        );
    }

    /// FP guard: non-mutating arities — `lappend b` (read/create only) and
    /// `lset b v` (whole-value replacement, no surgery on the old value) —
    /// stay silent.
    #[test]
    fn s103_silent_for_non_mutating_arities() {
        crate::install_surfaces();
        let w = warnings_for("set a [list 1 2 3]\nset b $a\nlappend b\nputs [llength $a]");
        assert!(
            w.is_empty(),
            "`lappend b` with no values must be silent: {w:?}"
        );
        let w = warnings_for("set a [list 1 2 3]\nset b $a\nlset b {}\nputs [llength $a]");
        assert!(
            w.is_empty(),
            "index-less `lset` is a plain assignment: {w:?}"
        );
    }

    /// The warning's related spans anchor the copy statement and the
    /// still-live read, and the primary span covers the mutation.
    #[test]
    fn s103_spans_anchor_mutation_copy_and_read() {
        crate::install_surfaces();
        let src = "set a [list 1 2 3]\nset b $a\nlappend b y\nputs [llength $a]";
        let w = warnings_for(src);
        assert_eq!(w.len(), 1, "{w:?}");
        let text = |sp: Span| &src[sp.start() as usize..sp.end() as usize];
        assert_eq!(text(w[0].span), "lappend b y");
        assert_eq!(w[0].related.len(), 2, "{:?}", w[0].related);
        assert_eq!(text(w[0].related[0].0), "set b $a");
        assert_eq!(text(w[0].related[1].0), "puts [llength $a]");
    }
}
