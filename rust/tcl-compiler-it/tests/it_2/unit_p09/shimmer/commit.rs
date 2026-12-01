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
pub(crate) use tcl_compiler::shimmer::commit::*;

mod tests {
    #[allow(unused_imports)]
    use self::src_scope::*;
    #[allow(unused_imports)]
    mod src_scope {
        pub use std::collections::{HashMap, HashSet};
        pub use tcl_compiler::analyses::LatticeValue;
        pub use tcl_compiler::cfg::{BlockId, Function as CfgFunction, Terminator};
        pub use tcl_compiler::expr_ast::{BinOp, ExprNode};
        pub use tcl_compiler::ir::Statement;
        pub use tcl_compiler::sccp::cfg_order;
        pub use tcl_compiler::shimmer::commit::*;
        pub use tcl_compiler::shimmer::hints::is_pure_value;
        pub use tcl_compiler::shimmer::hints::{inert_effective_args, is_numeric_compatible};
        pub use tcl_compiler::ssa::{SsaFunction, Symbol, ValueKey};
        pub use tcl_compiler::types::{TypeKind, TypeLattice};
        pub use tcl_compiler::value_transfer::FoldedType;
        pub use tcl_lexer::Span;
        pub use tcl_registry::value_transfer::RepresentationEvidence;
        pub use tcl_registry::{CommandRegistry, TclType};
        pub use tcl_source::limits::MAX_EXPR_NODE_DEPTH;
    }
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;

    /// The shipped catalogue projected for Tcl 8.6, the release these
    /// fixtures analyse.
    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
    }

    #[test]
    fn retained_increment_reads_use_literal_operand_names_without_reparsing_sigils() {
        crate::install_surfaces();
        // naming.compiler.retained-representation-metadata
        // docs/design/analysis/name-resolution-proofs/retained-representation-metadata.md
        // Exact original SSA read projection, not execution or cache equivalence.
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
        let unit = crate::unit_p09::shimmer::retained_representation_unit(
            "proc f {} {set value PLAIN; set {$value} 8; incr {$value}; set é PLAIN; set {é(} 3; incr {é(}}; f",
            std::sync::Arc::clone(&context),
        );
        let function = unit.function("::f").expect("original procedure");
        let commitments = crate::unit_p09::shimmer::first_use_commitments_for_function(
            function,
            context.commands(),
        );
        for (literal, stripped) in [("$value", "value"), ("é(", "é")] {
            let cell = function
                .ssa
                .var_symbol(literal)
                .expect("original literal-name cell");
            assert_eq!(commitments.get(&cell), Some(&TclType::Int), "{literal}");
            let other = function.ssa.var_symbol(stripped).expect(stripped);
            assert_ne!(other, cell);
            assert_ne!(commitments.get(&other), Some(&TclType::Int), "{stripped}");
        }
    }

    #[test]
    fn retained_increment_amount_uses_selected_original_word_and_represented_read() {
        crate::install_surfaces();
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
        for (amount, reads_step) in [("$step", true), ("\"$step\"", true), ("{$step}", false)] {
            let unit = crate::unit_p09::shimmer::retained_representation_unit(
                &format!("proc f {{}} {{set value 0; set step PLAIN; incr value {amount}}}; f"),
                std::sync::Arc::clone(&context),
            );
            let function = unit.function("::f").expect("actual original procedure");
            let step = function.ssa.var_symbol("step").expect("actual scalar step");
            let commitments = crate::unit_p09::shimmer::first_use_commitments_for_function(
                function,
                context.commands(),
            );
            assert_eq!(
                commitments.get(&step) == Some(&TclType::Int),
                reads_step,
                "{amount}: {commitments:?}"
            );
        }
    }

    fn facts_for<'a>(
        cu: &'a CompilationUnit,
        registry: &'a CommandRegistry,
        func: &str,
    ) -> (
        CommitFacts,
        &'a tcl_compiler::compilation_unit::FunctionUnit,
    ) {
        let fu = cu.function(func).unwrap();
        let ctx = CommitCtx {
            registry,
            context: tcl_compiler::shimmer::ShimmerContext::standalone(registry),
            ssa: &fu.ssa,
            source: tcl_compiler::ssa::SsaSourceView::unpositioned(&fu.ssa),
            types: &fu.types,
            values: &fu.sccp.values,
            folded: &fu.sccp.folded_types,
        };
        let facts = compute_commit_facts(
            &fu.cfg,
            &ctx,
            &fu.sccp.executable_blocks,
            &fu.sccp.executable_edges,
        );
        (facts, fu)
    }

    /// Straight-line: `expr` commits Numeric; the state at the following
    /// statement must-pays a List read (the classic second-conversion FN).
    #[test]
    fn straight_line_expr_commit_then_list_must_pay() {
        crate::install_surfaces();
        let r = registry();
        let cu = CompilationUnit::build_for("set v 5\nexpr {$v + 1}\nlindex $v 0", &r, false);
        let (facts, fu) = facts_for(&cu, &r, "::top");
        let ctx = CommitCtx {
            registry: &r,
            context: tcl_compiler::shimmer::ShimmerContext::standalone(&r),
            ssa: &fu.ssa,
            source: tcl_compiler::ssa::SsaSourceView::unpositioned(&fu.ssa),
            types: &fu.types,
            values: &fu.sccp.values,
            folded: &fu.sccp.folded_types,
        };
        let entry = fu.cfg.entry;
        let mut walker = facts.walker(&ctx, entry);
        let sym = fu.ssa.var_symbol("v").unwrap();
        let ssa_block = fu.ssa.blocks.get(&entry).unwrap();
        // Replay to just before the lindex call.
        for ss in &ssa_block.statements {
            if let Statement::Call { command, .. } = &ss.statement
                && command == "lindex"
            {
                let ver = ss.uses[&sym];
                let state = walker.state_of(sym, ver);
                assert!(
                    state.must_pay(TclType::List),
                    "expr committed Numeric; lindex must pay: {state:?}"
                );
                assert_eq!(state.single_committed(), Some(TclType::Numeric));
                return;
            }
            walker.step(&ss.statement, &ss.uses);
        }
        panic!("lindex statement not found");
    }

    /// Branch case: one arm commits Numeric (expr), the other List (llength).
    /// After the merge a Dict read pays on both paths (fires); a List read
    /// pays on only one (stays silent).
    #[test]
    fn merge_of_two_commitments_is_must_only_off_both() {
        crate::install_surfaces();
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let r = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        // One numeric element reaches the merge from both arms. A two-element
        // value makes the arithmetic arm error before the following read.
        let src = "proc f {c} {\n  set a {1}\n  if {$c} { expr {$a + 1} } else { llength $a }\n  dict size $a\n}\n";
        let cu = CompilationUnit::build_for_profile(src, r, false, profile);
        let (facts, fu) = facts_for(&cu, r, "::f");
        let ctx = CommitCtx {
            registry: r,
            context: tcl_compiler::shimmer::ShimmerContext::standalone(r),
            ssa: &fu.ssa,
            source: tcl_compiler::ssa::SsaSourceView::unpositioned(&fu.ssa),
            types: &fu.types,
            values: &fu.sccp.values,
            folded: &fu.sccp.folded_types,
        };
        // Find the block holding the `dict size` call and replay to it.
        for (&bid, ssa_block) in &fu.ssa.blocks {
            let mut walker = facts.walker(&ctx, bid);
            for (index, ss) in ssa_block.statements.iter().enumerate() {
                if let Statement::Call { command, args, .. } = &ss.statement
                    && command == "dict"
                    && args.first().map(String::as_str) == Some("size")
                {
                    let source =
                        tcl_compiler::ssa::SsaSourceView::at_statement(&fu.ssa, bid, index);
                    let sym = source.symbol("a").unwrap();
                    let ver = ss.uses[&sym];
                    let state = walker.state_of(sym, ver);
                    assert!(
                        state.must_pay(TclType::Dict),
                        "both arms committed non-Dict; dict read must pay: {state:?}"
                    );
                    assert!(
                        !state.must_pay(TclType::List),
                        "one arm committed List; a List read pays on one path only: {state:?}"
                    );
                    return;
                }
                walker.step(&ss.statement, &ss.uses);
            }
        }
        panic!("dict size statement not found");
    }

    #[test]
    fn current_numeric_category_supersedes_semantic_labels_and_replay() {
        crate::install_surfaces();
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let r = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        // The reached increment creates the numeric store; the list read
        // pays a conversion from that current integer representation.
        let src = "set x 0; incr x; llength $x";
        let cu = CompilationUnit::build_for_profile(src, r, false, profile);
        let warnings = tcl_compiler::shimmer::find_shimmer_warnings_for_cu(&cu, r);
        let warning = warnings
            .iter()
            .find(|warning| warning.variable == "x" && warning.command == "llength")
            .unwrap_or_else(|| panic!("original numeric read: {warnings:?}"));
        assert_eq!(warning.from_type, TclType::Int);
        assert_eq!(warning.to_type, TclType::List);
    }

    #[test]
    fn selected_length_replay_preserves_only_the_actual_native_numeric_cache() {
        crate::install_surfaces();
        let source = "set x 0; incr x; llength $x; incr x";
        let last = u32::try_from(source.rfind("incr").unwrap()).unwrap();
        for name in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            let profile = tcl_dialect::DialectProfile::find(name).unwrap();
            let registry =
                tcl_registry::model::ingress::static_context_for_profile(profile).commands();
            let unit = CompilationUnit::build_for_profile(source, registry, false, profile);
            let (facts, function) = facts_for(&unit, registry, "::top");
            let context = CommitCtx {
                registry,
                context: tcl_compiler::shimmer::ShimmerContext::standalone(registry),
                ssa: &function.ssa,
                source: tcl_compiler::ssa::SsaSourceView::unpositioned(&function.ssa),
                types: &function.types,
                values: &function.sccp.values,
                folded: &function.sccp.folded_types,
            };
            let mut found = false;
            for (&block, body) in &function.ssa.blocks {
                let mut walker = facts.walker(&context, block);
                for (index, statement) in body.statements.iter().enumerate() {
                    if statement.statement.span().start() == last {
                        let point = tcl_compiler::ssa::SsaSourceView::at_statement(
                            &function.ssa,
                            block,
                            index,
                        );
                        let read = point
                            .reaching_binding("x", registry)
                            .expect("original increment binding");
                        assert_eq!(
                            walker
                                .state_of(read.symbol, read.version.unwrap())
                                .single_committed(),
                            Some(if name == "tcl8.6" {
                                TclType::List
                            } else {
                                TclType::Int
                            }),
                            "{name}"
                        );
                        found = true;
                    }
                    walker.step(&statement.statement, &statement.uses);
                }
            }
            assert!(found, "original increment must be retained: {name}");
        }
    }

    #[test]
    fn an_erroring_conversion_arm_cannot_commit_the_normal_merge() {
        crate::install_surfaces();
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let r = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        // An actual two-element native list supplies independent physical
        // representation evidence; its arithmetic conversion still errors,
        // so only the successful list read reaches the final `llength`.
        let src = "proc f {c} {\n set a [list 1 2]\n\
                   if {$c} {expr {$a + 1}} else {llength $a}\n llength $a\n}";
        let cu = CompilationUnit::build_for_profile(src, r, false, profile);
        let warnings = tcl_compiler::shimmer::find_shimmer_warnings_for_cu(&cu, r);
        assert!(
            warnings
                .iter()
                .all(|warning| !(warning.variable == "a" && warning.command == "llength")),
            "{warnings:?}"
        );
    }

    /// Def-site pushback: a pure literal whose only typed read is a List read
    /// resolves to `List` in the single-commitments map.
    #[test]
    fn single_commitment_pushback_for_pure_literal() {
        crate::install_surfaces();
        let r = registry();
        let cu = CompilationUnit::build_for("set l {1 2 3}\nllength $l", &r, false);
        let (facts, fu) = facts_for(&cu, &r, "::top");
        let ctx = CommitCtx {
            registry: &r,
            context: tcl_compiler::shimmer::ShimmerContext::standalone(&r),
            ssa: &fu.ssa,
            source: tcl_compiler::ssa::SsaSourceView::unpositioned(&fu.ssa),
            types: &fu.types,
            values: &fu.sccp.values,
            folded: &fu.sccp.folded_types,
        };
        let pushback = facts.single_commitments(&ctx);
        let sym = fu.ssa.var_symbol("l").unwrap();
        assert_eq!(
            pushback.get(&(sym, 1)),
            Some(&TclType::List),
            "pure literal first-used-as-list must push back List: {pushback:?}"
        );
    }

    /// A committed producer (`[dict create]`) is not "first used as" anything —
    /// the pushback map only covers pure defs.
    #[test]
    fn no_pushback_for_committed_producer() {
        crate::install_surfaces();
        let r = registry();
        let cu = CompilationUnit::build_for("set d [dict create a 1]\nllength $d", &r, false);
        let (facts, fu) = facts_for(&cu, &r, "::top");
        let ctx = CommitCtx {
            registry: &r,
            context: tcl_compiler::shimmer::ShimmerContext::standalone(&r),
            ssa: &fu.ssa,
            source: tcl_compiler::ssa::SsaSourceView::unpositioned(&fu.ssa),
            types: &fu.types,
            values: &fu.sccp.values,
            folded: &fu.sccp.folded_types,
        };
        let pushback = facts.single_commitments(&ctx);
        let sym = fu.ssa.var_symbol("d").unwrap();
        assert!(
            !pushback.contains_key(&(sym, 1)),
            "committed producers must not appear in the pushback map: {pushback:?}"
        );
    }
}
