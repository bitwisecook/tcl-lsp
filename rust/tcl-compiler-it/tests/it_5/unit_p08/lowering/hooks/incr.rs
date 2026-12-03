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

//! Moved from `rust/tcl-compiler/src/lowering/hooks/incr.rs`'s `tests` module (item 264a, package P08).

#![allow(unused_imports)]
pub(crate) use super::*;
pub(crate) use tcl_compiler::command_binding::ir::Statement;
pub(crate) use tcl_compiler::lowering_hooks::{ArgTokenKind, LoweringCommand};

mod tests {

    use super::*;
    use tcl_compiler::lowering::lower_to_ir;
    use tcl_compiler::lowering_hooks::ArgTokenKind;
    use tcl_lexer::Span;
    use tcl_registry::CommandRegistry;

    fn reg() -> CommandRegistry {
        CommandRegistry::build_default().project_for_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
    }

    #[test]
    fn incr_single_arg_lowers_to_incr() {
        crate::install_surfaces();
        let m = lower_to_ir("incr i", reg().facts());
        assert_eq!(m.top_level.statements.len(), 1);
        match &m.top_level.statements[0] {
            Statement::Incr { name, amount, .. } => {
                assert_eq!(name, "i");
                assert!(amount.is_none());
            }
            other => panic!("expected Incr, got {other:?}"),
        }
    }

    #[test]
    fn incr_with_amount_lowers_to_incr() {
        crate::install_surfaces();
        let m = lower_to_ir("incr i 2", reg().facts());
        match &m.top_level.statements[0] {
            Statement::Incr { name, amount, .. } => {
                assert_eq!(name, "i");
                assert_eq!(amount.as_deref(), Some("2"));
            }
            other => panic!("expected Incr, got {other:?}"),
        }
    }

    #[test]
    fn incr_negative_amount_lowers_to_incr() {
        crate::install_surfaces();
        let m = lower_to_ir("incr counter -5", reg().facts());
        match &m.top_level.statements[0] {
            Statement::Incr { name, amount, .. } => {
                assert_eq!(name, "counter");
                assert_eq!(amount.as_deref(), Some("-5"));
            }
            other => panic!("expected Incr, got {other:?}"),
        }
    }

    #[test]
    fn incr_no_args_falls_back_to_call() {
        crate::install_surfaces();
        let m = lower_to_ir("incr", reg().facts());
        assert!(matches!(
            &m.top_level.statements[0],
            Statement::Call { command, .. } if command == "incr"
        ));
    }

    #[test]
    fn incr_too_many_args_falls_back_to_call() {
        crate::install_surfaces();
        let m = lower_to_ir("incr i 1 2", reg().facts());
        assert!(matches!(
            &m.top_level.statements[0],
            Statement::Call { command, .. } if command == "incr"
        ));
    }

    #[test]
    fn incr_with_brace_expansion_falls_back_to_call() {
        crate::install_surfaces();
        // {*} expansion hides the real arg count — must not take
        // the specialised Statement::Incr path.
        let m = lower_to_ir("incr {*}$args", reg().facts());
        assert!(matches!(
            &m.top_level.statements[0],
            Statement::Call { command, .. } if command == "incr"
        ));
    }

    /// The statement `src` lowers to under `dialect` — the configuration a
    /// real host builds, so the `{*}` grammar matches the document's.
    fn first_stmt_for_dialect(
        src: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Statement {
        let registry = tcl_registry::model::ingress::static_context_for_profile(dialect).commands();
        let m = tcl_compiler::lowering::lower_to_ir_with_config(
            src,
            registry.facts(),
            tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
        );
        m.top_level.statements[0].clone()
    }

    /// A computed name may not wear a static `Incr` shape.
    ///
    /// Under a grammar with no `{*}` expansion the word `{*}$n` is the
    /// literal `*` welded to `$n`, whose *representative* token is the
    /// braced `{*}` — literal enough to slip past the arg-kind check,
    /// computed enough that `Statement::Incr`'s static-name contract is a
    /// lie. It must stay a `Call`, the form `dynamic_names::scan_command`
    /// inspects.
    #[test]
    fn try_lower_incr_refuses_a_computed_name_under_an_expansionless_grammar() {
        crate::install_surfaces();
        for dialect in ["tcl8.4", "f5-irules"] {
            // The welded `{*}$n` shape exists only under tcl8.4: the F5
            // fork's implicit word break splits it into `*` + `$n`
            // (measurements §1/§3 row 6,
            // `docs/design/f5/bigip-irule-parser-measurements.md`), so its
            // name word is the *literal* `*` there, not a computed name.
            let sources: &[&str] = if *dialect == *"tcl8.4" {
                &["incr {*}$n", "incr x$n", "incr pre[f]"]
            } else {
                &["incr x$n", "incr pre[f]"]
            };
            for src in sources {
                let stmt = first_stmt_for_dialect(
                    src,
                    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
                );
                assert!(
                    matches!(&stmt, Statement::Call { command, .. } if command == "incr"),
                    "{dialect}: {src:?} must stay a Call, got {stmt:?}",
                );
            }
        }
    }

    /// The gate reads the *word*, not just its text: these names are
    /// spelled out (a backslash-escaped `$`, a brace-quoted `$n`) or name a
    /// static array whose key alone is computed, so they keep their typed
    /// `Statement::Incr`.
    #[test]
    fn try_lower_incr_keeps_the_specialisation_for_a_spelled_out_name() {
        crate::install_surfaces();
        for dialect in ["tcl9.0", "tcl8.6", "tcl8.4", "f5-irules"] {
            for src in ["incr x", "incr {$n}", "incr \\$x", "incr a($i)"] {
                let stmt = first_stmt_for_dialect(
                    src,
                    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
                );
                assert!(
                    matches!(&stmt, Statement::Incr { .. }),
                    "{dialect}: {src:?} must keep its typed Incr, got {stmt:?}",
                );
            }
        }
    }

    /// Under 9.0/8.6 `{*}$n` is a real expansion, which `has_expansion`
    /// rejects — the computed-name gate must not be what decides this case.
    #[test]
    fn try_lower_incr_leaves_the_expanded_name_word_on_its_existing_path() {
        crate::install_surfaces();
        for dialect in ["tcl9.0", "tcl8.6"] {
            let stmt = first_stmt_for_dialect(
                "incr {*}$n",
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            let Statement::Call {
                command, tokens, ..
            } = &stmt
            else {
                panic!("{dialect}: expected Call, got {stmt:?}");
            };
            assert_eq!(command, "incr");
            assert_eq!(
                tokens.as_ref().and_then(|t| t.expand_word.clone()),
                Some(vec![false, true]),
                "{dialect}: the word must still be marked as expanded",
            );
        }
    }

    #[test]
    fn incr_dispatcher_routes_through_try_lower_hook() {
        crate::install_surfaces();
        // The shared dispatcher in ``lowering_hooks::try_lower_hook``
        // must route ``incr`` to this module.
        let m = lower_to_ir("set a 1\nincr a\nputs $a", reg().facts());
        let stmts = &m.top_level.statements;
        assert_eq!(stmts.len(), 3);
        assert!(matches!(stmts[0], Statement::AssignConst { .. }));
        assert!(matches!(stmts[1], Statement::Incr { .. }));
        assert!(matches!(stmts[2], Statement::Call { .. }));
    }
}
