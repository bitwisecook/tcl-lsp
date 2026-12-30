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

//! Control-flow diagram extraction — walk the lowered IR and build the
//! `{events, procedures}` flow tree used to render iRule diagrams.
//!
//! This is the shared, consumer-agnostic home for the diagram shape. The
//! `tcl diagram` CLI verb, the LSP server, `tcl-mcp` and the BIG-IP report
//! (through its `PyO3` facade) all build the *same* tree from this one
//! implementation. Callers supply the actual [`CommandRegistry`] and source
//! profile. Original declaration allocations and typed event descriptors select
//! source cards; labels supply no lookup, event or completion authority.

use std::collections::HashMap;

use serde_json::{Map, Value, json};
use tcl_binding::command_binding::ir::{
    CommandTokens, HandlerMatch, Module, Procedure, Script, Statement, SwitchArm, TryHandler,
};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::effective_command_arguments;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_expr::ast::{ExprNode, render_expr};
use tcl_registry::CommandRegistry;
use tcl_registry::InvocationArguments;
use tcl_registry::events::EventRegistry;
use tcl_registry::registry::{
    ExactInvocationCompletion, InvocationCompletion, InvocationCompletionKnowledge,
};
use tcl_unit::api::CompilationUnit;

const MAX_DEPTH: usize = 8;
const MAX_EVENTS: usize = 12;
const MAX_ARG_LEN: usize = 60;

/// The semantic context shared by every recursive diagram projection walk.
///
/// Original procedure declarations and call allocations come from the shared
/// source graph owner and the actual Module issuer. Printed names are labels.
#[derive(Clone, Copy)]
struct DiagramContext<'a> {
    module: &'a Module,
    registry: &'a CommandRegistry,
    source: &'a str,
    analysis: &'a AnalysisResult,
    availability: &'a tcl_registry::model::ContextRegistry,
    /// Whether the walked body is an iRules `proc`. Other events may run before
    /// it, so a call there that no proof reaches goes by its written name.
    by_name: bool,
}

impl<'a> DiagramContext<'a> {
    /// Borrow current source metadata, including independently selected
    /// availability. Missing input cannot reopen catalogue compatibility.
    fn metadata_context(
        &self,
    ) -> Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>> {
        let (_, config) = tcl_binding::command_binding::body_report::current_analysis(
            self.source,
            self.analysis,
        )?;
        let input = self.analysis.resolved_input.as_ref()?;
        if input.borrowed_context_registry().context() != self.availability.context() {
            return None;
        }
        tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
            self.registry.facts(),
            input,
            config,
            Some(input.unit_profile()),
        )
    }
}

/// A statically-known Tcl completion carried by the diagram JSON contract.
///
/// This is deliberately smaller than Tcl's complete result/options triple:
/// diagrams only need to know whether a path can continue after a `try`'s
/// `finally` body.  `normal` is omitted from the JSON for compatibility;
/// every other value is emitted as a node's `completion` field.  Unknown
/// invocations stay normal in this structural projection rather than being
/// guessed to be an error or an exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiagramCompletion {
    Normal,
    Error,
    Return,
    Break,
    Continue,
    Dynamic,
    DynamicReturnOrError,
    ExitOrError,
    ExactCustom(i32),
    ProcessExit,
    Terminal,
}

impl DiagramCompletion {
    const fn as_str(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Error => Some("error"),
            Self::Return => Some("return"),
            Self::Break => Some("break"),
            Self::Continue => Some("continue"),
            Self::Dynamic => Some("dynamic"),
            Self::DynamicReturnOrError => Some("dynamic_return_or_error"),
            Self::ExitOrError => Some("exit_or_error"),
            Self::ExactCustom(_) => Some("custom"),
            Self::ProcessExit => Some("process_exit"),
            Self::Terminal => Some("terminal"),
        }
    }
}

/// The exact registry completion for a concrete command, if one is known.
///
/// Keep this at the IR → diagram boundary.  Rendering must not infer that a
/// command called `error`, `return`, or `break` has a particular effect: an
/// the retained source invocation and Registry metadata own completion.
fn command_completion(
    command: &str,
    args: &[String],
    tokens: Option<&CommandTokens>,
    context: &DiagramContext<'_>,
) -> DiagramCompletion {
    let registry = context.registry;
    if !context.by_name && !context.analysis.allows_lexical_declaration_advice() {
        let Some(tokens) = tokens else {
            return DiagramCompletion::Normal;
        };
        let Some(metadata) = context.metadata_context() else {
            return DiagramCompletion::Normal;
        };
        let Some(selected) =
            tcl_binding::registry_invocation::resolved_tokens_invocation_with_metadata_context(
                registry.facts(),
                Some(metadata),
                tokens,
            )
        else {
            return DiagramCompletion::Normal;
        };
        let Some(realm) = tokens
            .source_binding()
            .and_then(tcl_binding::command_binding::SourceInvocationBinding::invocation_realm)
        else {
            return DiagramCompletion::Normal;
        };
        let Some((knowledge, coarse)) =
            selected.with_metadata_schema(registry.facts(), metadata, realm, |_| {
                let query = Some(metadata.context().authoring_query().with_realm(realm));
                Some(selected.with_argument_words(|words| {
                    (
                        registry.invocation_completion_knowledge(
                            &selected.facts.canonical_command,
                            words.arguments(),
                            query,
                        ),
                        registry.invocation_completion_words(
                            &selected.facts.canonical_command,
                            words.arguments(),
                            query,
                        ),
                    )
                }))
            })
        else {
            return DiagramCompletion::Normal;
        };
        return completion_from_metadata(knowledge, coarse);
    }
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let effective = tokens.map(|tokens| {
        effective_command_arguments(
            tokens,
            tcl_dialect::EscapeSyntax::of_dialect_name(
                registry.profile().map(|profile| profile.name),
            ),
            tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile()),
        )
    });
    let knowledge = if let Some(effective) = effective.as_ref() {
        let words: Vec<_> = effective
            .iter()
            .map(|word| word.as_registry_word())
            .collect();
        registry.invocation_completion_knowledge(
            command,
            InvocationArguments::structured(&words),
            None,
        )
    } else {
        registry
            .exact_invocation_completion(command, &arg_refs, None)
            .map(InvocationCompletionKnowledge::Exact)
    };
    completion_from_metadata(
        knowledge,
        registry.invocation_completion(command, &arg_refs, None),
    )
}

fn completion_from_metadata(
    knowledge: Option<InvocationCompletionKnowledge>,
    coarse: InvocationCompletion,
) -> DiagramCompletion {
    if let Some(InvocationCompletionKnowledge::Exact(completion)) = knowledge {
        return match completion {
            ExactInvocationCompletion::Tcl(tcl_registry::CompletionCode::Ok) => {
                DiagramCompletion::Normal
            }
            ExactInvocationCompletion::Tcl(tcl_registry::CompletionCode::Error) => {
                DiagramCompletion::Error
            }
            ExactInvocationCompletion::Tcl(tcl_registry::CompletionCode::Return) => {
                DiagramCompletion::Return
            }
            ExactInvocationCompletion::Tcl(tcl_registry::CompletionCode::Break) => {
                DiagramCompletion::Break
            }
            ExactInvocationCompletion::Tcl(tcl_registry::CompletionCode::Continue) => {
                DiagramCompletion::Continue
            }
            ExactInvocationCompletion::Tcl(tcl_registry::CompletionCode::Other(code)) => {
                DiagramCompletion::ExactCustom(code)
            }
            ExactInvocationCompletion::ProcessExit => DiagramCompletion::ProcessExit,
        };
    }
    if let Some(knowledge) = knowledge {
        return match knowledge {
            InvocationCompletionKnowledge::Exact(_) => unreachable!("handled above"),
            InvocationCompletionKnowledge::DynamicReturnOrError => {
                DiagramCompletion::DynamicReturnOrError
            }
            InvocationCompletionKnowledge::ExitOrError => DiagramCompletion::ExitOrError,
            InvocationCompletionKnowledge::Dynamic
            | InvocationCompletionKnowledge::CatchableExitOrError => DiagramCompletion::Dynamic,
        };
    }
    match coarse {
        InvocationCompletion::ReturnsResult(_) => DiagramCompletion::Return,
        InvocationCompletion::Terminates => DiagramCompletion::Terminal,
        // Dynamic completion options are not enough evidence to draw a
        // terminal path.  Leave such calls as ordinary structural actions.
        InvocationCompletion::FallsThrough | InvocationCompletion::Unknown => {
            DiagramCompletion::Normal
        }
    }
}

/// Truncate to `limit` characters with a trailing `...`
/// (slices by code point, so this counts/takes `char`s).
fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let head: String = text.chars().take(limit.saturating_sub(3)).collect();
    format!("{head}...")
}

/// Replace `token` with `repl` wherever it is bounded by whitespace on both
/// sides — the consume-free equivalent of a regex substitution that matches the
/// token between whitespace lookarounds (the `regex` crate has no lookbehind, so
/// the surrounding whitespace is asserted by hand and left in place). Scans
/// left-to-right, non-overlapping.
fn replace_ws_bounded(text: &str, token: &str, repl: &str) -> String {
    let bytes = text.as_bytes();
    let tok = token.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let prev_ws = i > 0 && bytes[i - 1].is_ascii_whitespace();
        let matches_tok = bytes[i..].starts_with(tok);
        let next_ws = matches_tok
            && i + tok.len() < bytes.len()
            && bytes[i + tok.len()].is_ascii_whitespace();
        if matches_tok && prev_ws && next_ws {
            out.push_str(repl);
            i += tok.len();
        } else {
            // Preserve UTF-8 by copying whole chars.
            let ch = text[i..].chars().next().expect("char boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Replace a prefix logical `!` (at start or after whitespace, not `!=`) with
/// `not ` — equivalent to a regex substitution that rewrites a `!` at the start
/// or after whitespace (but not before `=`). The captured preceding whitespace is
/// preserved (re-emitted), so this is equivalent to an in-place token rewrite
/// keyed on the original surrounding characters.
fn replace_prefix_not(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'!' {
            let at_start_or_ws = i == 0 || bytes[i - 1].is_ascii_whitespace();
            let not_eq = i + 1 >= bytes.len() || bytes[i + 1] != b'=';
            if at_start_or_ws && not_eq {
                out.push_str("not ");
                i += 1;
                continue;
            }
        }
        let ch = text[i..].chars().next().expect("char boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Replace symbolic logical operators with words for Mermaid compatibility:
/// `&&` → `and`, `||` → `or` (both
/// whitespace-bounded), prefix `!` → `not `.
fn diagram_safe_operators(text: &str) -> String {
    let text = replace_ws_bounded(text, "&&", "and");
    let text = replace_ws_bounded(&text, "||", "or");
    replace_prefix_not(&text)
}

/// `_condition_text`: rendered expression text, truncated to 80 and
/// Mermaid-safe.
fn condition_text(node: &ExprNode) -> String {
    diagram_safe_operators(&truncate(&render_expr(node), 80))
}

/// An assignment worth showing captures a command substitution.
fn is_notable_assign(value: &str) -> bool {
    value.contains('[')
}

/// Build an `action` flow node (shared by `Statement::Call` /
/// `Statement::Barrier`). Mirrors the label / args construction in both
/// `walk_statement` action branches.
fn action_node(display: &str, args: &[String]) -> Value {
    let arg_strs: Vec<String> = args
        .iter()
        .take(4)
        .map(|a| truncate(a, MAX_ARG_LEN))
        .collect();
    let arg_str = arg_strs.join(" ");
    let label = if arg_str.is_empty() {
        display.to_owned()
    } else {
        format!("{display} {arg_str}").trim().to_owned()
    };
    json!({
        "kind": "action",
        "label": truncate(&label, 80),
        "command": display,
        "args": arg_strs,
    })
}

// Source-card metadata is selected independently of the printed action label.
fn original_action_source(mut node: Value, at: u32, context: &DiagramContext<'_>) -> Value {
    let Some(input) = context.analysis.resolved_input.as_ref() else {
        return node;
    };
    let segment = if context.analysis.has_original_vendor_source_names() {
        let Some((_, segment)) =
            tcl_binding::registry_invocation::source_structure::selected_vendor_registry_words_at(
                context.source,
                context.analysis,
                at,
            )
        else {
            return node;
        };
        segment
    } else {
        let Some(tail) = context.source.get(at as usize..) else {
            return node;
        };
        let Some(segment) = tcl_source::segment::segment_commands_with_offset_and_config(
            tail,
            at,
            input.lexer_config(),
        )
        .into_iter()
        .next() else {
            return node;
        };
        segment
    };
    if segment.span.start() != at {
        return node;
    }
    let Some(words) = tcl_binding::registry_invocation::source_structure::source_registry_words(
        context.source,
        context.analysis,
        &segment,
    ) else {
        return node;
    };
    if !words.matches_registry(context.registry.facts())
        || words.context() != Some(context.availability.context())
    {
        return node;
    }
    if let Some(object) = node.as_object_mut() {
        object.insert(
            "source_span".to_owned(),
            json!([segment.span.start(), segment.span.end()]),
        );
        object.insert(
            "source_schema".to_owned(),
            json!({"command": words.command(), "applicability": "conditional-source",
            "obligations": ["runtime-path-reachability", "observed-terminal-outcome"]}),
        );
    }
    node
}

/// Add the optional completion field to an action-like node.
fn with_completion(mut node: Value, completion: DiagramCompletion) -> Value {
    if let Some(completion_str) = completion.as_str()
        && let Some(object) = node.as_object_mut()
    {
        object.insert("completion".to_owned(), json!(completion_str));
        if let DiagramCompletion::ExactCustom(code) = completion {
            object.insert("completion_code".to_owned(), json!(code));
        }
    }
    node
}

/// Shared original Registry source schema at an authentic current call site.
fn registry_command(
    written: &str,
    at: u32,
    tokens: Option<&CommandTokens>,
    context: &DiagramContext<'_>,
) -> Option<String> {
    proved_registry_command(at, tokens, context).or_else(|| {
        let declared = context
            .analysis
            .all_procs
            .keys()
            .any(|name| tcl_syntax::naming::key_tail(name) == written);
        (context.by_name && !declared && context.registry.get(written).is_some())
            .then(|| written.to_owned())
    })
}

fn proved_registry_command(
    at: u32,
    tokens: Option<&CommandTokens>,
    context: &DiagramContext<'_>,
) -> Option<String> {
    let tokens = tokens?;
    if tokens.source_binding()?.invocation_site()?.offset != at {
        return None;
    }
    let selected = tcl_unit::source_graph::registry_words_for_original_call(
        context.source,
        context.analysis,
        context.module,
        tokens,
        context.registry.facts(),
    )?;
    if !selected.matches_registry(context.registry.facts())
        || selected.context() != Some(context.availability.context())
    {
        return None;
    }
    Some(selected.command().to_owned())
}

struct ProcedureTarget {
    id: tcl_binding::command_binding::ir::ProcedureId,
    declaration: Option<usize>,
}

/// Join the original call's issued body and its independent source declaration.
fn procedure_target_at(
    at: u32,
    tokens: Option<&CommandTokens>,
    context: &DiagramContext<'_>,
) -> Option<ProcedureTarget> {
    let tokens = tokens?;
    if tokens.source_binding()?.invocation_site()?.offset != at {
        return None;
    }
    let (id, _) = tcl_unit::source_graph::procedure_body_for_original_call(
        context.source,
        context.analysis,
        context.module,
        tokens,
        context.registry.facts(),
    )?;
    let declaration = if context.analysis.allows_lexical_declaration_advice() {
        None
    } else {
        let ordinal = original_procedure_target_at(at, context)?;
        let declaration = context
            .analysis
            .original_procedure_declarations()
            .nth(ordinal)?;
        let (declared_id, _) = tcl_unit::source_graph::procedure_body_for_declaration(
            context.source,
            context.analysis,
            context.module,
            declaration,
        )?;
        (declared_id == id).then_some(())?;
        Some(ordinal)
    };
    Some(ProcedureTarget { id, declaration })
}

/// Unique source declaration allocation at this authentic current call site.
/// The returned ordinal indexes readonly diagram cards, not native dispatch.
fn original_procedure_target_at(at: u32, context: &DiagramContext<'_>) -> Option<usize> {
    let mut targets = context
        .analysis
        .original_procedure_declarations()
        .enumerate()
        .filter_map(|(ordinal, declaration)| {
            context
                .analysis
                .command_invocations
                .iter()
                .any(|invocation| {
                    invocation.range.start() == at
                        && invocation.lookup.is_execution_site()
                        && tcl_unit::source_graph::invocation_targets_declaration_in(
                            context.source,
                            context.analysis,
                            context.source,
                            context.analysis,
                            invocation,
                            declaration,
                            true,
                        )
                })
                .then_some(ordinal)
        });
    let first = targets.next()?;
    targets.next().is_none().then_some(first)
}

/// Build the `switch` flow-node dict from its subject, arms and default body.
fn walk_switch(
    subject: &str,
    arms: &[SwitchArm],
    default_body: Option<&Script>,
    context: &DiagramContext<'_>,
    depth: usize,
) -> Value {
    let mut serialised_arms: Vec<Value> = Vec::new();
    let mut fallthrough_patterns: Vec<String> = Vec::new();
    for arm in arms {
        if arm.fallthrough {
            fallthrough_patterns.push(arm.pattern.clone());
            continue;
        }
        let mut patterns = std::mem::take(&mut fallthrough_patterns);
        patterns.push(arm.pattern.clone());
        let body = arm
            .body
            .as_ref()
            .map_or_else(Vec::new, |b| walk_script(b, context, depth + 1));
        let pattern = if patterns.len() > 1 {
            patterns.join(" | ")
        } else {
            patterns[0].clone()
        };
        serialised_arms.push(json!({ "pattern": pattern, "body": body }));
    }
    if let Some(body) = default_body {
        let body = walk_script(body, context, depth + 1);
        serialised_arms.push(json!({ "pattern": "default", "body": body }));
    }
    json!({
        "kind": "switch",
        "subject": truncate(subject, 80),
        "arms": serialised_arms,
    })
}

/// Build the `try` flow-node dict from its body, handlers and finally body.
fn walk_try(
    body: &Script,
    handlers: &[TryHandler],
    finally_body: Option<&Script>,
    context: &DiagramContext<'_>,
    depth: usize,
) -> Value {
    let child = walk_script(body, context, depth + 1);
    let mut result = Map::new();
    result.insert("kind".to_owned(), json!("try"));
    result.insert("body".to_owned(), json!(child));
    if !handlers.is_empty() {
        let handler_nodes: Vec<Value> = handlers
            .iter()
            .map(|h| {
                json!({
                    "kind_handler": handler_kind_spelling(h.kind),
                    "match": h.match_arg,
                    "completion_code": handler_completion_code(h, context.registry),
                    "trap_pattern": h.trap_pattern,
                    "fallthrough": h.fallthrough,
                    "body": walk_script(&h.body, context, depth + 1),
                })
            })
            .collect();
        result.insert("handlers".to_owned(), Value::Array(handler_nodes));
    }
    if let Some(finally_body) = finally_body {
        result.insert(
            "finally".to_owned(),
            json!(walk_script(finally_body, context, depth + 1)),
        );
    }
    Value::Object(result)
}

/// The diagram protocol's `kind_handler` value — the wire vocabulary the
/// editors render, one spelling per [`HandlerMatch`], independent of the
/// keyword a command's clause grammar introduces the handler with.
fn handler_kind_spelling(kind: HandlerMatch) -> &'static str {
    match kind {
        HandlerMatch::CompletionCode => "on",
        HandlerMatch::ErrorCodePrefix => "trap",
    }
}

/// Canonicalise a completion-code selector in the shared projection.  Tcl
/// accepts its integer grammar here (including `02`, `+2`, and `0x2`);
/// renderers must not reimplement it. Unknown symbolic selectors cannot be
/// completion codes.
fn handler_completion_code(handler: &TryHandler, registry: &CommandRegistry) -> Option<i32> {
    use tcl_registry::completion::{canonical_completion_code, standard_completion_code};

    if handler.kind != HandlerMatch::CompletionCode {
        return None;
    }
    standard_completion_code(&handler.match_arg)
        .map(tcl_registry::completion::CompletionCode::as_i32)
        .or_else(|| {
            let numbers = tcl_syntax::number::Numbers::of_profile(Some(registry.profile()?));
            canonical_completion_code(&handler.match_arg, numbers)
        })
}

/// Build the `if` flow-node dict from its clauses and optional `else` body.
fn walk_if(
    clauses: &[tcl_binding::command_binding::ir::IfClause],
    else_body: Option<&Script>,
    context: &DiagramContext<'_>,
    depth: usize,
) -> Value {
    let mut branches: Vec<Value> = Vec::new();
    for clause in clauses {
        let body = walk_script(&clause.body, context, depth + 1);
        branches.push(json!({
            "condition": condition_text(&clause.condition),
            "body": body,
        }));
    }
    if let Some(else_body) = else_body {
        let body = walk_script(else_body, context, depth + 1);
        branches.push(json!({ "condition": "else", "body": body }));
    }
    json!({ "kind": "if", "branches": branches })
}

/// Build the flow node for a `Call` statement, or `None` when it isn't notable.
fn walk_call(
    command: &str,
    args: &[String],
    tokens: Option<&CommandTokens>,
    at: u32,
    context: &DiagramContext<'_>,
) -> Option<Value> {
    let display = command;
    // Procedure calls.
    if let Some(target) = procedure_target_at(at, tokens, context) {
        return Some(json!({
            "kind": "proc_call",
            "label": format!("call {display}"),
            "command": display,
            "bodyId": target.id.ordinal(),
            "bodyKey": target.id.reporting_key(),
            "declaration_id": target.declaration.map(|ordinal| format!("declaration-{ordinal}")),
        }));
    }
    let registry_command = registry_command(command, at, tokens, context);
    let completion = registry_command
        .as_deref()
        .map_or(DiagramCompletion::Normal, |command| {
            command_completion(command, args, tokens, context)
        });
    // Keep an exact non-normal completion visible even when it is not a
    // diagram action (for example `error` / `throw`), so a surrounding try
    // can route it through `finally`.  Ordinary unknown calls remain omitted
    // unless the registry marks them as a diagram action.
    if registry_command
        .as_deref()
        .is_some_and(|command| context.registry.is_diagram_action(command))
        || completion != DiagramCompletion::Normal
    {
        return Some(with_completion(
            original_action_source(
                completing_node(
                    display,
                    args,
                    registry_command.as_deref(),
                    completion,
                    context,
                ),
                at,
                context,
            ),
            completion,
        ));
    }
    None
}

/// Build a `loop` flow node with the given rendered label and exit reason.
fn loop_node(
    label: &str,
    exit: &str,
    body: &Script,
    context: &DiagramContext<'_>,
    depth: usize,
) -> Value {
    let child = walk_script(body, context, depth + 1);
    json!({ "kind": "loop", "label": label, "exit": exit, "body": child })
}

/// Project the compiler's structured loop variants into one loop flow node.
fn walk_loop_statement(
    stmt: &Statement,
    context: &DiagramContext<'_>,
    depth: usize,
) -> Option<Value> {
    match stmt {
        Statement::For { body, .. } => Some(loop_node("for", "false", body, context, depth)),
        Statement::While {
            condition, body, ..
        } => {
            let label = format!("while {}", condition_text(condition));
            Some(loop_node(&label, "false", body, context, depth))
        }
        Statement::Foreach {
            iterators, body, ..
        } => {
            let vars_part = iterators
                .iter()
                .map(|it| it.vars.join(" "))
                .collect::<Vec<_>>()
                .join(", ");
            let label = format!("foreach {}", truncate(&vars_part, MAX_ARG_LEN));
            Some(loop_node(&label, "exhausted", body, context, depth))
        }
        _ => None,
    }
}

/// Flow node for a notable assignment, or `None` when the value isn't notable.
fn assign_node(name: &str, value: &str) -> Option<Value> {
    is_notable_assign(value)
        .then(|| json!({ "kind": "assign", "var": name, "value": truncate(value, 80) }))
}

/// Build the `return` flow node, appending the returned value when present.
fn return_node(value: Option<&String>) -> Value {
    let mut label = "return".to_owned();
    if let Some(v) = value
        && !v.is_empty()
    {
        label.push(' ');
        label.push_str(&truncate(v, MAX_ARG_LEN));
    }
    json!({ "kind": "return", "label": label, "completion": "return" })
}

/// Project a barrier's retained Registry action and exact completion metadata.
fn walk_barrier(statement: &Statement, context: &DiagramContext<'_>) -> Option<Value> {
    let Statement::Barrier {
        span,
        command,
        args,
        tokens,
        ..
    } = statement
    else {
        return None;
    };
    let registry_command = registry_command(command, span.start(), tokens.as_ref(), context);
    let completion = registry_command
        .as_deref()
        .map_or(DiagramCompletion::Normal, |command| {
            command_completion(command, args, tokens.as_ref(), context)
        });
    (registry_command
        .as_deref()
        .is_some_and(|command| context.registry.is_diagram_action(command))
        || completion != DiagramCompletion::Normal)
        .then(|| {
            with_completion(
                original_action_source(
                    completing_node(
                        command,
                        args,
                        registry_command.as_deref(),
                        completion,
                        context,
                    ),
                    span.start(),
                    context,
                ),
                completion,
            )
        })
}

/// The action node of a call, or a `return` node where the call is one.
fn completing_node(
    display: &str,
    args: &[String],
    registry_command: Option<&str>,
    completion: DiagramCompletion,
    context: &DiagramContext<'_>,
) -> Value {
    let mut node = action_node(display, args);
    let returns = completion == DiagramCompletion::Return
        && registry_command
            .and_then(|command| context.registry.get(command))
            .is_some_and(|spec| {
                spec.lowering_hook == Some(tcl_registry::hooks::LoweringHookId::Return)
            });
    if returns {
        node["kind"] = json!("return");
    }
    node
}

/// Convert one IR statement to a flow-node dict, or `None` to skip it.
/// One arm per IR statement kind, so the length tracks the statement set.
fn walk_statement(stmt: &Statement, context: &DiagramContext<'_>, depth: usize) -> Option<Value> {
    if depth > MAX_DEPTH {
        return Some(json!({ "kind": "truncated", "label": "... (nested logic)" }));
    }

    match stmt {
        Statement::Switch {
            subject,
            arms,
            default_body,
            ..
        } => Some(walk_switch(
            subject,
            arms,
            default_body.as_ref(),
            context,
            depth,
        )),

        Statement::If {
            clauses, else_body, ..
        } => Some(walk_if(clauses, else_body.as_ref(), context, depth)),

        Statement::For { .. } | Statement::While { .. } | Statement::Foreach { .. } => {
            walk_loop_statement(stmt, context, depth)
        }

        Statement::Call {
            span,
            command,
            args,
            tokens,
            ..
        } => walk_call(command, args, tokens.as_ref(), span.start(), context),

        Statement::Barrier { .. } => walk_barrier(stmt, context),

        Statement::Return { value, .. } => Some(return_node(value.as_ref())),

        Statement::AssignConst { name, value, .. } | Statement::AssignValue { name, value, .. } => {
            assign_node(name, value)
        }

        Statement::AssignExpr { name, expr, .. } => assign_node(name, &render_expr(expr)),

        Statement::Catch { body, .. } => {
            let child = walk_script(body, context, depth + 1);
            Some(json!({ "kind": "catch", "body": child }))
        }

        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => Some(walk_try(
            body,
            handlers,
            finally_body.as_ref(),
            context,
            depth,
        )),

        _ => None,
    }
}

/// Walk all statements in a script, dropping the skipped (`None`) nodes.
fn walk_script(script: &Script, context: &DiagramContext<'_>, depth: usize) -> Vec<Value> {
    script
        .statements
        .iter()
        .filter_map(|stmt| walk_statement(stmt, context, depth))
        .collect()
}

/// Extract structured `{events, procedures}` flow data from a source, using
/// the caller-supplied registry to classify diagram-action commands. Parses as
/// plain Tcl; use [`diagram_data_for_dialect`] for a dialect (e.g. `f5-irules`,
/// so an iRule's `}{` control flow is parsed correctly).
#[must_use]
pub fn diagram_data(source: &str, registry: &CommandRegistry) -> Value {
    diagram_data_for_dialect(
        source,
        registry,
        tcl_registry::model::ingress::resolve_environment("").analyser_profile(),
    )
}

/// [`diagram_data`] for an explicit dialect. `registry` must be that
/// dialect's registry.
#[must_use]
pub fn diagram_data_for_dialect(
    source: &str,
    registry: &CommandRegistry,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Value {
    let Some((analysis, cu, availability)) = document_from_one_input(
        source,
        dialect.name,
        registry.overlay_generation().unwrap_or(0),
    ) else {
        return json!({"events": [], "procedures": [], "unavailable": "current-source-input"});
    };
    if availability.commands().snapshot().semantic_key() != registry.snapshot().semantic_key() {
        return json!({"events": [], "procedures": [], "unavailable": "current-source-input"});
    }
    diagram_data_for_analysis(source, &analysis, &cu.ir_module, &availability)
}

/// The document's analysis input resolved once, with the unit and the
/// analysis both built from it, so neither guesses the other's (a BIG-IP
/// document's input carries its vendor source policy). `pack_overlay` is the
/// key of the spec packs the caller's registry was built with.
fn document_from_one_input(
    source: &str,
    dialect: &str,
    pack_overlay: u64,
) -> Option<(
    AnalysisResult,
    CompilationUnit,
    std::sync::Arc<tcl_registry::model::ContextRegistry>,
)> {
    let input = tcl_irules::analyser()
        .with_pack_overlay(pack_overlay)
        .prepare_analysis_input(dialect)
        .ok()?;
    let availability = input.context_registry();
    let options = tcl_unit::compilation_unit::UnitBuildOptions {
        registry: availability.commands().facts(),
        defer_top_level: false,
        config: input.lexer_config(),
        dialect: Some(input.unit_profile()),
        external_call_sites: None,
        declared_commands: None,
    };
    let cu = CompilationUnit::build_with_analysis_input(source, options, None, &input);
    let mut analyser = tcl_irules::analyser()
        .with_pack_overlay(pack_overlay)
        .with_resolved_input(input);
    analyser.set_owned_cu_override(cu.clone());
    let analysis = analyser.analyse(source, dialect);
    Some((analysis, cu, availability))
}

/// Procedure cards from the selected original metadata and lowering geometry.
fn source_procedure_nodes(
    regular_procs: &[(&tcl_binding::command_binding::ir::ProcedureId, &Procedure)],
    module: &Module,
    context: &DiagramContext<'_>,
) -> Vec<Value> {
    if context.analysis.allows_lexical_declaration_advice() {
        regular_procs.iter().map(|(id, procedure)| json!({ "bodyId": id.ordinal(), "bodyKey": id.reporting_key(), "name": procedure.name,
            "params": procedure.params, "flow": walk_script(&procedure.body, context, 0) }))
            .collect::<Vec<_>>()
    } else if context.analysis.has_original_vendor_source_names() {
        let by_name = DiagramContext {
            by_name: true,
            ..*context
        };
        context.analysis.original_vendor_procedure_declarations().enumerate().map(|(ordinal, declaration)| {
            let metadata = declaration.metadata();
            let input = declaration.name_input();
            let body = tcl_unit::source_graph::hosted_procedure_body_for_declaration(
                context.source, context.analysis, module, declaration,
            );
            let body_id = body.map(|(id, _)| id.ordinal());
            let body_key = body.map(|(id, _)| id.reporting_key());
            let flow = body.map(|(_, procedure)| walk_script(&procedure.body, &by_name, 0));
            let name = tcl_syntax::native_string::resident_name_label(input.original_word().try_text().unwrap_or("").as_bytes());
            json!({ "id": format!("declaration-{ordinal}"), "name": name,
                "name_span": {"start": input.span().start(), "end": input.span().end()},
                "params": metadata.params.iter().map(|parameter| &parameter.name).collect::<Vec<_>>(),
                "bodyId": body_id, "bodyKey": body_key, "flow": flow, "source_policy": "hosted" })
        }).collect::<Vec<_>>()
    } else {
        context.analysis.original_procedure_declarations().enumerate().map(|(ordinal, declaration)| {
            let metadata = declaration.metadata();
            let body = tcl_unit::source_graph::procedure_body_for_declaration(context.source, context.analysis, module, declaration);
            let flow = body.map(|(_, procedure)| walk_script(&procedure.body, context, 0));
            let body_id = body.map(|(id, _)| id.ordinal());
            let body_key = body.map(|(id, _)| id.reporting_key());
            let name = tcl_syntax::native_string::resident_name_label(
                declaration.name_input().original_word().try_text().unwrap_or("").as_bytes());
            let span = declaration.name_input().span();
            json!({ "id": format!("declaration-{ordinal}"), "name": name,
                "name_span": {"start": span.start(), "end": span.end()},
                "params": metadata.params.iter().map(|parameter| &parameter.name).collect::<Vec<_>>(), "bodyId": body_id, "bodyKey": body_key, "flow": flow })
        }).collect::<Vec<_>>()
    }
}

/// Structural source projection over independently retained current analysis
/// and lowering. Original declaration IDs preserve equal display names; event
/// descriptors select source handlers without granting worker or TMM entry.
/// Unavailable source/configuration/Registry correspondence returns no tree.
#[must_use]
pub fn diagram_data_for_analysis(
    source: &str,
    analysis: &AnalysisResult,
    module: &Module,
    availability: &tcl_registry::model::ContextRegistry,
) -> Value {
    // Implementation contract: naming.consumer.original-structural-diagrams
    // docs/design/analysis/name-resolution-proofs/original-structural-diagrams.md
    let registry = availability.commands();
    let Some((image, config)) =
        tcl_binding::command_binding::body_report::current_analysis(source, analysis)
    else {
        return json!({ "events": [], "procedures": [], "unavailable": "current-source" });
    };
    if module.source != image
        || module.lexer_config != config
        || module
            .procedures
            .keys()
            .chain(module.body_lowerings().map(|(id, _)| id))
            .chain(module.methods.keys())
            .any(|id| !module.procedure_ids.owns(*id))
        || module
            .source_metadata_input
            .as_ref()
            .is_none_or(|input| analysis.resolved_input.as_ref() != Some(input))
        || module
            .registry_snapshot
            .as_ref()
            .map(tcl_registry::RegistrySnapshot::semantic_key)
            != Some(registry.snapshot().semantic_key())
        || analysis.resolved_input.as_ref().is_none_or(|input| {
            input.context_registry().context() != availability.context()
                || input
                    .context_registry()
                    .commands()
                    .snapshot()
                    .semantic_key()
                    != registry.snapshot().semantic_key()
        })
    {
        return json!({ "events": [], "procedures": [], "unavailable": "current-source-context" });
    }
    let mut items: Vec<_> = module.procedures.iter().collect();
    items.sort_by_key(|(_, procedure)| procedure.span.start());
    let regular_procs = items
        .iter()
        .copied()
        .filter(|(label, procedure)| {
            let facts = registry.facts();
            tcl_unit::source_graph::event_body_for_procedure(module, label, procedure, facts)
                .is_none()
        })
        .collect::<Vec<_>>();
    let context = DiagramContext {
        module,
        registry,
        source,
        analysis,
        availability,
        by_name: false,
    };
    let event_registry = EventRegistry::build();
    let mut handlers_by_event: HashMap<
        String,
        Vec<(&tcl_binding::command_binding::ir::ProcedureId, &Procedure)>,
    > = HashMap::new();
    let mut unique_events = Vec::new();
    for (label, procedure) in &items {
        let Some(event) = tcl_unit::source_graph::event_body_for_procedure(
            module,
            label,
            procedure,
            registry.facts(),
        ) else {
            continue;
        };
        let event = event.event().to_owned();
        let entry = handlers_by_event.entry(event.clone()).or_default();
        if entry.is_empty() {
            unique_events.push(event);
        }
        entry.push((*label, *procedure));
    }
    for handlers in handlers_by_event.values_mut() {
        handlers.sort_by_key(|(_, procedure)| procedure.base_priority);
    }
    let mut events = Vec::new();
    'outer: for event in event_registry.order_events(&unique_events) {
        if let Some(handlers) = handlers_by_event.get(&event) {
            for (id, procedure) in handlers {
                events.push(
                    json!({ "bodyId": id.ordinal(), "bodyKey": id.reporting_key(), "name": event,
                    "priority": (procedure.base_priority != 500).then_some(procedure.base_priority),
                    "multiplicity": event_registry.event_multiplicity(&event),
                    "flow": walk_script(&procedure.body, &context, 0) }),
                );
                if events.len() >= MAX_EVENTS {
                    break 'outer;
                }
            }
        }
    }
    let procedures = source_procedure_nodes(&regular_procs, module, &context);
    json!({ "events": events, "procedures": procedures })
}

#[cfg(test)]
mod tests;
