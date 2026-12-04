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

//! Lower the `expr` and `return` commands to typed IR statements.
//!
//! `expr <one-word>` lowers to [`Statement::ExprEval`] when the
//! single argument is a single *literal* token (typically a braced
//! expression). Multi-arg forms, a lone substitution (`expr $e`)
//! and `{*}` expansion fall through to a generic
//! [`Statement::Call`] so the runtime sees the original argument
//! list.
//!
//! `return ?value?` lowers to [`Statement::Return`] when the call
//! is the simple `return` or `return value` shape. A lone `-code` is also
//! result data; option/value pairs and other multiword forms emit a
//! [`Statement::Barrier`] so downstream passes do not assume a
//! particular value slot, and `{*}` expansion does the same.
//! When the value is a `[expr {…}]` command substitution (or one
//! of the configured expr aliases such as `=`), the parsed
//! expression is attached to the [`Statement::Return`] so codegen
//! can emit the value directly.

use crate::lowering_hooks::{
    ArgTokenKind, LoweringCommand, extract_proved_expr_arg, has_expansion,
};
use tcl_binding::command_binding::ir::Statement;
use tcl_expr::expr::parser::parse_expr_for_profile_with_lexer_config;
use tcl_model::alias::CommandAliasMap;
use tcl_runtime_api::CommandBindingIdentity;

/// Lower `expr` to [`Statement::ExprEval`] when the call is the
/// single-arg form, or `None` to fall back to [`Statement::Call`].
#[must_use]
pub fn try_lower_expr(cmd: &LoweringCommand<'_>) -> Option<Statement> {
    if has_expansion(cmd) {
        return None;
    }
    if cmd.args.len() != 1 {
        return None;
    }
    if cmd.single_token_word.len() < 2 || !cmd.single_token_word[1] {
        return None;
    }
    // Only a *literal* single-token arg — a braced `{…}` or a bare word with no
    // backslash — is the expression itself (C's `TCL_TOKEN_SIMPLE_WORD`): an
    // escape is substituted before `expr` sees the word, so `expr \"a\"=={a}`
    // compares `"a"`. A lone substitution (`expr $e`, `expr [f]`) must be
    // substituted *then* re-evaluated as an expression (`expr $e` with
    // `e == "1+2"` is `3`, not `"1+2"`); inlining `parse_expr("$e")` would treat
    // the variable's *value* as the final result. Defer those to the runtime
    // `expr`, which does the second evaluation. (A braced `{$e}` correctly inlines:
    // there the expression really is the operand `$e`.)
    match cmd.arg_kinds.first() {
        Some(ArgTokenKind::Str) => {}
        Some(ArgTokenKind::Esc) if !cmd.args[0].contains('\\') => {}
        _ => return None,
    }
    let expr =
        parse_expr_for_profile_with_lexer_config(&cmd.args[0], cmd.dialect, cmd.lexer_config);
    // Anchor the expression text absolutely when the arg word's content is
    // a verbatim source slice (see `word_content_base`) so consumers can map
    // expression-AST leaf offsets to source operand spans.
    let expr_base = cmd.tokens.as_ref().and_then(|t| {
        tcl_binding::word_subst::word_content_base(
            *t.argv.get(1)?,
            t.single_token_word.get(1).copied().unwrap_or(false),
            &cmd.args[0],
        )
    });
    Some(Statement::ExprEval {
        span: cmd.span,
        // `try_lower_hook` replaces the provisional target with the
        // registry-resolved canonical implementation. Keeping the source
        // spelling here makes the hook independently well-formed for tests
        // and external callers.
        command_binding: CommandBindingIdentity::in_rooted_namespace(
            cmd.resolution_namespace,
            cmd.name,
            cmd.name,
        )
        .with_namespace_context(
            cmd.tokens
                .as_ref()
                .and_then(tcl_binding::registry_invocation::compiled_namespace_context),
        ),
        expr,
        expr_base,
    })
}

/// Lower `return ?value?` to [`Statement::Return`], and a `return` with
/// options as the registry decodes them
/// ([`tcl_registry::CommandRegistry::return_completion`]). One that
/// completes at its own level with `ok`, `error`, `break` or `continue`, or
/// whose options the release rejects, is left to the default call lowering
/// (`None`), whose call the CFG reads through the same decoding: a normal
/// completion runs on, an error raises and a `break` or `continue` leaves
/// the loop. One that leaves the procedure (`TCL_RETURN`), or whose
/// completion is not known, is the `return with options`
/// [`Statement::Barrier`], a procedure exit, as a `{*}`-expanded one is the
/// `return with expansion` barrier.
#[must_use]
pub fn try_lower_return(
    cmd: &LoweringCommand<'_>,
    aliases: &CommandAliasMap,
    registry: tcl_registry::facts::FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
) -> Option<Statement> {
    let barrier = |reason: &str| Statement::Barrier {
        span: cmd.span,
        reason: reason.into(),
        command: cmd.name.into(),
        canonical_command: None,
        args: cmd.args.to_vec(),
        tokens: cmd.tokens.clone(),
    };
    if has_expansion(cmd) {
        return Some(barrier("return with expansion"));
    }
    // While two words remain they are an option and its value; a last word
    // on its own is the result, whatever it starts with.
    if cmd.args.len() > 1 {
        use tcl_registry::completion::CompletionCode;
        use tcl_registry::value_transfer::completion::ReturnDecoding;
        let words = return_words(cmd);
        return match registry
            .return_completion(tcl_registry::InvocationArguments::structured(&words))
        {
            ReturnDecoding::Rejects => None,
            ReturnDecoding::Completes(returned)
                if returned.level == 0
                    && matches!(
                        returned.code,
                        CompletionCode::Ok
                            | CompletionCode::Error
                            | CompletionCode::Break
                            | CompletionCode::Continue
                    ) =>
            {
                None
            }
            ReturnDecoding::Completes(_) | ReturnDecoding::Unknown(_) => {
                Some(barrier("return with options"))
            }
        };
    }

    let value = cmd.args.first().cloned();
    let value_word = (cmd.args.len() == 1)
        .then(|| {
            cmd.tokens
                .as_ref()
                .and_then(|tokens| tokens.words().get(1))
                .cloned()
        })
        .flatten();
    let ReturnValueLowering {
        expr,
        expr_base,
        command_binding,
        braced,
    } = lower_return_value(cmd, aliases, registry, context);

    Some(Statement::Return {
        span: cmd.span,
        tokens: cmd.tokens.clone(),
        value,
        value_word,
        expr,
        expr_base,
        command_binding,
        braced,
    })
}

#[derive(Default)]
struct ReturnValueLowering {
    expr: Option<tcl_syntax::expr::ExprNode>,
    expr_base: Option<u32>,
    command_binding: Option<CommandBindingIdentity>,
    braced: bool,
}

fn lower_return_value(
    cmd: &LoweringCommand<'_>,
    aliases: &CommandAliasMap,
    registry: tcl_registry::facts::FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
) -> ReturnValueLowering {
    let mut expr = None;
    let mut expr_base = None;
    let mut command_binding = None;
    let mut braced = false;

    if !cmd.args.is_empty()
        && !cmd.arg_kinds.is_empty()
        && cmd.single_token_word.len() >= 2
        && cmd.single_token_word[1]
    {
        match cmd.arg_kinds[0] {
            ArgTokenKind::Str => braced = true,
            ArgTokenKind::Cmd => {
                let inner = cmd.args[0]
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .unwrap_or(&cmd.args[0]);
                if let Some((expr_cmd, canonical_cmd, expr_arg, relative_base)) =
                    extract_proved_expr_arg(
                        (cmd.tokens.as_ref(), 1),
                        inner,
                        aliases,
                        cmd.resolution_namespace,
                        registry,
                        context,
                        cmd.lexer_config,
                    )
                {
                    expr = Some(parse_expr_for_profile_with_lexer_config(
                        &expr_arg,
                        cmd.dialect,
                        cmd.lexer_config,
                    ));
                    expr_base = cmd.tokens.as_ref().and_then(|tokens| {
                        let base = tcl_binding::word_subst::word_content_base(
                            *tokens.argv.get(1)?,
                            tokens.single_token_word.get(1).copied().unwrap_or(false),
                            inner,
                        )?;
                        base.checked_add(relative_base?)
                    });
                    command_binding = Some(
                        CommandBindingIdentity::in_rooted_namespace(
                            cmd.resolution_namespace,
                            expr_cmd,
                            canonical_cmd,
                        )
                        .with_namespace_context(
                            cmd.tokens.as_ref().and_then(
                                tcl_binding::registry_invocation::compiled_namespace_context,
                            ),
                        ),
                    );
                }
            }
            ArgTokenKind::ExprSugar => {
                // JimTcl `$(…)`: `return $($a*2)` returns the expression's
                // value, as `return [expr {$a*2}]` does.
                if let Some(body) = cmd.args[0]
                    .strip_prefix("$(")
                    .and_then(|s| s.strip_suffix(')'))
                {
                    expr = Some(parse_expr_for_profile_with_lexer_config(
                        body,
                        cmd.dialect,
                        cmd.lexer_config,
                    ));
                    expr_base = cmd.tokens.as_ref().and_then(|tokens| {
                        let span = *tokens.argv.get(1)?;
                        let raw_len = span.end().checked_sub(span.start())?;
                        let body_len = u32::try_from(body.len()).ok()?;
                        (raw_len == body_len.checked_add(2)?).then(|| span.start() + 2)
                    });
                }
            }
            _ => {}
        }
    }

    ReturnValueLowering {
        expr,
        expr_base,
        command_binding,
        braced,
    }
}

/// The words of a `return` as the registry reads them: each word's own
/// tokens where the lowering has them, the hook view's literal test where it
/// does not, and a substitution's word is never its spelling.
fn return_words<'c>(cmd: &'c LoweringCommand<'_>) -> Vec<tcl_registry::InvocationWord<'c>> {
    if let Some(tokens) = &cmd.tokens
        && tokens.word_exprs.len() == cmd.args.len() + 1
    {
        return tokens
            .word_exprs
            .iter()
            .skip(1)
            .map(tcl_binding::registry_invocation::invocation_word)
            .collect();
    }
    cmd.args
        .iter()
        .enumerate()
        .map(|(at, text)| {
            if cmd.arg_is_static_literal(at) {
                tcl_registry::InvocationWord::Literal(text)
            } else {
                tcl_registry::InvocationWord::Dynamic
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_lexer::Span;

    // Unit-level coverage of the hook entry points

    fn make_cmd<'a>(
        name: &'a str,
        args: &'a [String],
        single: &'a [bool],
        kinds: &'a [ArgTokenKind],
        expand: Option<&'a [bool]>,
    ) -> LoweringCommand<'a> {
        LoweringCommand {
            span: Span::new(0, 8),
            name,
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
    fn unit_expr_single_braced_arg_returns_some() {
        let args = vec!["{1 + 2}".to_string()];
        let single = vec![true, true];
        let kinds = vec![ArgTokenKind::Str];
        let cmd = make_cmd("expr", &args, &single, &kinds, None);
        assert!(matches!(
            try_lower_expr(&cmd),
            Some(Statement::ExprEval { .. })
        ));
    }

    #[test]
    fn unit_expr_multiword_arg_returns_none() {
        let args = vec!["$a".to_string(), "+".to_string(), "$b".to_string()];
        let single = vec![true, true, true, true];
        let kinds = vec![ArgTokenKind::Var, ArgTokenKind::Esc, ArgTokenKind::Var];
        let cmd = make_cmd("expr", &args, &single, &kinds, None);
        assert!(try_lower_expr(&cmd).is_none());
    }

    #[test]
    fn unit_expr_expansion_returns_none() {
        let args = vec!["$args".to_string()];
        let single = vec![true, true];
        let kinds = vec![ArgTokenKind::Var];
        let expand = vec![false, true];
        let cmd = make_cmd("expr", &args, &single, &kinds, Some(&expand));
        assert!(try_lower_expr(&cmd).is_none());
    }
}
