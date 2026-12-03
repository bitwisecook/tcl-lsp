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

//! Per-command lowering specialisations.
//!
//! Each function takes a [`LoweringCommand`] (the parsed command context)
//! and returns `Some(Statement)` if the command is handled, or `None` to
//! fall through to the default [`Statement::Call`] path.
//!
//! The per-command logic lives in [`crate::lowering::hooks`] (one
//! file per command); this module retains the dispatcher, the
//! [`LoweringCommand`] context type, and the shared helpers
//! (`make_call`, `extract_single_expr_arg_with_config`, `parse_decimal_int`).

use tcl_lexer::{LexerConfig, Span};
use tcl_registry::facts::FactView;
use tcl_registry::hooks::LoweringHookId;
use tcl_runtime_api::CommandBindingIdentity;

use crate::alias::{CommandAliasMap, resolve_alias};
use crate::command_binding::ir::{CommandTokens, Statement};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::expr_parser::parse_expr_for_profile_with_lexer_config;

/// Parsed command context passed to lowering hooks.
pub struct LoweringCommand<'a> {
    /// Source span of the full command.
    pub span: Span,
    /// Command name (first word).
    pub name: &'a str,
    /// Rooted constructed namespace in which the command head resolves.
    pub resolution_namespace: &'a str,
    /// Arguments (words after the command name).
    pub args: &'a [String],
    /// Whether each word is a single token.
    pub single_token_word: &'a [bool],
    /// `{*}` expansion markers, if any word uses expansion.
    pub expand_word: Option<&'a [bool]>,
    /// Snapshot of parsed tokens for downstream passes.
    pub tokens: Option<CommandTokens>,
    /// Per-arg token kinds.
    /// Uses a simplified enum since we only check STR/ESC/CMD.
    pub arg_kinds: &'a [ArgTokenKind],
    /// The document's analysis dialect, or `None` for plain Tcl.
    ///
    /// Threaded into [`crate::expr_parser::parse_expr`] by the hooks that
    /// parse an expression (`expr`, `return [expr …]`, `set x [expr …]`), so
    /// an iRules word operator (`contains`, `starts_with`, …) parses as the
    /// operator it is rather than falling back to
    /// [`crate::expr_ast::ExprNode::Raw`] — which no downstream fold can
    /// evaluate.
    pub dialect: Option<&'static tcl_dialect::DialectProfile>,
    /// The exact lexer grammar used to segment this command and its nested
    /// command substitutions.
    pub lexer_config: LexerConfig,
}

/// A statement produced by a registry-described lowering hook together with
/// the exact command binding that made the specialisation valid.
///
/// The binding is returned by the same resolution that selected the hook. This
/// keeps lowering as the semantic owner of provenance: downstream IR/CFG and
/// codegen never need to reconstruct a command head from source text and risk
/// disagreeing with the registry context and alias selection used here.
#[doc(hidden)]
pub struct ResolvedLowering {
    pub(crate) statement: Statement,
    /// Exact registry binding when the hook replaced ordinary command
    /// dispatch with specialised IR. A hook may still return a `Call` or
    /// `Barrier` to preserve analysis metadata while deliberately leaving the
    /// command for codegen/runtime dispatch; those fallback shapes carry no
    /// lowering dependency here.
    pub(crate) binding: Option<CommandBindingIdentity>,
}

impl LoweringCommand<'_> {
    /// Whether **argument** `idx` (0-based) is a brace-quoted literal word.
    ///
    /// Braces suppress every substitution, so such a word's content is a
    /// *literal* variable name where the command's role says a name goes:
    /// `unset {$n}` destroys the variable called `$n`, not `n`.
    /// The de-braced `args` text cannot show that; the word's own token kind
    /// can — `arg_kinds` is arg-indexed, `single_token_word` word-indexed
    /// (index 0 is the command word).  Mirrors
    /// [`crate::command_binding::ir::CommandTokens::arg_is_braced_literal`] for the hook view.
    #[must_use]
    pub fn arg_is_braced_literal(&self, idx: usize) -> bool {
        self.arg_kinds.get(idx) == Some(&ArgTokenKind::Str)
            && self.single_token_word.get(idx + 1).copied().unwrap_or(true)
    }

    /// Whether **argument** `idx` (0-based) is a single substitution-free
    /// literal word — a `{braced}` (`Str`) or a plain bareword (`Esc`), the
    /// two shapes whose value is the text exactly as spelled.
    ///
    /// The hook-view sibling of the lowering's own `seg_word_is_static_literal`
    /// body gate: a word built from several tokens (`x$y`,
    /// `a($i)`, or — under a grammar with no `{*}` expansion — `{*}$n`) still
    /// reports a literal *representative* kind while its value is computed at
    /// run time, so the single-token flag is the half that carries the answer.
    ///
    /// Backslash escapes stay literal: `\$x` is one `Esc` token naming the
    /// variable `$x`, which no substitution produced.
    #[must_use]
    pub fn arg_is_static_literal(&self, idx: usize) -> bool {
        matches!(
            self.arg_kinds.get(idx),
            Some(ArgTokenKind::Str | ArgTokenKind::Esc)
        ) && self.single_token_word.get(idx + 1).copied().unwrap_or(true)
    }
}

/// Simplified token kind for hook arg inspection.
///
/// We only need to distinguish braced strings, plain words, and
/// command substitutions in lowering hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgTokenKind {
    /// Braced string `{...}`.
    Str,
    /// Plain word (bare text, possibly with backslash escapes).
    Esc,
    /// Command substitution `[...]`.
    Cmd,
    /// Variable reference `$...`.
    Var,
    /// `JimTcl`'s `$(…)` sugar. The segmenter spells the word `$(body)` and
    /// the body is an **expression**, not a script — `set x $($a*2)` is
    /// `set x [expr {$a*2}]` — so the hooks that lower a bracketed `expr`
    /// lower this the same way instead of leaving the word opaque.
    ExprSugar,
    /// Any other token type.
    Other,
}

/// Try to lower a command via a registry-described hook.
///
/// Resolves `cmd` against the registry, looks up the lowering hook
/// identifier on the matched [`tcl_registry::CommandSpec`] /
/// [`tcl_registry::SubCommand`], and dispatches to the per-hook
/// algorithm. Returns `Some(statement)` if a hook handled the
/// command; `None` to fall through to the default [`Statement::Call`] path.
#[must_use]
pub fn try_lower_hook(
    cmd: &LoweringCommand<'_>,
    aliases: &CommandAliasMap,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    safe_on_uninit: bool,
) -> Option<Statement> {
    try_lower_hook_with_binding(cmd, aliases, registry, context, safe_on_uninit)
        .map(|lowered| lowered.statement)
}

/// Try to lower a command and retain the exact registry binding consumed by
/// the hook selection.
///
/// [`try_lower_hook`] remains the public statement-only convenience API;
/// lowering proper uses this provenance-preserving form when constructing IR.
#[must_use]
pub(crate) fn try_lower_hook_with_binding(
    cmd: &LoweringCommand<'_>,
    aliases: &CommandAliasMap,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    safe_on_uninit: bool,
) -> Option<ResolvedLowering> {
    let arg_refs: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
    let resolved =
        tcl_registry::model::resolve_invocation_in_context(registry, context, cmd.name, &arg_refs)?;
    let hook = resolved.semantics.lowering_hook?;
    let statement = dispatch_lowering_hook(hook, cmd, aliases, registry, context, safe_on_uninit)?;
    let binding = CommandBindingIdentity::in_rooted_namespace(
        cmd.resolution_namespace,
        cmd.name,
        resolved.canonical_command,
    )
    .with_namespace_context(
        cmd.tokens
            .as_ref()
            .and_then(crate::registry_invocation::compiled_namespace_context),
    );
    Some(finish_hook_statement(statement, binding))
}

/// Lower source structure from its retained original grammar owner.
/// This path supplies analysis IR and grants no native opcode admission.
pub(crate) fn try_lower_logical_hook_with_binding(
    cmd: &LoweringCommand<'_>,
    selected: &crate::registry_invocation::SourceStructuredInvocation,
    aliases: &CommandAliasMap,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    safe_on_uninit: bool,
) -> Option<ResolvedLowering> {
    let statement = dispatch_lowering_hook(
        selected.lowering_hook()?,
        cmd,
        aliases,
        registry,
        context,
        safe_on_uninit,
    )?;
    let statement = attach_conditional_expression_topology(statement, cmd, registry);
    let binding = CommandBindingIdentity::in_rooted_namespace(
        cmd.resolution_namespace,
        cmd.name,
        selected.canonical_command(),
    )
    .with_namespace_context(
        cmd.tokens
            .as_ref()
            .and_then(crate::registry_invocation::compiled_namespace_context),
    );
    Some(finish_hook_statement(statement, binding))
}

/// Lower only the immutable attempted operand plan issued independently of
/// handler entry. Do not attach handler/body or expression-evaluation topology.
pub(crate) fn try_lower_operand_evaluation_update_with_binding(
    cmd: &LoweringCommand<'_>,
    selected: &crate::registry_invocation::OriginalOperandEvaluationUpdate,
    aliases: &CommandAliasMap,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    safe_on_uninit: bool,
) -> Option<ResolvedLowering> {
    let statement = dispatch_lowering_hook(
        selected.lowering_hook(),
        cmd,
        aliases,
        registry,
        context,
        safe_on_uninit,
    )?;
    if matches!(
        statement,
        Statement::Call { .. }
            | Statement::Barrier { .. }
            | Statement::AssignExpr { .. }
            | Statement::ExprEval { .. }
    ) {
        return None;
    }
    let tokens = cmd.tokens.as_ref()?;
    let name = crate::registry_invocation::static_command_word(
        tokens,
        cmd.lexer_config.escapes,
        tcl_syntax::word_rules::WordValueRules::from_config(&cmd.lexer_config),
    )?;
    let binding = CommandBindingIdentity::in_rooted_namespace(
        cmd.resolution_namespace,
        name,
        selected.descriptor_key().label(),
    )
    .with_namespace_context(crate::registry_invocation::compiled_namespace_context(
        tokens,
    ))
    .with_guard(crate::registry_invocation::command_binding_guard(tokens));
    Some(finish_hook_statement(statement, binding))
}

/// Attach checked original expression topology for analysis. Every original
/// command-binding site remains retained; this creates no executable admission.
fn attach_conditional_expression_topology(
    mut statement: Statement,
    cmd: &LoweringCommand<'_>,
    registry: FactView<'_>,
) -> Statement {
    let Some(tokens) = cmd.tokens.as_ref() else {
        return statement;
    };
    if let Statement::ExprEval {
        expr, expr_base, ..
    } = &mut statement
    {
        if let Some(evaluation) = tokens
            .source_binding()
            .and_then(|binding| binding.conditional_expression_evaluation(registry, tokens))
        {
            *expr = evaluation.tree().clone();
            *expr_base = Some(evaluation.source().base());
        }
        return statement;
    }
    let word = match &statement {
        Statement::Return { expr: None, .. } => 1,
        Statement::AssignValue { .. } => 2,
        _ => return statement,
    };
    let Some(evaluation) =
        original_nested_expression_topology(registry, tokens, word, cmd.lexer_config)
    else {
        return statement;
    };
    let expr = evaluation.tree().clone();
    let base = Some(evaluation.source().base());
    match statement {
        Statement::Return {
            ref mut expr,
            ref mut expr_base,
            ..
        } => {
            *expr = Some(evaluation.tree().clone());
            *expr_base = base;
            statement
        }
        Statement::AssignValue {
            span,
            name,
            name_braced,
            value,
            ..
        } => Statement::AssignExpr {
            span,
            name,
            name_braced,
            expr,
            expr_base: base,
            command_binding: None,
            fallback_value: value,
        },
        _ => statement,
    }
}

/// Select exactly one original command-substitution expression descriptor.
/// The retained nested source binding owns dispatch grammar and original frame.
fn original_nested_expression_topology(
    registry: FactView<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
    index: usize,
    config: LexerConfig,
) -> Option<crate::command_binding::SourceConditionalExpressionEvaluation> {
    let word = tokens.words().get(index)?;
    if !matches!(
        word,
        tcl_source::words::WordExpr::CommandSubstitution { .. }
    ) {
        return None;
    }
    let mut nested =
        crate::word_subst::nested_command_words(&word.legacy_text(), word.source(), config).ok()?;
    let offset = nested.argv.first()?.start();
    let binding = &tokens
        .nested_bindings()
        .iter()
        .find(|(site, _)| *site == offset)?
        .1;
    nested.facts.source_binding = Some(binding.clone());
    let expression = binding.conditional_expression_evaluation(registry, &nested)?;
    expression.semantic_lookup_closed().then_some(expression)
}

/// Lower an admitted native recipe without borrowing its normal-handler facts.
/// The caller must retain the recipe's operation guards and original replay.
#[must_use]
pub(crate) fn try_lower_admitted_hook_with_binding(
    cmd: &LoweringCommand<'_>,
    aliases: &CommandAliasMap,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    safe_on_uninit: bool,
) -> Option<ResolvedLowering> {
    let admitted = crate::registry_invocation::admitted_native_compiler_invocation(
        registry,
        None,
        cmd.tokens.as_ref()?,
    )?;
    let statement = dispatch_lowering_hook(
        admitted.lowering_hook()?,
        cmd,
        aliases,
        registry,
        context,
        safe_on_uninit,
    )?;
    let binding = CommandBindingIdentity::in_rooted_namespace(
        cmd.resolution_namespace,
        cmd.name,
        admitted.canonical_registration_name(),
    )
    .with_namespace_context(
        cmd.tokens
            .as_ref()
            .and_then(crate::registry_invocation::compiled_namespace_context),
    );
    Some(finish_hook_statement(statement, binding))
}

fn finish_hook_statement(
    mut statement: Statement,
    binding: CommandBindingIdentity,
) -> ResolvedLowering {
    if let Statement::ExprEval {
        command_binding, ..
    } = &mut statement
    {
        *command_binding = binding.clone();
    }
    let binding = (!matches!(
        statement,
        Statement::Call { .. } | Statement::Barrier { .. }
    ))
    .then_some(binding);
    ResolvedLowering { statement, binding }
}

/// Dispatch a typed [`LoweringHookId`] to its implementation.
///
/// Public so external dispatchers (tests, future LSP feature
/// providers, peephole experiments) can reuse the same per-hook
/// implementations without duplicating the table. Per-command
/// algorithms now live under [`crate::lowering::hooks`]; this
/// function is the single point that maps registry-typed hook IDs
/// to the implementation modules.
#[must_use]
pub fn dispatch_lowering_hook(
    hook: LoweringHookId,
    cmd: &LoweringCommand<'_>,
    aliases: &CommandAliasMap,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    safe_on_uninit: bool,
) -> Option<Statement> {
    // Typed stores retain a source name, rather than the evaluated name word.
    // A computed array index can itself retarget an alias, so retaining only
    // the array's spelling loses both evaluation order and physical identity.
    if matches!(
        hook,
        LoweringHookId::Set | LoweringHookId::Incr | LoweringHookId::AppendOrLappend
    ) && !cmd.tokens.as_ref().map_or_else(
        || cmd.arg_is_static_literal(0),
        |tokens| {
            tokens.words().get(1).is_some_and(|word| {
                matches!(
                    crate::registry_invocation::effective_invocation_word(
                        word,
                        cmd.lexer_config.escapes,
                        tcl_syntax::word_rules::WordValueRules::from_config(&cmd.lexer_config),
                    ),
                    crate::registry_invocation::EffectiveInvocationWord::Literal(_)
                )
            })
        },
    ) {
        return Some(make_call(cmd));
    }
    match hook {
        LoweringHookId::Expr => crate::lowering::hooks::control::try_lower_expr(cmd),
        LoweringHookId::Return => {
            crate::lowering::hooks::control::try_lower_return(cmd, aliases, registry, context)
        }
        LoweringHookId::Set => Some(lower_set(cmd, aliases, registry, context)),
        LoweringHookId::Incr => Some(crate::lowering::hooks::incr::try_lower_incr(
            cmd,
            safe_on_uninit,
        )),
        LoweringHookId::AppendOrLappend => lower_append_lappend(cmd, safe_on_uninit),
        LoweringHookId::Unset => Some(lower_unset(cmd)),
        LoweringHookId::Global => lower_global(cmd),
        LoweringHookId::Variable => Some(lower_variable(cmd)),
        LoweringHookId::Upvar => lower_upvar(cmd),
        // Structured-command hooks: the lowerer's per-command
        // methods (`lower_proc`, `lower_when`, `lower_if`,
        // `lower_switch`, `lower_for`, `lower_while`,
        // `lower_foreach`, `lower_catch`, `lower_try`, `lower_dict`,
        // `try_lower_eval_static`, `try_lower_uplevel_static`,
        // `lower_namespace_eval`) require `&mut self` to thread the
        // const-map / proc-depth / dead-code-depth / module state
        // through; the static dispatcher here can't call them.
        // Return `None` so `lower_command` dispatches to the
        // matching method directly.
        LoweringHookId::Proc
        | LoweringHookId::When
        | LoweringHookId::NamespaceEval
        | LoweringHookId::If
        | LoweringHookId::Switch
        | LoweringHookId::For
        | LoweringHookId::While
        | LoweringHookId::Foreach
        | LoweringHookId::Lmap
        | LoweringHookId::ForeachLine
        | LoweringHookId::Catch
        | LoweringHookId::Try
        | LoweringHookId::Dict
        | LoweringHookId::Eval
        | LoweringHookId::Uplevel
        | LoweringHookId::Apply
        | LoweringHookId::ArrayFor => None,
    }
}

/// Whether this command has `{*}` expansion on any argument.
///
/// `pub(crate)` so per-command hook modules under
/// [`crate::lowering::hooks`] can share the single canonical
/// expansion check rather than re-implementing it inline (which
/// would drift over time as the `LoweringCommand` shape evolves).
pub(crate) fn has_expansion(cmd: &LoweringCommand<'_>) -> bool {
    cmd.expand_word.is_some_and(|ew| ew.iter().any(|&e| e))
}

/// Absolute source offset of a word's *content* first byte, when the word is
/// a single token whose content `text` is a verbatim source slice — the base
/// that maps expression-AST leaf offsets (relative to the parsed text) back
/// to absolute source positions.
///
/// The lexer's inner-end span convention makes the opening-delimiter width
/// recoverable without a `content_offset`: `span_len - text_len` is `0` for a
/// bare word and `1` for a braced / quoted / bracketed one (whose span covers
/// the opener plus the content, ending exclusively at the closer).  Any other
/// difference means the text was reconstructed (`${x}` re-braced by the
/// segmenter, an empty `{}`, a multi-token word) and no verbatim mapping
/// exists, so the result is `None`.
pub(crate) fn word_content_base(span: Span, single: bool, text: &str) -> Option<u32> {
    if !single {
        return None;
    }
    let span_len = span.end().checked_sub(span.start())?;
    let text_len = u32::try_from(text.len()).ok()?;
    let delta = span_len.checked_sub(text_len)?;
    (delta <= 1).then(|| span.start() + delta)
}

// expr
//
// Moved to `crate::lowering::hooks::control::try_lower_expr`. The
// dispatcher above delegates the `"expr"` case to the per-hook
// module.

// return
//
// Moved to `crate::lowering::hooks::control::try_lower_return`. The
// dispatcher above delegates the `"return"` case to the per-hook
// module.

// set

// Set lowering handles its mutually exclusive specialised IR forms.
#[allow(clippy::too_many_lines)]
fn lower_set(
    cmd: &LoweringCommand<'_>,
    aliases: &CommandAliasMap,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
) -> Statement {
    if has_expansion(cmd) || cmd.args.len() != 2 {
        return make_call(cmd);
    }

    // The variable NAME must be a compile-time literal. A *substituted* name
    // (`set $x v`, `set [f] v`) is a dynamic store: folding it to a const/value
    // assignment would create a local named after the source text (e.g. `${x}`)
    // instead of storing through the runtime-resolved name. Fall back to the
    // general command path, which emits `STORE_STK` over the substituted name.
    if !matches!(
        cmd.arg_kinds.first(),
        Some(ArgTokenKind::Str | ArgTokenKind::Esc)
    ) {
        return make_call(cmd);
    }

    let name = &cmd.args[0];
    let value = &cmd.args[1];

    // The name word is a brace-string literal (`set {a($x)} v`) when its arg
    // token is `Str` and it is a single token. Braces suppress substitution, so
    // codegen must push an array-element key (`a($x)`) LITERALLY rather than
    // substitute it. Thread this through every assignment shape `set` lowers to.
    let name_braced = matches!(cmd.arg_kinds.first(), Some(ArgTokenKind::Str))
        && cmd.single_token_word.get(1).copied().unwrap_or(false);

    // A *compound* name word computes the name too, and the arg-kind check
    // above cannot see it: only the word's representative token is consulted,
    // so under a grammar with no `{*}` expansion (8.4, iRules) `set {*}$n 1`
    // reads as a `Str` word while its value is the literal `*` welded to
    // whatever `$n` holds. Every assignment shape below is a
    // *static* store — `AssignConst` / `AssignValue` / `AssignExpr` names are
    // static by contract and `dynamic_names::scan_statement` never inspects
    // them — so a computed name must stay a generic `Call`, the form
    // `scan_command` does inspect and which raises the dynamic-write barrier
    // the value-motion passes need.
    //
    // Only a word that really substitutes is examined, because
    // `names_a_dynamic_variable` reads text alone: `set \$x 1` is one literal
    // token naming the variable `$x`, and `set {$n} 1` names `$n`, neither of
    // which substitutes anything. Conversely a computed array *key*
    // (`set a($i) 1`) is not a computed name — the array is named statically
    // and codegen's `push_array_key` builds the key at run time — which is the
    // same line `names_a_dynamic_variable` already draws for `scan_command`.
    if !cmd.arg_is_static_literal(0) && crate::dynamic_names::names_a_dynamic_variable(name) {
        return make_call(cmd);
    }

    // Content span of the value word when it is a verbatim source slice —
    // the writable provenance for command-name-in-variable rename.
    let value_span = cmd.tokens.as_ref().and_then(|t| {
        let base = word_content_base(
            *t.argv.get(2)?,
            t.single_token_word.get(2).copied().unwrap_or(false),
            value,
        )?;
        Some(Span::new(base, base + u32::try_from(value.len()).ok()?))
    });

    // Check if value arg is a single token.
    if cmd.single_token_word.len() >= 3 && cmd.single_token_word[2] && cmd.arg_kinds.len() >= 2 {
        match cmd.arg_kinds[1] {
            ArgTokenKind::Str => {
                return Statement::AssignConst {
                    span: cmd.span,
                    name: name.clone(),
                    name_braced,
                    value: value.clone(),
                    value_span,
                };
            }
            ArgTokenKind::Esc => {
                // Only fold to the parsed decimal form when the
                // source spelling matches the canonical decimal
                // form **exactly** — including leading / trailing
                // whitespace.  ``set arg 0005`` must store
                // ``0005`` verbatim, and ``set x " 5"`` must store
                // ``" 5"`` verbatim — Tcl preserves the source
                // string repr; the value only shimmers to int 5
                // when used as an integer.  Folding eagerly here
                // would destroy the original spelling and break
                // ``puts $arg``, ``string length $arg``, and
                // ``expr "0005"`` which all care about it.
                // ``parse_decimal_int`` itself trims its input, so
                // comparing against ``value.trim()`` would still
                // accept leading-whitespace shapes.  Tighten to
                // ``value == int_val`` so any whitespace or sign
                // form different from the canonical produces no
                // fold.
                if let Some(int_val) = parse_decimal_int(value)
                    && value.as_str() == int_val
                {
                    return Statement::AssignConst {
                        span: cmd.span,
                        name: name.clone(),
                        name_braced,
                        value: int_val,
                        value_span,
                    };
                }
                let needs_backsubst = value.contains('\\');
                return Statement::AssignValue {
                    span: cmd.span,
                    name: name.clone(),
                    name_braced,
                    value: value.clone(),
                    value_needs_backsubst: needs_backsubst,
                    tokens: cmd.tokens.clone(),
                };
            }
            ArgTokenKind::Cmd => {
                if let Some(stmt) = set_expr_from_command_value(
                    cmd,
                    aliases,
                    registry,
                    context,
                    value,
                    name,
                    name_braced,
                ) {
                    return stmt;
                }
            }
            ArgTokenKind::ExprSugar => {
                // JimTcl `$(…)`: the body is an expression, so this is the
                // `AssignExpr` a `[expr {…}]` value produces — dataflow,
                // taint and typing then see the operands instead of an
                // opaque word. The body is anchored absolutely when the
                // value word is a single verbatim token: the lexer's span
                // for the sugar covers the `$(` opener plus the body and
                // ends before the closer, so the body starts two bytes in.
                if let Some(body) = value.strip_prefix("$(").and_then(|s| s.strip_suffix(')')) {
                    let expr = parse_expr_for_profile_with_lexer_config(
                        body,
                        cmd.dialect,
                        cmd.lexer_config,
                    );
                    let expr_base = cmd.tokens.as_ref().and_then(|t| {
                        let span = *t.argv.get(2)?;
                        if !t.single_token_word.get(2).copied().unwrap_or(false) {
                            return None;
                        }
                        let span_len = span.end().checked_sub(span.start())?;
                        let body_len = u32::try_from(body.len()).ok()?;
                        (span_len == body_len.checked_add(2)?).then(|| span.start() + 2)
                    });
                    return Statement::AssignExpr {
                        span: cmd.span,
                        name: name.clone(),
                        name_braced,
                        expr,
                        command_binding: None,
                        fallback_value: value.clone(),
                        expr_base,
                    };
                }
            }
            _ => {}
        }
    }

    Statement::AssignValue {
        span: cmd.span,
        name: name.clone(),
        name_braced,
        value: value.clone(),
        value_needs_backsubst: false,
        tokens: cmd.tokens.clone(),
    }
}

/// The `AssignExpr` a `set x [expr {…}]` value word lowers to, or `None` when
/// the bracketed word is not a single-argument `expr` (or an alias of one).
///
/// Extracted from [`lower_set`]'s `Cmd` arm so that walker stays inside the
/// per-function line budget; the logic is unchanged.
fn set_expr_from_command_value(
    cmd: &LoweringCommand<'_>,
    aliases: &CommandAliasMap,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    value: &str,
    name: &str,
    name_braced: bool,
) -> Option<Statement> {
    // The segmenter wraps CMD tokens as [text]; strip the brackets so
    // `extract_single_expr_arg_with_config` sees "expr {arg}".
    let inner = value
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(value);
    let (expr_cmd, canonical_cmd, expr_arg, rel_base) = extract_proved_expr_arg(
        (cmd.tokens.as_ref(), 2),
        inner,
        aliases,
        cmd.resolution_namespace,
        registry,
        context,
        cmd.lexer_config,
    )?;
    let expr = parse_expr_for_profile_with_lexer_config(&expr_arg, cmd.dialect, cmd.lexer_config);
    // Anchor the expression text absolutely when both the `[...]` value
    // word's content and the expr word within it are verbatim slices:
    // absolute = the bracketed word's content start + the expr word's
    // offset in it.
    let inner_base = cmd.tokens.as_ref().and_then(|t| {
        word_content_base(
            *t.argv.get(2)?,
            t.single_token_word.get(2).copied().unwrap_or(false),
            inner,
        )
    });
    let expr_base = match (inner_base, rel_base) {
        (Some(b), Some(r)) => Some(b + r),
        _ => None,
    };
    Some(Statement::AssignExpr {
        span: cmd.span,
        name: name.to_owned(),
        name_braced,
        expr,
        command_binding: Some(
            CommandBindingIdentity::in_rooted_namespace(
                cmd.resolution_namespace,
                expr_cmd,
                canonical_cmd,
            )
            .with_namespace_context(
                cmd.tokens
                    .as_ref()
                    .and_then(crate::registry_invocation::compiled_namespace_context),
            ),
        ),
        fallback_value: value.to_owned(),
        expr_base,
    })
}

// incr
//
// Moved to `crate::lowering::hooks::incr::try_lower_incr`. The
// dispatcher above delegates the `"incr"` case to the per-hook
// module.

// append / lappend

fn lower_append_lappend(cmd: &LoweringCommand<'_>, safe_on_uninit: bool) -> Option<Statement> {
    if cmd.args.is_empty() {
        return None;
    }
    // Record a concrete def of the target only when the variable NAME is a
    // compile-time literal and no `{*}` expansion shifts the argv — the same
    // gate `set`/`incr` apply. `append {*}$args` makes `args[0]` the *expanded
    // list being read*, not a write target; `append $x foo` writes through a
    // substituted name whose source text is not the variable. Recording
    // `defs=[normalise(args[0])]` in either case fabricates a def of the wrong
    // variable. Leaving `defs` empty keeps the write out of
    // SSA/def-use as a concrete name — the registry's arg-role / side-effect
    // model still resolves it, and `resolve_place` yields Unknown, matching
    // `incr $x`.
    let name_is_literal = !has_expansion(cmd)
        && matches!(
            cmd.arg_kinds.first(),
            Some(ArgTokenKind::Str | ArgTokenKind::Esc)
        );
    let defs = if name_is_literal {
        vec![
            crate::naming::normalise_var_name_braced(&cmd.args[0], cmd.arg_is_braced_literal(0))
                .to_owned(),
        ]
    } else {
        vec![]
    };
    Some(Statement::Call {
        span: cmd.span,
        command: cmd.name.into(),
        canonical_command: None,
        args: cmd.args.to_vec(),
        defs,
        reads: vec![],
        reads_own_defs: true,
        safe_on_uninit,
        tokens: cmd.tokens.clone(),
        foreach_groups: None,
    })
}

// unset

fn lower_unset(cmd: &LoweringCommand<'_>) -> Statement {
    let mut i = 0;
    let mut nocomplain = false;
    // `unset` recognises only `-nocomplain` (skippable, repeatable) and `--`
    // (terminator).  Any other leading word — including a variable literally
    // named `-foo` (`unset -foo bar`) — ends option parsing and is a destroyed
    // variable, matching tclsh 8.6/9.0.
    while i < cmd.args.len() {
        match cmd.args[i].as_str() {
            "-nocomplain" => {
                nocomplain = true;
                i += 1;
            }
            "--" => {
                i += 1;
                break;
            }
            _ => break,
        }
    }
    let var_names: Vec<String> = cmd.args[i..]
        .iter()
        .enumerate()
        .map(|(k, a)| {
            crate::naming::normalise_var_name_braced(a, cmd.arg_is_braced_literal(i + k)).to_owned()
        })
        .collect();
    Statement::Call {
        span: cmd.span,
        command: cmd.name.into(),
        canonical_command: None,
        args: cmd.args.to_vec(),
        defs: var_names,
        reads: vec![],
        reads_own_defs: !nocomplain,
        safe_on_uninit: false,
        tokens: cmd.tokens.clone(),
        foreach_groups: None,
    }
}

// global

fn lower_global(cmd: &LoweringCommand<'_>) -> Option<Statement> {
    if cmd.args.is_empty() {
        return None;
    }
    let var_names: Vec<String> = cmd
        .args
        .iter()
        .enumerate()
        .map(|(i, a)| {
            crate::naming::normalise_var_name_braced(a, cmd.arg_is_braced_literal(i)).to_owned()
        })
        .collect();
    Some(Statement::Call {
        span: cmd.span,
        command: cmd.name.into(),
        canonical_command: None,
        args: cmd.args.to_vec(),
        defs: var_names,
        reads: vec![],
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: cmd.tokens.clone(),
        foreach_groups: None,
    })
}

// variable

fn lower_variable(cmd: &LoweringCommand<'_>) -> Statement {
    let var_names: Vec<String> = cmd
        .args
        .iter()
        .enumerate()
        .step_by(2)
        .map(|(i, a)| {
            crate::naming::normalise_var_name_braced(a, cmd.arg_is_braced_literal(i)).to_owned()
        })
        .collect();
    Statement::Call {
        span: cmd.span,
        command: cmd.name.into(),
        canonical_command: None,
        args: cmd.args.to_vec(),
        defs: var_names,
        reads: vec![],
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: cmd.tokens.clone(),
        foreach_groups: None,
    }
}

// upvar

fn lower_upvar(cmd: &LoweringCommand<'_>) -> Option<Statement> {
    use tcl_native_model::InvocationDialect;
    use tcl_registry::{InvocationArguments, InvocationWord};

    let rules = tcl_syntax::word_rules::WordValueRules::from_config(&cmd.lexer_config);
    let values: Vec<_> = cmd.tokens.as_ref().map_or_else(
        || {
            cmd.args
                .iter()
                .enumerate()
                .map(|(index, argument)| {
                    if cmd.arg_is_static_literal(index) {
                        crate::registry_invocation::EffectiveInvocationWord::Literal(
                            argument.clone(),
                        )
                    } else {
                        crate::registry_invocation::EffectiveInvocationWord::Dynamic
                    }
                })
                .collect()
        },
        |tokens| {
            tokens
                .words()
                .iter()
                .skip(1)
                .map(|word| {
                    crate::registry_invocation::effective_invocation_word(
                        word,
                        cmd.lexer_config.escapes,
                        rules,
                    )
                })
                .collect()
        },
    );
    let words: Vec<InvocationWord<'_>> = values
        .iter()
        .map(crate::registry_invocation::EffectiveInvocationWord::as_registry_word)
        .collect();
    let dialect = cmd
        .tokens
        .as_ref()
        .and_then(|tokens| tokens.source_binding())
        .and_then(|binding| binding.variable_context.invocation_dialect)
        .or_else(|| cmd.dialect.map(InvocationDialect::of_profile));
    let mut arguments = InvocationArguments::Structured(&words);
    if let Some(dialect) = dialect {
        arguments = arguments.with_dialect(dialect);
    }
    if tcl_registry::FrameEffectSpec::UPVAR.resolve_arguments(arguments)
        == tcl_registry::frame_effect::FrameArgumentResolution::Invalid
    {
        return None;
    }
    // A link can name an undefined source cell. It registers a binding, not
    // a value definition; selected alias transitions own that distinction.
    Some(make_call(cmd))
}

// Helpers

/// Build a generic `Statement::Call` from a lowering command.
///
/// Shared with the per-command hook modules under
/// [`crate::lowering::hooks`] so every fallback site produces the
/// same `Call` shape and stays in sync if `Statement::Call` grows
/// new fields.
pub(crate) fn make_call(cmd: &LoweringCommand<'_>) -> Statement {
    Statement::Call {
        span: cmd.span,
        command: cmd.name.into(),
        canonical_command: None,
        args: cmd.args.to_vec(),
        defs: vec![],
        reads: vec![],
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: cmd.tokens.clone(),
        foreach_groups: None,
    }
}

/// Config-aware form of [`extract_single_expr_arg`], used by production
/// lowering so nested command boundaries match the document dialect. The
/// explicit [`LexerConfig`] keeps `JimTcl` expression sugar, iRules word joins,
/// and release-sensitive expansion rules on the same resolved profile as the
/// outer command.
/// Extract a nested expression only after consulting its retained dispatch
/// proof. Compatibility snapshots without any source query retain the legacy
/// entry; queried snapshots require the exact nested command identity.
#[doc(hidden)]
#[must_use]
pub fn extract_proved_expr_arg(
    source_word: (Option<&crate::command_binding::ir::CommandTokens>, usize),
    text: &str,
    aliases: &CommandAliasMap,
    resolution_namespace: &str,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    config: LexerConfig,
) -> Option<(String, String, String, Option<u32>)> {
    let (tokens, word_index) = source_word;
    let proved = if let Some(tokens) = tokens.filter(|tokens| tokens.facts.source_binding.is_some())
    {
        let word = tokens.words().get(word_index)?;
        let nested =
            crate::word_subst::nested_command_words(&word.legacy_text(), word.source(), config)
                .ok()?;
        let offset = nested.argv.first()?.start();
        let binding = tokens
            .nested_bindings()
            .iter()
            .find(|(site, _)| *site == offset)?
            .1
            .proved_handler_target()?;
        if !binding.registry_backed || !binding.prepended.is_empty() {
            return None;
        }
        Some(binding.command.as_str())
    } else {
        None
    };
    extract_single_expr_arg_with_binding(
        text,
        aliases,
        resolution_namespace,
        registry,
        context,
        config,
        proved,
    )
}

pub(crate) fn extract_single_expr_arg_with_config(
    text: &str,
    aliases: &CommandAliasMap,
    resolution_namespace: &str,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    config: LexerConfig,
) -> Option<(String, String, String, Option<u32>)> {
    extract_single_expr_arg_with_binding(
        text,
        aliases,
        resolution_namespace,
        registry,
        context,
        config,
        None,
    )
}

fn extract_single_expr_arg_with_binding(
    text: &str,
    aliases: &CommandAliasMap,
    resolution_namespace: &str,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    config: LexerConfig,
    proved_command: Option<&str>,
) -> Option<(String, String, String, Option<u32>)> {
    use tcl_lexer::{Lexer, SourceMap, TokenType};

    if !tcl_source::segment::has_exactly_one_command_with_config(text, config) {
        return None;
    }
    let sm = SourceMap::new(text);
    let lexer = Lexer::with_config(text, config);
    let Ok(tokens) = lexer.tokenise_all() else {
        return None;
    };

    let mut words = Vec::new();
    let mut single = Vec::new();
    // Representative (first) token span per word, for content anchoring.
    let mut word_spans: Vec<Span> = Vec::new();
    // Whether each word is built only from *literal* tokens (`Esc`/`Str`). A
    // `Var`/`Cmd` token has its sigil/brackets stripped in `token_text`, so the
    // reconstructed word would lose them (`$e` → `e`); such an arg also needs the
    // second round of evaluation the runtime `expr` performs, so it must not fuse.
    // A backslash sequence is a substitution too: C compiles only a word of one
    // text component as the expression (`TclCompileExprWords`), and evaluates
    // `expr 1\u002b2` by its value `1+2`.
    let mut literal = Vec::new();
    let mut braced = Vec::new();
    let mut prev_is_sep = true;
    for tok in &tokens {
        match tok.kind {
            TokenType::Sep | TokenType::Eol | TokenType::Eof | TokenType::Comment => {
                prev_is_sep = true;
            }
            _ => {
                let t = sm.token_text(*tok);
                let is_lit =
                    tok.kind == TokenType::Str || (tok.kind == TokenType::Esc && !t.contains('\\'));
                if prev_is_sep {
                    words.push(t.to_owned());
                    single.push(true);
                    literal.push(is_lit);
                    braced.push(tok.kind == TokenType::Str);
                    word_spans.push(tok.span);
                } else if let Some(last) = words.last_mut() {
                    last.push_str(t);
                    if let Some(s) = single.last_mut() {
                        *s = false;
                    }
                    if let Some(l) = literal.last_mut() {
                        *l = *l && is_lit;
                    }
                } else {
                    words.push(t.to_owned());
                    single.push(true);
                    literal.push(is_lit);
                    braced.push(tok.kind == TokenType::Str);
                    word_spans.push(tok.span);
                }
                prev_is_sep = false;
            }
        }
    }

    if words.len() != 2 {
        return None;
    }
    // The head itself must be one literal token. `SourceMap::token_text`
    // deliberately returns a substitution's payload (`$expr` -> `expr`,
    // `[pick]` -> `pick`), which is useful while reconstructing ordinary word
    // values but is not proof of a command binding. Fusing such a computed
    // head would turn runtime dispatch into the registry command whose name
    // merely happened to appear inside the substitution.
    if !single[0] || !literal[0] {
        return None;
    }
    let cmd_word = &words[0];
    let resolved_name = if let Some(command) = proved_command {
        command.to_owned()
    } else {
        match resolve_alias(cmd_word, aliases, resolution_namespace) {
            Some((target, prepended)) if prepended.is_empty() => target,
            Some(_) => return None,
            None => cmd_word.clone(),
        }
    };
    let arg_refs = [words[1].as_str()];
    let resolved = tcl_registry::model::resolve_invocation_in_context(
        registry,
        context,
        &resolved_name,
        &arg_refs,
    )?;
    if resolved.semantics.lowering_hook != Some(LoweringHookId::Expr) {
        return None;
    }
    if !single[1] {
        return None;
    }
    // A braced `{$e}` (a `Str` token) keeps its `$` and is a real expression
    // operand, so it fuses; a bare `$e`/`[f]` must defer to the runtime `expr`,
    // as must a bare word whose backslashes are substituted before `expr` sees
    // it (`\"a\"` is `"a"`).
    if !literal[1] || (!braced[1] && words[1].contains('\\')) {
        return None;
    }
    let base = word_content_base(word_spans[1], single[1], &words[1]);
    Some((
        cmd_word.clone(),
        resolved.canonical_command.to_owned(),
        words[1].clone(),
        base,
    ))
}

/// Validate text as a decimal integer, returning the source text if valid.
///
/// Rejects non-digit content, hex/octal prefixes, and leading zeros
/// (except for `0` itself). Returns the trimmed source text unchanged
/// to preserve the original representation for `AssignConst`.
fn parse_decimal_int(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let digits = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Reject leading zeros (007 is not a plain decimal integer in Tcl).
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    Some(trimmed.to_owned())
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn parse_decimal_int_simple() {
        assert_eq!(parse_decimal_int("42"), Some("42".into()));
        assert_eq!(parse_decimal_int("-7"), Some("-7".into()));
        assert_eq!(parse_decimal_int("+3"), Some("+3".into())); // preserves source
        assert_eq!(parse_decimal_int("0"), Some("0".into()));
    }

    #[test]
    fn parse_decimal_int_invalid() {
        assert_eq!(parse_decimal_int("abc"), None);
        assert_eq!(parse_decimal_int("3.14"), None);
        assert_eq!(parse_decimal_int(""), None);
        assert_eq!(parse_decimal_int("0x1f"), None);
        assert_eq!(parse_decimal_int("007"), None); // leading zeros rejected
    }

    #[test]
    fn lower_upvar_with_level() {
        let args = vec!["1".to_string(), "other".to_string(), "local".to_string()];
        let single = vec![true, true, true, true];
        let kinds = vec![ArgTokenKind::Esc, ArgTokenKind::Esc, ArgTokenKind::Esc];
        let cmd = LoweringCommand {
            span: Span::new(0, 20),
            name: "upvar",
            resolution_namespace: "::",
            args: &args,
            single_token_word: &single,
            expand_word: None,
            tokens: None,
            arg_kinds: &kinds,
            dialect: None,
            lexer_config: LexerConfig::default(),
        };
        let result = lower_upvar(&cmd);
        assert!(result.is_some());
        if let Some(Statement::Call { defs, .. }) = result {
            assert!(
                defs.is_empty(),
                "an alias declaration does not write a value"
            );
        }
    }

    #[test]
    fn upvar_lowering_uses_the_selected_frame_grammar() {
        let args = vec!["0".to_owned(), "local".to_owned()];
        let kinds = vec![ArgTokenKind::Esc; 2];
        for version in tcl_dialect::TclVersion::ALL {
            let cmd = LoweringCommand {
                span: Span::new(0, 13),
                name: "upvar",
                resolution_namespace: "::",
                args: &args,
                single_token_word: &[true; 3],
                expand_word: None,
                tokens: None,
                arg_kinds: &kinds,
                dialect: tcl_dialect::DialectProfile::find(version.dialect_profile_name()),
                lexer_config: LexerConfig::for_dialect(version.dialect_profile_name()),
            };
            let selected = lower_upvar(&cmd);
            assert_eq!(
                selected.is_some(),
                version >= tcl_dialect::TclVersion::V8_6,
                "{version:?}: pre-8.6 consumes the selector, leaving an invalid pair"
            );
            if let Some(Statement::Call { defs, .. }) = selected {
                assert_eq!(defs, [] as [std::string::String; 0]);
            }
        }
    }
}
