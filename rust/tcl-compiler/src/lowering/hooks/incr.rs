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

//! Lower the `incr` command to a typed IR statement.
//!
//! `incr name ?amount?` increments `name` by `amount` (default 1)
//! and returns the new value. Specialises to [`Statement::Incr`]
//! when:
//!
//! 1. There is no `{*}` argument expansion (otherwise the runtime
//!    arg count is unknown and the specialised path is unsafe).
//! 2. There is at least one positional argument (the variable name).
//! 3. There are at most two positional arguments (name + optional
//!    amount).
//!
//! Anything else falls back to a generic [`Statement::Call`] so the
//! runtime sees the original argument list and arity checks fire on
//! the unmodified word vector.

use crate::lowering_hooks::{ArgTokenKind, LoweringCommand, has_expansion, make_call};
use tcl_binding::command_binding::ir::Statement;

/// Lower `incr` to [`Statement::Incr`] or fall back to
/// [`Statement::Call`] when the call shape is not the
/// specialise-able `incr name ?amount?` form.
#[must_use]
pub fn try_lower_incr(cmd: &LoweringCommand<'_>, safe_on_uninit: bool) -> Statement {
    if has_expansion(cmd) || cmd.args.is_empty() || cmd.args.len() > 2 {
        return make_call(cmd);
    }
    // A *compound* name word computes the name too, and the arg-kind check
    // below cannot see it: only the word's representative token is
    // consulted, so under a grammar with no `{*}` expansion (8.4, iRules)
    // `incr {*}$n` reads as a `Str` word while its value is the literal `*`
    // welded to whatever `$n` holds — the same hazard `lower_set` guards.
    // `Statement::Incr`'s `name` is static by contract and
    // `dynamic_names::scan_statement` never inspects it, so a computed name
    // must stay a generic `Call`, the form `scan_command` does inspect and
    // which raises the dynamic-write barrier the value-motion passes need.
    //
    // Only a word that really substitutes is examined, because
    // `names_a_dynamic_variable` reads text alone: `incr \$x` is one literal
    // token naming the variable `$x`, and `incr {$n}` names `$n`, neither of
    // which substitutes anything. Conversely a computed array *key*
    // (`incr a($i)`) is not a computed name — the array is named statically
    // and codegen builds the key at run time — the same line
    // `names_a_dynamic_variable` already draws for `scan_command`.
    if !cmd.arg_is_static_literal(0)
        && tcl_binding::dynamic_names::names_a_dynamic_variable(&cmd.args[0])
    {
        return make_call(cmd);
    }
    // A brace-string name (`incr {a($x)} 3`) suppresses substitution of an
    // array-element key — thread it through like `set` does.
    let name_braced = matches!(cmd.arg_kinds.first(), Some(ArgTokenKind::Str))
        && cmd.single_token_word.get(1).copied().unwrap_or(false);
    // A braced amount (`incr x {$n}`) is its own text, so it is carried the
    // same way: read as a substitution it would add `$n`'s value where every
    // release raises `expected integer but got "$n"`.
    let amount_braced = matches!(cmd.arg_kinds.get(1), Some(ArgTokenKind::Str))
        && cmd.single_token_word.get(2).copied().unwrap_or(false);
    Statement::Incr {
        span: cmd.span,
        name: cmd.args[0].clone(),
        name_braced,
        amount: cmd.args.get(1).cloned(),
        amount_braced,
        safe_on_uninit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lowering_hooks::ArgTokenKind;
    use tcl_lexer::Span;

    // Unit-level coverage of try_lower_incr for shape combinations
    // that lower_to_ir cannot easily reach (e.g. the no-args and
    // expansion cases via direct LoweringCommand construction).

    fn make_cmd<'a>(
        args: &'a [String],
        single: &'a [bool],
        kinds: &'a [ArgTokenKind],
        expand: Option<&'a [bool]>,
    ) -> LoweringCommand<'a> {
        LoweringCommand {
            span: Span::new(0, 8),
            name: "incr",
            resolution_namespace: "::",
            args,
            single_token_word: single,
            expand_word: expand,
            tokens: None,
            arg_kinds: kinds,
            dialect: None,
            lexer_config: tcl_lexer::LexerConfig::default(),
        }
    }

    #[test]
    fn unit_incr_basic() {
        let args = vec!["i".to_string()];
        let single = vec![true, true];
        let kinds = vec![ArgTokenKind::Esc];
        let cmd = make_cmd(&args, &single, &kinds, None);
        match try_lower_incr(&cmd, false) {
            Statement::Incr {
                name,
                amount,
                safe_on_uninit,
                ..
            } => {
                assert_eq!(name, "i");
                assert!(amount.is_none());
                assert!(!safe_on_uninit);
            }
            other => panic!("expected Incr, got {other:?}"),
        }
    }

    #[test]
    fn unit_incr_with_amount() {
        let args = vec!["i".to_string(), "5".to_string()];
        let single = vec![true, true, true];
        let kinds = vec![ArgTokenKind::Esc, ArgTokenKind::Esc];
        let cmd = make_cmd(&args, &single, &kinds, None);
        match try_lower_incr(&cmd, false) {
            Statement::Incr { amount, .. } => assert_eq!(amount.as_deref(), Some("5")),
            other => panic!("expected Incr, got {other:?}"),
        }
    }

    #[test]
    fn unit_incr_empty_args_makes_call() {
        let args: Vec<String> = vec![];
        let single = vec![true];
        let kinds: Vec<ArgTokenKind> = vec![];
        let cmd = make_cmd(&args, &single, &kinds, None);
        assert!(matches!(
            try_lower_incr(&cmd, false),
            Statement::Call { .. }
        ));
    }

    #[test]
    fn unit_incr_expansion_makes_call() {
        let args = vec!["i".to_string()];
        let single = vec![true, true];
        let kinds = vec![ArgTokenKind::Var];
        let expand = vec![false, true];
        let cmd = make_cmd(&args, &single, &kinds, Some(&expand));
        match try_lower_incr(&cmd, false) {
            Statement::Call {
                command, args: a, ..
            } => {
                assert_eq!(command, "incr");
                assert_eq!(a, vec!["i"]);
            }
            other => panic!("expected Call, got {other:?}"),
        }
    }
}
