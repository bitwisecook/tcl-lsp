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

//! Recursive IR and expression tree helpers for the CFG builder.
//!
//! These extract variable definitions from structured IR scripts and
//! expression trees. Used at `catch`/`try` merge points to
//! conservatively invalidate variables that may have been partially
//! modified before an exception, and at condition sites to track
//! definitions produced by command substitutions.

use std::collections::BTreeSet;
use std::rc::Rc;

use tcl_cmd_core::list::concat_strings;
use tcl_lexer::{LexerConfig, SourceMap, Span, TokenType};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::{
    ArgRole, CommandRegistry, InvocationArguments, InvocationWord, InvocationWords, Traits,
};

use crate::depth_guard::{MAX_BRACKET_TEXT_DEPTH, MAX_EXPR_NODE_DEPTH};
use crate::expr_ast::ExprNode;
pub(crate) use crate::ir::ExecutionNamespace;
use crate::ir::{CommandTokens, Script, Statement, TryHandler, WordExpr, WordPart};
use crate::naming::normalise_var_name;
use crate::read_scripts::{
    Outside, walk_once,
    ReadScripts, SplitCommands, SubstitutionKind, text_commands, text_substitutions,
};
use crate::segmenter::SegmentedCommand;
use crate::var_refs::VarReferenceScanner;

/// The nested script bodies a structured-control-flow statement contains —
/// every shape a flow-*insensitive* whole-body walk needs to recurse into
/// (`If`/`For`/`While`/`Foreach`/`Catch`/`Block`/`UpFrame`/`Switch`/`Try`).
/// `pub(crate)` so both [`crate::cfg_builder::global_write_info`] (per-proc
/// global-write summaries) and [`crate::var_observability`] (module-wide
/// trace-target summaries) share one recursive-descent shape instead of each
/// re-deriving it.
///
/// Distinct from [`collect_defs_from_script`]'s per-statement match: that
/// walk also extracts *defs* at each nesting level (iteration variables,
/// catch/try result vars) as part of the same pass, so it isn't a drop-in
/// replacement for a caller that only wants "which scripts nest inside this
/// statement".
#[must_use]
pub(crate) fn nested_bodies(stmt: &Statement) -> Vec<&Script> {
    match stmt {
        Statement::If {
            clauses, else_body, ..
        } => {
            let mut bodies: Vec<&Script> = clauses.iter().map(|c| &c.body).collect();
            if let Some(e) = else_body {
                bodies.push(e);
            }
            bodies
        }
        Statement::For {
            init, next, body, ..
        } => vec![init, next, body],
        Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. }
        | Statement::Block { body, .. }
        | Statement::UpFrame { body, .. } => vec![body],
        Statement::Switch {
            arms, default_body, ..
        } => {
            let mut bodies: Vec<&Script> = arms.iter().filter_map(|a| a.body.as_ref()).collect();
            if let Some(d) = default_body {
                bodies.push(d);
            }
            bodies
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            let mut bodies = vec![body];
            bodies.extend(handlers.iter().map(|h| &h.body));
            if let Some(f) = finally_body {
                bodies.push(f);
            }
            bodies
        }
        _ => Vec::new(),
    }
}

/// Nested script bodies paired with the command namespace in which Tcl runs
/// them. This is the sole nested-execution context transform for semantic IR
/// walkers: `#0` selects global, relative zero inherits, and every other
/// caller selection remains unknown.
#[must_use]
pub(crate) fn nested_execution_bodies<'a>(
    stmt: &'a Statement,
    parent: &ExecutionNamespace,
) -> Vec<(&'a Script, ExecutionNamespace)> {
    let context = match stmt {
        Statement::UpFrame {
            absolute,
            frame_shift,
            ..
        } => parent.selected_frame(*absolute, *frame_shift),
        _ => parent.clone(),
    };
    nested_bodies(stmt)
        .into_iter()
        .map(|body| (body, context.clone()))
        .collect()
}

/// Whether executing `script` in a runtime-selected current namespace can
/// resolve any command differently from the compiler's lexical fallback.
///
/// Direct literal call heads, typed-lowering dependencies, and recovered
/// literal command substitutions all enter through this single inventory.
/// Absolute heads are namespace-invariant; relative literal heads may be
/// shadowed by the runtime receiver/caller namespace. Computed heads are not a
/// lexical fallback dependency: the CFG already represents them as opaque
/// runtime dispatch and may still analyse facts on either side of that barrier.
#[must_use]
pub(crate) fn requires_runtime_command_namespace(
    script: &Script,
    registry: &CommandRegistry,
) -> bool {
    any_runtime_selected_command_head(script, registry, |_| true)
}

/// Whether any relative literal command head that
/// [`requires_runtime_command_namespace`] would count satisfies `pred`.
///
/// The same inventory, with the caller deciding which heads matter: a
/// consumer that can prove a head resolves identically in every namespace a
/// receiver could select (#2607) asks for the heads it cannot prove.
#[must_use]
pub(crate) fn any_runtime_selected_command_head(
    script: &Script,
    registry: &CommandRegistry,
    mut pred: impl FnMut(&str) -> bool,
) -> bool {
    let mut runtime_head = |namespace: &ExecutionNamespace, head: &str| {
        namespace.for_head(head).is_none() && pred(head)
    };
    let mut pending = vec![(script, ExecutionNamespace::RuntimeSelected)];
    while let Some((script, execution_namespace)) = pending.pop() {
        if script
            .command_binding_sites
            .iter()
            .any(|site| runtime_head(&execution_namespace, &site.binding.name))
        {
            return true;
        }
        for stmt in &script.statements {
            let specialised_binding = match stmt {
                Statement::AssignExpr {
                    command_binding, ..
                }
                | Statement::Return {
                    command_binding, ..
                } => command_binding.as_ref(),
                Statement::ExprEval {
                    command_binding, ..
                } => Some(command_binding),
                _ => None,
            };
            if specialised_binding
                .is_some_and(|binding| runtime_head(&execution_namespace, &binding.name))
            {
                // A nested command consumed by typed lowering does not appear
                // in the expression/text surfaces below. Its binding metadata is
                // therefore the authoritative source head for the same
                // runtime-selected namespace proof as an ordinary Call.
                return true;
            }
            if let Statement::Call {
                command, tokens, ..
            }
            | Statement::Barrier {
                command, tokens, ..
            } = stmt
            {
                let needs_runtime_namespace = match tokens {
                    Some(tokens) if tokens.synthetic.is_some() => false,
                    Some(tokens) => tokens
                        .words()
                        .first()
                        .and_then(|head| {
                            crate::registry_invocation::invocation_word(head).literal()
                        })
                        .is_some_and(|head| runtime_head(&execution_namespace, head)),
                    None => runtime_head(&execution_namespace, command),
                };
                if needs_runtime_namespace {
                    return true;
                }
            }
            let embedded = evaluated_command_substitutions(stmt, registry);
            if embedded.commands.iter().any(|command| {
                command
                    .first()
                    .and_then(CommandWord::literal)
                    .is_some_and(|head| runtime_head(&execution_namespace, head))
            }) {
                return true;
            }
            pending.extend(nested_execution_bodies(stmt, &execution_namespace));
        }
    }
    false
}

/// Depth cap for [`collect_defs_from_script`]'s recursion over nested
/// `if`/`for`/`while`/`foreach`/`catch`/`try`/`switch` bodies.
/// Transitively bounded via `MAX_LOWER_NEST_DEPTH` (every `Script`
/// feeding SSA construction was built by [`crate::lowering`], which already
/// caps its own construction at 256), capped here independently for
/// defence-in-depth and consistency with every other full-tree walker in
/// this crate.
const MAX_DEFS_COLLECT_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(256);

/// Collect all variable names defined anywhere inside a script (recursive).
///
/// Walks through structured IR nodes (`If`, `For`, `While`, `Foreach`,
/// `Block`, `Catch`, `Try`, `Switch`) to find every assignment, call-def, and
/// iteration variable.
#[must_use]
pub fn defs_from_ir_script(script: &Script) -> Vec<String> {
    let mut defs = Vec::new();
    collect_defs_from_script(script, &mut defs, 0);
    defs
}

#[allow(clippy::too_many_lines)] // the depth-cap check adds a few lines over the threshold
fn collect_defs_from_script(script: &Script, defs: &mut Vec<String>, depth: u32) {
    if MAX_DEFS_COLLECT_DEPTH.exceeded(depth) {
        return;
    }
    for stmt in &script.statements {
        match stmt {
            Statement::AssignConst {
                name, name_braced, ..
            }
            | Statement::AssignExpr {
                name, name_braced, ..
            }
            | Statement::AssignValue {
                name, name_braced, ..
            }
            | Statement::Incr {
                name, name_braced, ..
            } => {
                // Element-qualified to match the SSA use scan: a collapsed
                // arm's `set b(k) 1; puts $b(k)` must cancel its own read.
                let n = crate::naming::element_var_name_braced(name, *name_braced);
                if !n.is_empty() {
                    defs.push(n.to_owned());
                }
            }

            Statement::Call {
                defs: call_defs, ..
            } if !call_defs.is_empty() => {
                defs.extend_from_slice(call_defs);
            }

            Statement::If {
                clauses, else_body, ..
            } => {
                for clause in clauses {
                    collect_defs_from_script(&clause.body, defs, depth + 1);
                }
                if let Some(eb) = else_body {
                    collect_defs_from_script(eb, defs, depth + 1);
                }
            }

            Statement::For { body, .. } | Statement::While { body, .. } => {
                collect_defs_from_script(body, defs, depth + 1);
            }

            Statement::Foreach {
                iterators, body, ..
            } => {
                for iter in iterators {
                    for vn in &iter.vars {
                        let n = crate::naming::element_var_name(vn);
                        if !n.is_empty() {
                            defs.push(n.to_owned());
                        }
                    }
                }
                collect_defs_from_script(body, defs, depth + 1);
            }

            Statement::Block { body, .. } => collect_defs_from_script(body, defs, depth + 1),

            Statement::Catch {
                body,
                result_var,
                options_var,
                ..
            } => {
                collect_defs_from_script(body, defs, depth + 1);
                if let Some(rv) = result_var {
                    defs.push(rv.clone());
                }
                if let Some(ov) = options_var {
                    defs.push(ov.clone());
                }
            }

            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                collect_defs_from_script(body, defs, depth + 1);
                for handler in handlers {
                    if let Some(vn) = &handler.var_name {
                        defs.push(vn.clone());
                    }
                    if let Some(ov) = &handler.options_var {
                        defs.push(ov.clone());
                    }
                    collect_defs_from_script(&handler.body, defs, depth + 1);
                }
                if let Some(fb) = finally_body {
                    collect_defs_from_script(fb, defs, depth + 1);
                }
            }

            Statement::Switch {
                arms, default_body, ..
            } => {
                for arm in arms {
                    if let Some(body) = &arm.body {
                        collect_defs_from_script(body, defs, depth + 1);
                    }
                }
                if let Some(db) = default_body {
                    collect_defs_from_script(db, defs, depth + 1);
                }
            }

            _ => {}
        }
    }
}

/// Extract variable names defined by command substitutions in an expression.
///
/// Walks the expression tree looking for `[cmd ...]` substitutions
/// where the command has `ArgRole::VarWrite` arguments (e.g. `set`,
/// `gets`, `regexp`, `scan`). Also scans `ArgRole::Body` arguments
/// for nested variable definitions so that patterns like
/// `[catch {set x [foo]}]` correctly report `x`.
#[must_use]
pub fn defs_from_expr(expr: &ExprNode, registry: &CommandRegistry) -> Vec<String> {
    let mut commands = Vec::new();
    collect_expr_commands(expr, &mut commands);

    let mut defs = Vec::new();
    for cmd_text in &commands {
        let text = cmd_text
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(cmd_text);

        let words = tokenise_to_words(text, registry);
        let Some((cmd_word, arg_words)) = words.split_first() else {
            continue;
        };
        let Some(cmd_name) = cmd_word.literal() else {
            continue;
        };
        if arg_words.iter().any(|word| word.expanded) {
            continue;
        }
        let args: Vec<&str> = arg_words.iter().map(|w| w.text.as_str()).collect();

        // VarWrite positions.
        for idx in registry.arg_indices_for_role(cmd_name, &args, ArgRole::VarWrite) {
            if idx < args.len() {
                let name = normalise_var_name(args[idx]);
                if !name.is_empty() {
                    defs.push(name.to_owned());
                }
            }
        }

        // Body positions — scan for nested defs.
        for idx in registry.arg_indices_for_role(cmd_name, &args, ArgRole::Body) {
            if idx < args.len() {
                let body = args[idx]
                    .strip_prefix('{')
                    .and_then(|s| s.strip_suffix('}'))
                    .unwrap_or(args[idx]);
                defs.extend(defs_from_body_script(body, registry));
            }
        }
    }
    defs
}

/// Extract variable definitions from a body script by tokenising.
///
/// Scans the body text for commands with `ArgRole::VarWrite` arguments
/// (e.g. `set x 1` inside a `catch` body).
///
/// Split under the **document's** grammar, taken from the dialect-selected
/// registry's own profile (the route [`crate::dynamic_names::lexer_config_for`]
/// takes): a second, differently-configured tokenisation would disagree with
/// the IR about which argument sits in a variable-name position.
fn defs_from_body_script(body_text: &str, registry: &CommandRegistry) -> Vec<String> {
    let mut defs = Vec::new();
    for words in tokenise_command_words(body_text, LexerConfig::for_profile(registry.profile())) {
        let Some((cmd_word, arg_words)) = words.split_first() else {
            continue;
        };
        let Some(cmd_name) = cmd_word.literal() else {
            continue;
        };
        if arg_words.iter().any(|word| word.expanded) {
            continue;
        }
        let args: Vec<&str> = arg_words.iter().map(|w| w.text.as_str()).collect();
        for idx in registry.arg_indices_for_role(cmd_name, &args, ArgRole::VarWrite) {
            if let Some(arg) = args.get(idx) {
                let name = normalise_var_name(arg);
                if !name.is_empty() {
                    defs.push(name.to_owned());
                }
            }
        }
    }
    defs
}

/// Out-variable names assigned by command substitutions appearing in
/// `condition` (an `if`/`while` condition expr).
///
/// A command that writes a variable named by one of its own arguments does
/// so *before* either branch runs, so a read of such a variable in the
/// guarded body is **not** read-before-set — the CFG records them as defs on
/// the synthetic `<cond>` statement so the def-use / W210 analysis sees the
/// write.  Which arguments those are is the registry's
/// [`ArgRole::VarWrite`] answer, never a name list here.
pub(crate) fn condition_command_out_vars(
    condition: &ExprNode,
    registry: &CommandRegistry,
) -> Vec<String> {
    let mut cmds = Vec::new();
    crate::var_refs::visit_expression_operands(
        condition,
        crate::tcl_expr_eval::FoldPolicy::from_registry(registry),
        &mut |operand, _| {
            if let ExprNode::Command { text, .. } = operand {
                cmds.push(text.as_str());
            }
        },
    );
    let mut out = Vec::new();
    for cmd_text in &cmds {
        let trimmed = cmd_text.trim();
        let inner = trimmed
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(trimmed);
        out.extend(condition_script_out_vars(inner, registry));
    }
    out
}

/// The names that the script of one command substitution in a condition
/// assigns, as [`condition_command_out_vars`] finds them.
pub(crate) fn condition_script_out_vars(script: &str, registry: &CommandRegistry) -> Vec<String> {
    let mut out = Vec::new();
    cmd_substitution_out_vars(&tokenise_to_words(script, registry), registry, &mut out, 0);
    out
}

/// A word usable as a variable name: a *literal* identifier (so `{script}`,
/// `[sub]`, quoted words, and — via [`CommandWord::substituted`] — the
/// run-time-computed `$ref` are all rejected).
///
/// The substitution check has to come from the token stream, not the text:
/// the word's *content* spelling drops the `$`, so `set $n 1` would otherwise
/// read as a definition of a variable called `n` and silence a genuine
/// warning about it.
fn is_bare_var_word(word: &CommandWord) -> bool {
    !word.expanded
        && !word.substituted
        && !word.text.is_empty()
        && word
            .text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b':')
}

fn push_out_var(word: &CommandWord, out: &mut Vec<String>) {
    if is_bare_var_word(word) {
        let normalised = normalise_var_name(&word.text);
        if !normalised.is_empty() && !out.iter().any(|v| v == normalised) {
            out.push(normalised.to_owned());
        }
    }
}

/// Out-vars written by the command named by `words[0]`, appended to `out`.
///
/// Registry-first: the write positions come from
/// [`CommandRegistry::arg_indices_for_role`]`(…, `[`ArgRole::VarWrite`]`)`,
/// which is the same machinery the analyser's out-var handling and W210's
/// suppression harvest already consult.  It answers for every command the
/// registry knows — `catch` / `scan` / `gets` / `regexp`, plus
/// `set` / `append` / `lappend` / `incr` / `lset` / `regsub` / `lassign` /
/// `binary scan` / `dict update` / `array set` / … — so
/// `if {[set idx [lsearch $l foo]] > -1} {puts $idx}` does not look
/// read-before-set (tclsh 9.0.4 / 8.6.14 both print the index).
///
/// Bodies that run in the *caller's own* frame
/// ([`CommandRegistry::plain_body_arg_indices`] — `catch`'s script, and any
/// other `Plain` body) are descended into as well: their assignments are
/// (maybe) set once the substitution completes.  A `Structural` body
/// (`uplevel`, `namespace eval`, `proc`) writes somewhere else entirely and
/// is never harvested.
///
/// Destroyers ([`Traits::DESTROYS_VARIABLE`] — `unset`) are skipped: an
/// `unset` in a condition removes a variable rather than defining one, and
/// claiming it as a def would mask a genuine W213.
///
/// A **substituted command head** (`[$cmd length foo]`) is skipped for the
/// same reason: which command runs is run-time data, so nothing can be
/// claimed about what it writes.  The word's *content* spelling drops the
/// `$`, so without this check the head of `[$set length foo]` resolves as the
/// builtin `set` and the harvest invents a definition of `length` — enough to
/// swallow a genuine warning.  tclsh 9.0.4 / 8.6.14: `proc f {set} {if
/// {[$set length foo]} {puts $length}}; f string` errors `can't read
/// "length": no such variable`, so the read really is unsafe.
///
/// Suppress-only: over-collection avoids false warnings, under-collection
/// leaves the status quo — but a name harvested from the *wrong* command is
/// not over-collection, it is a wrong fact, so the skip is a correctness
/// requirement rather than a precision nicety.
fn cmd_substitution_out_vars(
    words: &[CommandWord],
    registry: &CommandRegistry,
    out: &mut Vec<String>,
    depth: u32,
) {
    // Native-stack safety net: `catch {catch {catch …}}` nests
    // body text inside one word, so the bracket-text cap applies. Past it,
    // stop harvesting — under-collection is the safe direction here.
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return;
    }
    let Some((cmd_word, arg_words)) = words.split_first() else {
        return;
    };
    let Some(cmd) = cmd_word.literal() else {
        return;
    };
    // Expansion changes the argv shape. This suppress-only harvest must
    // abstain rather than assign source positions to post-expansion words.
    if arg_words.iter().any(|word| word.expanded) {
        return;
    }
    let args: Vec<&str> = arg_words.iter().map(|w| w.text.as_str()).collect();
    // A command the document's release does not have writes nothing: under
    // Tcl 8.4 `lassign` raises `invalid command name`, so its words name no
    // place. Availability is the registry's answer, asked by resolving the
    // invocation under the registry's own surface — which a profile-less
    // registry leaves blind, answering for every release.
    if registry
        .resolve_invocation(cmd, &args, registry.own_surface_query())
        .is_none()
    {
        return;
    }
    if registry
        .get(cmd)
        .is_some_and(|s| s.traits.contains(Traits::DESTROYS_VARIABLE))
    {
        return;
    }
    for idx in registry.arg_indices_for_role(cmd, &args, ArgRole::VarWrite) {
        if let Some(w) = arg_words.get(idx) {
            push_out_var(w, out);
        }
    }
    for idx in registry.plain_body_arg_indices(cmd, &args) {
        // The word's *content* spelling already has the enclosing braces
        // stripped, so it is the body script text as written.  A body reached
        // through a substitution (`catch $script`) is unknown text and
        // contributes nothing.
        if let Some(body) = arg_words.get(idx).filter(|w| !w.substituted) {
            script_text_out_vars_at(&body.text, registry, out, depth);
        }
    }
}

/// Out-vars assigned by a run of **script text**.
///
/// Shared by [`cmd_substitution_out_vars`]'s `Plain`-body descent (a `catch`
/// script) and the analyser's read-before-set suppression for a
/// [`tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS`] call whose words the
/// lowering left as an opaque barrier (`eval set l2 hello`).
/// Both need the same answer from the same text, so they ask once here.
///
/// Suppress-only: over-collection is safe (it only avoids false warnings),
/// under-collection merely leaves the status quo.
pub(crate) fn script_text_out_vars(body: &str, registry: &CommandRegistry, out: &mut Vec<String>) {
    script_text_out_vars_at(body, registry, out, 0);
}

fn script_text_out_vars_at(
    body: &str,
    registry: &CommandRegistry,
    out: &mut Vec<String>,
    depth: u32,
) {
    // The document's grammar, from the registry's profile — as
    // `defs_from_body_script` does.
    for words in tokenise_command_words(body, LexerConfig::for_profile(registry.profile())) {
        cmd_substitution_out_vars(&words, registry, out, depth + 1);
    }
}

/// Return `true` if *expr* contains at least one command
/// substitution (`[cmd ...]`). Used by CFG lowering to decide
/// whether a branch condition needs a synthetic `<cond>` placeholder
/// for emission-time startCommand wrapping.
#[must_use]
pub fn expr_has_command(expr: &ExprNode) -> bool {
    // Public entry: the top of an expression tree is nesting depth 0; the
    // recursion cap lives in [`expr_has_command_at`].
    expr_has_command_at(expr, 0)
}

fn expr_has_command_at(expr: &ExprNode, depth: u32) -> bool {
    // Native-stack safety net: past the cap, assume "yes, has a
    // command substitution" — the conservative direction, since callers use
    // this to decide whether a branch condition needs a synthetic `<cond>`
    // placeholder / startCommand wrapping; a false `true` only adds a
    // harmless wrapper, never drops a needed one.
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return true;
    }
    match expr {
        ExprNode::Command { .. } => true,
        ExprNode::Binary { left, right, .. } => {
            expr_has_command_at(left, depth + 1) || expr_has_command_at(right, depth + 1)
        }
        ExprNode::Unary { operand, .. } => expr_has_command_at(operand, depth + 1),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            expr_has_command_at(condition, depth + 1)
                || expr_has_command_at(true_branch, depth + 1)
                || expr_has_command_at(false_branch, depth + 1)
        }
        ExprNode::Call { args, .. } => args.iter().any(|a| expr_has_command_at(a, depth + 1)),
        // A `"…"` operand substitutes, so a `[cmd]` in it runs: O126 dropped
        // `set y [expr {"[incr x]"}]` as an unused store, losing the `incr`
        // tclsh 8.6.18 performs (#2227, found in review).
        ExprNode::String { text, .. } => crate::word_subst::quoted_operand_body(text).is_some(),
        ExprNode::Var { text, .. } => crate::word_subst::indexed_operand(text).is_some(),
        ExprNode::Literal { .. } | ExprNode::CompiledWord { .. } | ExprNode::Raw { .. } => false,
    }
}

/// Recursively collect `ExprNode::Command` text from an expression tree.
///
/// Respects short-circuit evaluation: for `&&`/`||`, the RHS is
/// always included (conservative — we do not attempt compile-time
/// constant evaluation).
pub(crate) fn collect_expr_commands(expr: &ExprNode, out: &mut Vec<String>) {
    // Entry point: the top of an expression tree is nesting depth 0; the
    // recursion cap lives in [`collect_expr_commands_at`].
    collect_expr_commands_at(expr, out, 0);
}

#[derive(PartialEq, Eq, Hash)]
pub(crate) struct CommandSurface<'a> {
    pub(crate) source: SurfaceSource<'a>,
    /// Tcl may skip it: it is in the right operand of `&&` or `||`, in a
    /// ternary branch, or in an operand the walk cannot read.
    pub(crate) may_skip: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SurfaceSource<'a> {
    Word(&'a str),
    MathCall { function: &'a str, arity: usize },
}

impl<'a> CommandSurface<'a> {
    fn certain(text: &'a str) -> Self {
        Self {
            source: SurfaceSource::Word(text),
            may_skip: false,
        }
    }

    fn word(&self) -> Option<&'a str> {
        match self.source {
            SurfaceSource::Word(text) => Some(text),
            SurfaceSource::MathCall { .. } => None,
        }
    }
}

/// Source words and expression function calls in statement evaluation order,
/// plus whether the bounded expression walk had to give up.
///
/// This is the shared statement-shape inventory for effect consumers.  It is
/// intentionally conservative: where structured IR does not retain enough
/// word quoting to prove a fragment inert, the fragment is included.  A false
/// positive only widens an effect summary; omitting an executed substitution
/// can make propagation carry a stale value across an arbitrary command.
/// Callers still lex the returned fragments with the active document's
/// [`LexerConfig`] before interpreting command words.
#[derive(PartialEq, Eq, Hash)]
pub(crate) struct EvaluatedCommandSubstitutionSurfaces<'a> {
    pub(crate) surfaces: Vec<CommandSurface<'a>>,
    /// The expression walk exceeded its shared recursion limit.
    pub opaque: bool,
    /// At least one collected surface is conditionally evaluated by Tcl
    /// short-circuit/ternary control flow or by a later `elseif` clause.
    pub conditional: bool,
    /// The first of [`Self::surfaces`] is an assignment's target word, which Tcl
    /// substitutes before the value word.
    pub target: bool,
}

impl<'a> EvaluatedCommandSubstitutionSurfaces<'a> {
    /// The source words and operands, without the function calls.
    pub fn words(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.surfaces.iter().filter_map(CommandSurface::word)
    }
}

/// The variable-name word of an assignment statement, when Tcl substitutes it
/// (a braced name is literal text).
fn substituted_target_word(stmt: &Statement) -> Option<&str> {
    match stmt {
        Statement::AssignConst {
            name,
            name_braced: false,
            ..
        }
        | Statement::AssignExpr {
            name,
            name_braced: false,
            ..
        }
        | Statement::AssignValue {
            name,
            name_braced: false,
            ..
        }
        | Statement::Incr {
            name,
            name_braced: false,
            ..
        } => Some(name),
        _ => None,
    }
}

fn push_command_substitution_text<'a>(text: &'a str, out: &mut Vec<CommandSurface<'a>>) {
    if text.contains('[') {
        out.push(CommandSurface::certain(text));
    }
}

fn expression_substitution_text(operand: &ExprNode) -> Option<&str> {
    match operand {
        ExprNode::Command { text, .. }
        | ExprNode::Raw { text }
        | ExprNode::CompiledWord {
            text,
            braced: false,
        } => text.contains('[').then_some(text),
        ExprNode::String { text, .. } => crate::word_subst::quoted_operand_body(text),
        ExprNode::Var { text, .. } => crate::word_subst::indexed_operand(text),
        _ => None,
    }
}

fn collect_expr_command_surface_refs<'a>(
    expr: &'a ExprNode,
    out: &mut Vec<CommandSurface<'a>>,
    opaque: &mut bool,
    conditional: &mut bool,
    policy: crate::tcl_expr_eval::FoldPolicy,
) {
    use crate::var_refs::ExpressionStep;
    crate::var_refs::visit_expression_steps(expr, policy, &mut |step| match step {
        ExpressionStep::Operand {
            node,
            conditional: optional,
            ..
        } => {
            if let Some(text) = expression_substitution_text(node) {
                let may_skip = optional || matches!(node, ExprNode::Raw { .. });
                out.push(CommandSurface {
                    source: SurfaceSource::Word(text),
                    may_skip,
                });
                *conditional |= may_skip;
            } else if matches!(
                node,
                ExprNode::Binary { .. }
                    | ExprNode::Unary { .. }
                    | ExprNode::Ternary { .. }
                    | ExprNode::Call { .. }
            ) {
                *opaque = true;
            }
        }
        ExpressionStep::MathCall {
            function,
            arity,
            conditional: optional,
        } => {
            out.push(CommandSurface {
                source: SurfaceSource::MathCall { function, arity },
                may_skip: optional,
            });
            *conditional |= optional;
        }
        _ => {}
    });
}

fn collect_control_command_substitution_surfaces<'a>(
    stmt: &'a Statement,
    policy: crate::tcl_expr_eval::FoldPolicy,
    surfaces: &mut Vec<CommandSurface<'a>>,
    opaque: &mut bool,
    conditional: &mut bool,
) {
    match stmt {
        Statement::If { clauses, .. } => {
            for (index, clause) in clauses.iter().enumerate() {
                let before = surfaces.len();
                collect_expr_command_surface_refs(
                    &clause.condition,
                    surfaces,
                    opaque,
                    conditional,
                    policy,
                );
                if index != 0 && surfaces.len() != before {
                    *conditional = true;
                }
            }
        }
        Statement::For { condition, .. } | Statement::While { condition, .. } => {
            collect_expr_command_surface_refs(condition, surfaces, opaque, conditional, policy);
        }
        Statement::Foreach { iterators, .. } => {
            for iterator in iterators {
                if let Some(word) = &iterator.vars_word {
                    push_command_substitution_text(word, surfaces);
                }
                if !iterator.list_braced {
                    push_command_substitution_text(&iterator.list_arg, surfaces);
                }
            }
        }
        Statement::Catch {
            raw_args, tokens, ..
        } => {
            for arg in unbraced_words(raw_args, tokens.as_ref()) {
                push_command_substitution_text(arg, surfaces);
            }
        }
        // The scripts are braced words, which `nested_bodies` gives.
        Statement::Try { handlers, .. } => {
            for word in handlers.iter().flat_map(TryHandler::substituted_words) {
                push_command_substitution_text(word, surfaces);
            }
        }
        Statement::Switch {
            subject,
            subject_braced,
            arms,
            ..
        } => {
            if !subject_braced {
                push_command_substitution_text(subject, surfaces);
            }
            for arm in arms.iter().filter(|arm| !arm.pattern_braced) {
                push_command_substitution_text(&arm.pattern, surfaces);
            }
        }
        _ => {}
    }
}

/// Enumerate every command-substitution-bearing value/expression surface of
/// one IR statement.
///
/// Nested *script bodies* are deliberately excluded: callers already recurse
/// through [`nested_bodies`] with the correct execution namespace.  This
/// helper covers the statement's own evaluated words and expression nodes.
#[must_use]
pub(crate) fn evaluated_command_substitution_surfaces<'a>(
    stmt: &'a Statement,
    registry: &CommandRegistry,
) -> EvaluatedCommandSubstitutionSurfaces<'a> {
    let policy = crate::tcl_expr_eval::FoldPolicy::from_registry(registry);
    let mut surfaces = Vec::new();
    let mut opaque = false;
    let mut conditional = false;
    // Tcl substitutes the target word before the value word, so a
    // `set a([incr i]) 5` runs its `incr` ahead of the store (#2339).
    if let Some(name) = substituted_target_word(stmt) {
        push_command_substitution_text(name, &mut surfaces);
    }
    let target = !surfaces.is_empty();
    match stmt {
        Statement::AssignExpr { expr, .. } | Statement::ExprEval { expr, .. } => {
            collect_expr_command_surface_refs(
                expr,
                &mut surfaces,
                &mut opaque,
                &mut conditional,
                policy,
            );
        }
        Statement::AssignValue { value, .. } => {
            push_command_substitution_text(value, &mut surfaces);
        }
        Statement::Incr { amount, .. } => {
            if let Some(amount) = amount {
                push_command_substitution_text(amount, &mut surfaces);
            }
        }
        Statement::Call {
            command,
            canonical_command,
            args,
            tokens,
            ..
        }
        | Statement::Barrier {
            command,
            canonical_command,
            args,
            tokens,
            ..
        } => {
            let lookup = canonical_command.as_deref().unwrap_or(command.as_str());
            if args.iter().any(|arg| arg.contains('[')) {
                for arg in invoked_word_surfaces(lookup, args, tokens.as_ref(), registry) {
                    push_command_substitution_text(arg, &mut surfaces);
                }
            }
            opaque |= template_escapes_command(lookup, args, tokens.as_ref(), registry);
        }
        Statement::Return {
            value,
            expr,
            braced,
            ..
        } => {
            if !braced && let Some(value) = value {
                push_command_substitution_text(value, &mut surfaces);
            }
            if let Some(expr) = expr {
                collect_expr_command_surface_refs(
                    expr,
                    &mut surfaces,
                    &mut opaque,
                    &mut conditional,
                    policy,
                );
            }
        }
        _ => collect_control_command_substitution_surfaces(
            stmt,
            policy,
            &mut surfaces,
            &mut opaque,
            &mut conditional,
        ),
    }
    EvaluatedCommandSubstitutionSurfaces {
        surfaces,
        opaque,
        conditional,
        target,
    }
}

/// A read or a script among the words Tcl substitutes for a statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WordStep {
    /// A variable, as `$` spells it: `x`, or `x(key)`.
    Read(String),
    /// The script of a `[…]`, which the expression around it may skip.
    Script { text: String, may_skip: bool },
}

impl WordStep {
    pub(crate) fn script(&self) -> Option<&str> {
        match self {
            Self::Script { text, .. } => Some(text),
            Self::Read(_) => None,
        }
    }
}

/// The [`WordStep`]s of `stmt`'s own words, in evaluation order. Empty where
/// a word cannot be read.
#[must_use]
pub(crate) fn statement_word_steps(stmt: &Statement, registry: &CommandRegistry) -> Vec<WordStep> {
    let mut steps = StepWalk::new(registry);
    match stmt {
        Statement::AssignExpr { expr, .. }
        | Statement::ExprEval { expr, .. }
        | Statement::Return {
            expr: Some(expr), ..
        } => {
            if let Some(target) = substituted_target_word(stmt) {
                steps.word(target, false, 0);
            }
            steps.expression(expr, registry);
        }
        Statement::AssignValue { value, .. } => {
            if let Some(target) = substituted_target_word(stmt) {
                steps.word(target, false, 0);
            }
            steps.word(value, false, 0);
        }
        Statement::Call {
            command,
            canonical_command,
            args,
            tokens,
            ..
        }
        | Statement::Barrier {
            command,
            canonical_command,
            args,
            tokens,
            ..
        } => {
            let head = canonical_command.as_deref().unwrap_or(command.as_str());
            steps.word(command, false, 0);
            let evaluated: Vec<&str> =
                invoked_word_surfaces(head, args, tokens.as_ref(), registry).collect();
            for (index, word) in args.iter().enumerate() {
                let braced = tokens
                    .as_ref()
                    .is_some_and(|tokens| tokens.arg_is_braced_literal(index));
                if !braced
                    || evaluated
                        .iter()
                        .any(|text| std::ptr::eq(*text, word.as_str()))
                {
                    steps.word(word, false, 0);
                }
            }
        }
        _ => {
            let surfaces = evaluated_command_substitution_surfaces(stmt, registry);
            for word in surfaces.words() {
                steps.word(word, surfaces.conditional, 0);
            }
        }
    }
    steps.finish()
}

/// The [`WordStep`]s of a branch condition.
#[must_use]
pub(crate) fn expression_word_steps(expr: &ExprNode, registry: &CommandRegistry) -> Vec<WordStep> {
    let mut steps = StepWalk::new(registry);
    steps.expression(expr, registry);
    steps.finish()
}

/// The [`WordStep`]s of the words of every command of `script`, bar those of
/// a script or a literal in braces.
#[must_use]
pub(crate) fn script_word_steps(script: &str, registry: &CommandRegistry) -> Vec<WordStep> {
    let mut steps = StepWalk::new(registry);
    for words in tokenise_command_words(script, steps.config) {
        let args: Vec<&str> = words
            .iter()
            .skip(1)
            .map(|word| word.text.as_str())
            .collect();
        let expressions = words.first().map_or_else(Vec::new, |head| {
            registry.arg_indices_for_role(&head.text, &args, tcl_registry::ArgRole::Expr)
        });
        for (index, word) in words.iter().enumerate() {
            if !word.braced_literal || expressions.iter().any(|&at| at + 1 == index) {
                steps.word(&word.text, false, 0);
            }
        }
    }
    steps.finish()
}

struct StepWalk {
    config: LexerConfig,
    steps: Vec<WordStep>,
    unreadable: bool,
}

impl StepWalk {
    fn new(registry: &CommandRegistry) -> Self {
        Self {
            config: LexerConfig::for_profile(registry.profile()),
            steps: Vec::new(),
            unreadable: false,
        }
    }

    fn finish(self) -> Vec<WordStep> {
        if self.unreadable {
            Vec::new()
        } else {
            self.steps
        }
    }

    fn expression(&mut self, expr: &ExprNode, registry: &CommandRegistry) {
        let policy = crate::tcl_expr_eval::FoldPolicy::from_registry(registry);
        crate::var_refs::visit_expression_steps(expr, policy, &mut |step| {
            let crate::var_refs::ExpressionStep::Operand {
                node, conditional, ..
            } = step
            else {
                return;
            };
            match node {
                ExprNode::Var { text, .. } | ExprNode::Command { text, .. } => {
                    self.word(text, conditional, 0);
                }
                ExprNode::Raw { text } => self.word(text, true, 0),
                ExprNode::CompiledWord {
                    text,
                    braced: false,
                } => self.word(text, conditional, 0),
                ExprNode::String { text, .. } => {
                    if let Some(body) = crate::word_subst::quoted_operand_body(text) {
                        self.word(body, conditional, 0);
                    }
                }
                _ => {}
            }
        });
    }

    /// Add what substituting `text` reads and runs, an array index before the
    /// element it names.
    fn word(&mut self, text: &str, may_skip: bool, depth: u32) {
        if self.unreadable || !text.contains(['[', '$']) {
            return;
        }
        let config = self.config;
        let tokens = crate::word_subst::substituted_text_lexer(text, config).tokenise_all();
        let (Ok(tokens), false) = (tokens, MAX_BRACKET_TEXT_DEPTH.exceeded(depth)) else {
            self.unreadable = true;
            return;
        };
        let source_map = SourceMap::new(text);
        for token in &tokens {
            match token.kind {
                TokenType::Var => {
                    if let Some(index) = crate::word_subst::var_index(text, *token, config) {
                        self.word(&text[index], may_skip, depth + 1);
                    }
                    self.steps
                        .push(WordStep::Read(source_map.token_text(*token).to_owned()));
                }
                TokenType::Cmd => self.steps.push(WordStep::Script {
                    text: source_map.token_text(*token).to_owned(),
                    may_skip,
                }),
                _ => {}
            }
        }
    }
}

fn collect_expr_commands_at(expr: &ExprNode, out: &mut Vec<String>, depth: u32) {
    // Native-stack safety net: walks the `ExprNode` tree, one
    // native frame per level. Past the cap, stop descending — a collector
    // that returns the command texts gathered so far is the safe fallback
    // (substitutions buried deeper than the cap are not collected; never a
    // crash).
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return;
    }
    match expr {
        ExprNode::Command { text, .. } => {
            out.push(text.clone());
        }
        ExprNode::Binary { left, right, .. } => {
            collect_expr_commands_at(left, out, depth + 1);
            collect_expr_commands_at(right, out, depth + 1);
        }
        ExprNode::Unary { operand, .. } => {
            collect_expr_commands_at(operand, out, depth + 1);
        }
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            collect_expr_commands_at(condition, out, depth + 1);
            collect_expr_commands_at(true_branch, out, depth + 1);
            collect_expr_commands_at(false_branch, out, depth + 1);
        }
        ExprNode::Call { args, .. } => {
            for arg in args {
                collect_expr_commands_at(arg, out, depth + 1);
            }
        }
        _ => {}
    }
}

/// Tokenise source text into a flat list of words (single command).
///
/// Split under the document's grammar, taken from the dialect-selected
/// `registry`'s own profile — the same route [`defs_from_body_script`] uses,
/// so one document is tokenised one way whichever harvest asks.
fn tokenise_to_words(source: &str, registry: &CommandRegistry) -> Vec<CommandWord> {
    tokenise_command_words(source, LexerConfig::for_profile(registry.profile()))
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// One word of a tokenised command, in both spellings its consumers need.
///
/// The segmenter's reconstructed word text canonicalises a substitution to its
/// braced spelling (`$x` → `${x}`) and de-braces a braced word (`{s}` → `s`),
/// which is what a name-harvesting caller wants but which erases the
/// distinction that decides whether a word *is* a name: `set {$x} 1` names a
/// variable literally called `$x`.  Carrying the written spelling plus the two
/// quoting facts lets every consumer ask its own question of one tokenisation.
#[derive(Debug, Clone)]
pub(crate) struct CommandWord {
    /// The segmenter's reconstructed word text — `$x` → `${x}`, `{s}` → `s`.
    /// The same spelling [`crate::ir::Statement`] arguments carry, so a
    /// consumer reads one text convention whichever side it arrives from.
    pub text: String,
    /// The word's **verbatim** source spelling, its whole written span — `$x`
    /// stays `$x`.  A delimited word's closer is one past its span (the
    /// inner-end convention), so a braced word reads back as `{s` — enough to
    /// answer "does the name position substitute?", not enough to re-parse.
    pub raw: String,
    /// Some constituent fragment is a `$` / `[` substitution, so the word's
    /// value is not its source text.
    pub substituted: bool,
    /// Tcl `{*}` expands this source word into zero or more argv entries.
    /// This is an argv-shape fact independent of whether the wrapped word
    /// itself substitutes (`{*}$x`) or is literal (`{*}{a b}`).
    pub expanded: bool,
    /// The word is a single brace-quoted token (`{…}`): Tcl leaves its
    /// content literal, so a `$` inside is source text, not a substitution.
    pub braced_literal: bool,
}

impl CommandWord {
    /// A word whose value is exactly `text`.
    pub(crate) fn braced(text: String) -> Self {
        Self {
            raw: text.clone(),
            text,
            substituted: false,
            expanded: false,
            braced_literal: true,
        }
    }

    /// Project this source word into the registry's value-conservative
    /// invocation vocabulary. Expansion takes precedence because it changes
    /// argv shape even when the wrapped value is otherwise literal.
    #[must_use]
    pub(crate) fn invocation_word(&self) -> InvocationWord<'_> {
        if self.expanded {
            InvocationWord::Expanded
        } else if self.substituted {
            InvocationWord::Dynamic
        } else {
            InvocationWord::Literal(&self.text)
        }
    }

    /// The single, statically-known Tcl value contributed by this word.
    #[must_use]
    pub(crate) fn literal(&self) -> Option<&str> {
        self.invocation_word().literal()
    }
}

/// Source-aware projection of variable-cell writes from an invocation.
/// `opaque` means the command can write a variable but Tcl source expansion
/// or substitution prevents naming the target safely.
#[derive(Debug, Default)]
pub(crate) struct VariableWriteEffects {
    /// The cells the commands write or destroy: either ends the value the
    /// place held before them.
    pub names: Vec<String>,
    /// The subset of [`Self::names`] the writing command reads before it
    /// writes (`[incr n]`, `[append s x]`). The store feeding one of these is
    /// *observed*, not overwritten, so a consumer that records the write must
    /// record this read with it or the feeding store looks dead (#2050).
    pub read_names: Vec<String>,
    /// Arrays a computed-key update may observe. Their values are live, and
    /// an update that creates an element can start with no array.
    pub computed_key_reads: Vec<String>,
    pub opaque: bool,
}

/// Source-aware projection of variable-cell reads from an invocation.
/// `opaque` means the command reads a variable whose name substitution
/// prevents naming.
#[derive(Debug, Default)]
pub(crate) struct VariableReadEffects {
    pub names: Vec<String>,
    pub opaque: bool,
}

/// Project the variable cells recursively recovered command substitutions read
/// **by name** — an [`ArgRole::VarRead`](tcl_registry::ArgRole::VarRead) word
/// such as `info exists n` or `array size a`, and a destroyer's target
/// (`unset x`), whose existence the unbind reads.
///
/// The read half of [`variable_write_effects_from_commands`], and needed for
/// the same reason: a store observed only by an existence query looked unread,
/// so `proc p {} {set x 1; if {[info exists x]} {puts yes}}` had `set x 1`
/// removed and stopped printing `yes` (#2132), and one observed only by a
/// nested `[unset x]` was removed until the unset raised.
///
/// A name word whose key alone substitutes (`[info exists a($k)]`) reads the
/// array `a`, which the SSA fans over every element it knows, as it does for
/// `$a($k)`; otherwise `return [info exists a($k)]` left `set a(x) 1` unread
/// (#2268).
#[must_use]
pub(crate) fn variable_read_effects_from_commands<'a>(
    commands: impl IntoIterator<Item = &'a Vec<CommandWord>>,
    registry: &CommandRegistry,
) -> VariableReadEffects {
    let mut out = VariableReadEffects::default();
    for words in commands {
        let Some(head) = words.first() else {
            continue;
        };
        let args: Vec<InvocationWord<'_>> = words
            .iter()
            .skip(1)
            .map(CommandWord::invocation_word)
            .collect();
        let projection = registry
            .variable_read_projection(InvocationWords::structured(head.invocation_word(), &args));
        out.opaque |= projection.opaque_variable_frame;
        let arrays = projection
            .unnamed_argument_indices
            .iter()
            .filter_map(|&index| words.get(index + 1).and_then(computed_key_word_array))
            .map(str::to_owned);
        for name in projection.literal_names.into_iter().chain(arrays) {
            if !out.names.contains(&name) {
                out.names.push(name);
            }
        }
    }
    out
}

/// The array a recovered name word that substitutes reads as a whole: the
/// [`crate::naming::ElementKey::Computed`] array of its spelling.
fn computed_key_word_array(word: &CommandWord) -> Option<&str> {
    crate::naming::element_key(computed_key_word(word)?)?.computed_array()
}

fn computed_key_word(word: &CommandWord) -> Option<&str> {
    (!word.expanded && !word.braced_literal).then_some(word.text.as_str())
}

/// The array an existence query under a computed key observes without
/// raising: `a` for `info exists a($k)`. A key that itself reads that name
/// (`a($a)`, `a([set a])`) raises as any read does before the query runs, so
/// the query then tolerates nothing about it.
pub(crate) fn existence_query_key_array<'q>(
    query: &'q str,
    registry: &tcl_registry::CommandRegistry,
) -> Option<&'q str> {
    let array = crate::naming::element_key(query)?.computed_array()?;
    let (_, key) = crate::naming::split_element_ref(query)?;
    let key_reads_array = crate::var_refs::vars_in_word(key, registry)
        .iter()
        .any(|read| {
            crate::naming::split_element_ref(read).map_or(read.as_str(), |(base, _)| base) == array
        });
    (!key_reads_array).then_some(array)
}

/// The variables a recovered command destroys — the targets of a
/// [`Traits::DESTROYS_VARIABLE`] invocation (`unset x`), which
/// [`variable_read_effects_from_commands`] records as reads of what they
/// observe: an existence read, never a value read.
#[must_use]
pub(crate) fn destroyed_variables(
    words: &[CommandWord],
    registry: &CommandRegistry,
) -> Vec<String> {
    let Some(head) = words.first() else {
        return Vec::new();
    };
    let args: Vec<InvocationWord<'_>> = words
        .iter()
        .skip(1)
        .map(CommandWord::invocation_word)
        .collect();
    let words = InvocationWords::structured(head.invocation_word(), &args);
    let destroys = registry
        .resolve_structured_invocation(words, registry.own_surface_query())
        .resolved()
        .is_some_and(|call| call.semantics.traits.contains(Traits::DESTROYS_VARIABLE));
    if destroys {
        registry.variable_read_projection(words).literal_names
    } else {
        Vec::new()
    }
}

/// The places the recovered `commands` unbind and none of them writes
/// (`[catch {unset x}]`). Each ends unset where the unbind runs and keeps
/// what it held where it does not, so it is undefined wherever its prior
/// version is.
#[must_use]
pub(crate) fn unbind_only_variables<'a>(
    commands: impl IntoIterator<Item = &'a Vec<CommandWord>>,
    registry: &CommandRegistry,
) -> Vec<String> {
    let mut unbound = Vec::new();
    let mut written = Vec::new();
    for words in commands {
        let destroyed = destroyed_variables(words, registry);
        if destroyed.is_empty() {
            written.extend(variable_write_effects_from_commands([words], registry).names);
        } else {
            unbound.extend(destroyed);
        }
    }
    unbound.retain(|name| !written.contains(name));
    unbound.sort();
    unbound.dedup();
    unbound
}

/// The names `commands` unset.
pub(crate) fn destroyed_by_commands<'a>(
    commands: impl IntoIterator<Item = &'a Vec<CommandWord>>,
    registry: &CommandRegistry,
) -> Vec<String> {
    commands
        .into_iter()
        .flat_map(|words| destroyed_variables(words, registry))
        .collect()
}

/// The variables a command reads before it writes them, under a name that only
/// a literal expansion spells: `n` in `[incr {*}{n 3}]`. The write stays opaque.
fn names_read_in_expansions(words: &[CommandWord], registry: &CommandRegistry) -> Vec<String> {
    if !words.iter().any(|word| word.expanded) {
        return Vec::new();
    }
    let rules = tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile());
    let mut spread = Vec::new();
    for word in words {
        if !word.expanded {
            spread.push(word.clone());
            continue;
        }
        let elements = (!word.substituted).then(|| rules.split_list(&word.text).ok());
        let Some(elements) = elements.flatten() else {
            return Vec::new();
        };
        let elements = elements.into_iter().map(std::borrow::Cow::into_owned);
        spread.extend(elements.map(CommandWord::braced));
    }
    let Some((head, args)) = spread.split_first() else {
        return Vec::new();
    };
    let args: Vec<_> = args.iter().map(CommandWord::invocation_word).collect();
    registry
        .variable_write_projection(InvocationWords::structured(head.invocation_word(), &args))
        .read_before_write_names
}

/// Project variable writes from recursively recovered command substitutions.
#[must_use]
pub(crate) fn variable_write_effects_from_commands<'a>(
    commands: impl IntoIterator<Item = &'a Vec<CommandWord>>,
    registry: &CommandRegistry,
) -> VariableWriteEffects {
    let mut out = VariableWriteEffects::default();
    for words in commands {
        let Some(head) = words.first() else {
            continue;
        };
        let args: Vec<InvocationWord<'_>> = words
            .iter()
            .skip(1)
            .map(CommandWord::invocation_word)
            .collect();
        let projection = registry
            .variable_write_projection(InvocationWords::structured(head.invocation_word(), &args));
        out.opaque |= projection.opaque_variable_frame;
        // A read-modify-write through a computed key may observe any element
        // of the array. Keep the opaque write while recording that read.
        for index in projection.unnamed_read_before_write_indices {
            if let Some(array) = words
                .get(index + 1)
                .and_then(computed_key_word)
                .and_then(crate::naming::source_element_key)
                .and_then(crate::naming::ElementKey::computed_array)
                && !out.computed_key_reads.iter().any(|name| name == array)
            {
                out.computed_key_reads.push(array.to_owned());
            }
        }
        let spelled = projection
            .read_before_write_names
            .into_iter()
            .chain(names_read_in_expansions(words, registry));
        for name in spelled {
            if !out.read_names.contains(&name) {
                out.read_names.push(name);
            }
        }
        // A conditional writer (`regexp`, `scan`, `binary scan`) leaves each
        // target it does not reach as it was, so the store feeding one is
        // observed, not overwritten: the nested twin of the SSA's rule for
        // the same commands as statements. `set v d; if {[regexp {(x)} $s
        // -> v]} {…}; puts $v` prints `d` when nothing matches, and without
        // the read `set v d` was deleted as a dead store (#2051).
        // `array set` fails on a scalar, so it observes that store too.
        if carries(
            words,
            Traits::CONDITIONAL_VARIABLE_WRITE | Traits::WHOLE_ARRAY_ARG,
            registry,
        ) {
            for name in &projection.literal_names {
                if !out.read_names.contains(name) {
                    out.read_names.push(name.clone());
                }
            }
        }
        for name in projection.literal_names {
            if !out.names.contains(&name) {
                out.names.push(name);
            }
        }
        // A loop over nothing, a handler not taken and a key not found leave
        // the variable as it was, so the store before the command is read.
        let bound = bound_variables(words, registry);
        out.opaque |= bound.is_none();
        for name in bound.unwrap_or_default() {
            if !out.read_names.contains(&name) {
                out.read_names.push(name.clone());
            }
            if !out.names.contains(&name) {
                out.names.push(name);
            }
        }
        // An unbind ends the value its target held, so it defines the place
        // as the statement form does, after reading its existence: `set x 1;
        // puts [unset x]; puts $x` raises, and the store stays. A computed
        // target is the dynamic-name owner's, as for the statement form.
        for name in destroyed_variables(words, registry) {
            if !out.read_names.contains(&name) {
                out.read_names.push(name.clone());
            }
            if !out.names.contains(&name) {
                out.names.push(name);
            }
        }
    }
    out
}

/// The variables a recovered command binds around the script it runs: a
/// loop's, a `try` handler's, those `dict update` names. `None` where the
/// words do not say: a list that substitutes, or the keys of `dict with`.
pub(crate) fn bound_variables(
    words: &[CommandWord],
    registry: &CommandRegistry,
) -> Option<Vec<String>> {
    let Some(head) = words.first().and_then(CommandWord::literal) else {
        return Some(Vec::new());
    };
    // A handler's names are its clause's, not a loop's.
    if registry
        .get(head)
        .is_some_and(|spec| spec.lowering_hook == Some(LoweringHookId::Try))
    {
        let texts: Vec<&str> = words[1..]
            .iter()
            .map(CommandWord::literal)
            .collect::<Option<_>>()?;
        let invocation =
            registry.try_control_invocation(head, &texts, registry.own_surface_query())?;
        return Some(
            invocation
                .clauses
                .into_iter()
                .flat_map(|clause| clause.variable_names)
                .map(std::borrow::Cow::into_owned)
                .filter(|name| !name.is_empty())
                .collect(),
        );
    }
    let args: Vec<InvocationWord<'_>> = words[1..]
        .iter()
        .map(CommandWord::invocation_word)
        .collect();
    let role = ArgRole::LoopVarList;
    let Some(lists) =
        registry.arg_indices_for_role_words(head, InvocationArguments::structured(&args), role)
    else {
        return (!registry.may_have_arg_role(head, role)).then(Vec::new);
    };
    if lists.is_empty() {
        let texts: Vec<String> = words[1..].iter().map(|word| word.text.clone()).collect();
        return crate::value_transfer::dict_body_operand(registry, head, &texts)
            .is_none()
            .then(Vec::new);
    }
    let rules = tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile());
    let mut names = Vec::new();
    for index in lists {
        let list = rules.split_list(words.get(index + 1)?.literal()?).ok()?;
        names.extend(
            list.iter()
                .filter(|name| !name.is_empty())
                .map(ToString::to_string),
        );
    }
    Some(names)
}

/// The variables `embedded` only binds around scripts, where nothing shows
/// that the script runs: a `foreach` over a list that may be empty.
pub(crate) fn variables_a_loop_may_leave(
    embedded: &EvaluatedCommandSubstitutions,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let mut left = BTreeSet::new();
    let mut stored = BTreeSet::new();
    for (at, words) in embedded.all_commands().enumerate() {
        let bound = bound_variables(words, registry).unwrap_or_default();
        if !embedded.is_in_body(at) && loops_over_an_element(words, registry) {
            stored.extend(bound);
        } else {
            left.extend(bound);
        }
        let Some((head, args)) = words.split_first() else {
            continue;
        };
        let args: Vec<_> = args.iter().map(CommandWord::invocation_word).collect();
        let written = InvocationWords::structured(head.invocation_word(), &args);
        stored.extend(registry.variable_write_projection(written).literal_names);
    }
    left.retain(|name| !stored.contains(name));
    left
}

/// Whether `words` are a `foreach` or an `lmap` with a list that has an
/// element.
fn loops_over_an_element(words: &[CommandWord], registry: &CommandRegistry) -> bool {
    let hook = words
        .first()
        .and_then(CommandWord::literal)
        .and_then(|head| registry.get(head)?.lowering_hook);
    if !matches!(hook, Some(LoweringHookId::Foreach | LoweringHookId::Lmap)) {
        return false;
    }
    let rules = tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile());
    words[1..].as_chunks().0.iter().any(|[_, list]| {
        list.literal()
            .and_then(|list| rules.split_list(list).ok())
            .is_some_and(|list| !list.is_empty())
    })
}

/// Whether the invocation `words` name (a subcommand's included, `binary
/// scan`'s) carries any of `traits`, resolved over its literal words.
fn carries(words: &[CommandWord], traits: Traits, registry: &CommandRegistry) -> bool {
    let Some(head) = words.first().and_then(CommandWord::literal) else {
        return false;
    };
    let args: Vec<&str> = words[1..]
        .iter()
        .map(|word| word.literal().unwrap_or_default())
        .collect();
    registry
        .invocation_traits(head, &args, registry.own_surface_query())
        .intersects(traits)
}

/// Tokenise source text into a list of commands, each a list of words.
///
/// One splitter, one dialect: this is
/// [`crate::segmenter::segment_commands_with_offset_and_config`] mapped onto
/// the four facts the name-harvesting consumers ask for.  `config` decides
/// where the word boundaries fall — `{*}` expands only where the dialect has
/// it (never under Tcl 8.4 or iRules), and only iRules treats `}{` as a word
/// separator, so `cmd {a}{b}` is two words in Tcl and three in an iRule.  A
/// second, differently-configured tokenisation would disagree with the IR
/// about *which* argument sits in a variable-name position, which is a wrong
/// fact rather than a coarse one for a caller such as
/// [`crate::dynamic_names`].
///
/// Many passes ask for the same text, so the last answers are kept
/// ([`crate::read_scripts::text_commands`]).
pub(crate) fn tokenise_command_words(source: &str, config: LexerConfig) -> Vec<Vec<CommandWord>> {
    let commands = text_commands(source, config);
    commands.iter().map(|words| Vec::clone(words)).collect()
}

/// [`tokenise_command_words`], for [`crate::read_scripts`] to keep.
pub(crate) fn tokenise_command_words_afresh(
    source: &str,
    config: LexerConfig,
) -> Vec<Rc<Vec<CommandWord>>> {
    let sm = SourceMap::new(source);
    crate::segmenter::segment_commands_with_offset_and_config(source, 0, config)
        .iter()
        .filter(|command| !command.argv.is_empty())
        .map(|command| {
            let tokens = CommandTokens::from_segmented(&sm, config, command);
            Rc::new(command_words(&sm, command, &tokens))
        })
        .collect()
}

/// Where one recovered command sits in [`EvaluatedCommandSubstitutions`]'
/// inventories, in the order the walk met it.
#[derive(Clone, Copy)]
enum CommandSubstitutionIndex {
    /// An index into [`EvaluatedCommandSubstitutions::commands`].
    Ordinary(usize),
    /// An index into [`EvaluatedCommandSubstitutions::in_frame_commands`].
    InFrame(usize),
}

/// Registry/dialect-shaped command invocations recovered from every evaluated
/// `[...]` surface owned by one statement.
#[derive(Default)]
pub(crate) struct EvaluatedCommandSubstitutions {
    /// Commands in evaluation order within each recovered bracket script.
    pub commands: Vec<Rc<Vec<CommandWord>>>,
    /// Commands reached only by descending into a brace-quoted word the
    /// callee evaluates **in this frame**: an expression — the `[incr x]` of
    /// `puts [expr {$x + [incr x]}]` — or a protected script, the body of a
    /// `catch` — the `incr x` of `[catch {incr x}]`.
    ///
    /// Kept apart from [`Self::commands`] because an earlier operand or
    /// command may stop them. A consumer asking what a statement writes, or
    /// which procedures it calls, wants both ([`Self::all_commands`]).
    pub in_frame_commands: Vec<Rc<Vec<CommandWord>>>,
    /// The commands of [`Self::in_frame_commands`] reached inside a protected
    /// script (the body of a `catch` or a `try`) or a body (an `if` arm, a
    /// loop body, a `subst` region), with the substitutions and expression
    /// words in it, and those in an operand that `expr` may skip. An earlier
    /// error, or a clause or operand not taken, may skip each: a
    /// write among them may not happen, and the place keeps what it held.
    pub protected_commands: Vec<Rc<Vec<CommandWord>>>,
    /// The brace-quoted words themselves — the text of each `{$x + [incr x]}`
    /// or `{incr x; puts $y}` a recovered command evaluates in this frame,
    /// which is where the variable reads of that word sit: no command word of
    /// [`Self::in_frame_commands`] holds them.
    pub in_frame_texts: Vec<String>,
    /// Indices into both inventories in the order the shared walk evaluates
    /// them. Keeping the classifications separate must not move an earlier
    /// expression's nested invocation after a later sibling substitution.
    evaluation_order: Vec<CommandSubstitutionIndex>,
    /// The commands, by position in [`Self::all_commands`], that a script
    /// runs after one that never completes normally, with the head of
    /// that one as written: they run only where the head names something else.
    pub behind_exit: std::collections::BTreeMap<usize, String>,
    /// The positions in that order of the commands inside a body. The body's
    /// own command may bind a name no command here shows (`dict with`), so
    /// what one of these reads by name is live and never a read before set.
    in_body: BTreeSet<usize>,
    /// The positions in that order of the commands whose `break` or
    /// `continue` a command around them takes: a loop body, the script of a
    /// `catch`.
    jump_held: BTreeSet<usize>,
    /// A malformed fragment, a recursion-limit hit, or a script whose text is
    /// not known (`[catch $script]`) prevented complete recovery.
    pub opaque: bool,
    /// The scripts a constructor builds (`catch [list puts $x]`), where the walk
    /// was given a [`ScriptBuilder`]. Their commands are not among these.
    pub(crate) built: Vec<String>,
    /// How many of the commands, first in [`Self::all_commands`], an
    /// assignment's target word runs, ahead of its value word.
    in_target: usize,
}

impl EvaluatedCommandSubstitutions {
    /// About how many bytes this holds, without the words it shares.
    pub(crate) fn bytes(&self) -> usize {
        let texts = self.in_frame_texts.iter().map(|text| text.len() + size_of::<String>());
        size_of::<Self>()
            + texts.sum::<usize>()
            + 48 * (self.evaluation_order.len() + self.protected_commands.len())
    }

    /// Keep the `script` a constructor builds, or note that one is not known.
    fn add_built(&mut self, script: Option<String>) {
        self.opaque |= script.is_none();
        self.built.extend(script);
    }

    /// Mark the commands recovered from position `first` on as ones Tcl may skip.
    fn protect_from(&mut self, first: usize) {
        for index in &self.evaluation_order[first..] {
            let words = match *index {
                CommandSubstitutionIndex::Ordinary(at) => &self.commands[at],
                CommandSubstitutionIndex::InFrame(at) => &self.in_frame_commands[at],
            };
            self.protected_commands.push(Rc::clone(words));
        }
    }

    /// Record `words`, reached as `reach` says, after every command the walk
    /// met before it.
    fn record(
        &mut self,
        reach: Reach,
        context: &SubstitutionWalkContext<'_>,
        words: Rc<Vec<CommandWord>>,
    ) {
        if context.reach.in_body {
            self.in_body.insert(self.evaluation_order.len());
        }
        if context.holds_jumps {
            self.jump_held.insert(self.evaluation_order.len());
        }
        if reach == Reach::Statement {
            self.evaluation_order
                .push(CommandSubstitutionIndex::Ordinary(self.commands.len()));
            self.commands.push(words);
            return;
        }
        if reach == Reach::Protected {
            self.protected_commands.push(Rc::clone(&words));
        }
        self.evaluation_order
            .push(CommandSubstitutionIndex::InFrame(
                self.in_frame_commands.len(),
            ));
        self.in_frame_commands.push(words);
    }

    /// Every command the statement may run, whether or not it took an in-frame
    /// word to reach, in Tcl evaluation order.
    pub(crate) fn all_commands(&self) -> impl Iterator<Item = &Vec<CommandWord>> {
        self.evaluation_order.iter().map(|index| match *index {
            CommandSubstitutionIndex::Ordinary(index) => &*self.commands[index],
            CommandSubstitutionIndex::InFrame(index) => &*self.in_frame_commands[index],
        })
    }

    /// Whether the command at `position` in [`Self::all_commands`] is inside a
    /// body.
    pub(crate) fn is_in_body(&self, position: usize) -> bool {
        self.in_body.contains(&position)
    }

    /// The commands of [`Self::all_commands`] whose `break` or `continue`
    /// leaves the statement.
    pub(crate) fn jumping_commands(&self) -> impl Iterator<Item = &Vec<CommandWord>> {
        self.all_commands()
            .enumerate()
            .filter(|(position, _)| !self.jump_held.contains(position))
            .map(|(_, words)| words)
    }

    /// Whether a command inside a body writes a name, or a command binds one
    /// for the body it runs.
    pub(crate) fn writes_in_body(&self, registry: &CommandRegistry) -> bool {
        let commands = self.all_commands().enumerate();
        let mut words = self.all_commands();
        words.any(|words| bound_variables(words, registry).is_some_and(|names| !names.is_empty()))
            || !variable_write_effects_from_commands(
                commands.filter_map(|(at, words)| self.is_in_body(at).then_some(words)),
                registry,
            )
            .names
            .is_empty()
    }

    /// Whether any of the commands writes a name.
    pub(crate) fn writes(&self, registry: &CommandRegistry) -> bool {
        !variable_write_effects_from_commands(self.all_commands(), registry)
            .names
            .is_empty()
    }

    /// [`Self::all_commands`], each flagged when it is reached only through a
    /// brace-quoted word the callee evaluates in this frame (an expression or
    /// a protected script), where an earlier operand or command may stop it.
    pub(crate) fn all_commands_flagging_in_frame(
        &self,
    ) -> impl Iterator<Item = (&Vec<CommandWord>, bool)> {
        self.evaluation_order.iter().map(|index| match *index {
            CommandSubstitutionIndex::Ordinary(index) => (&*self.commands[index], false),
            CommandSubstitutionIndex::InFrame(index) => (&*self.in_frame_commands[index], true),
        })
    }

    /// Whether the statement's target word runs a command before its value
    /// word is substituted (`set a([incr i]) v`).
    pub(crate) fn runs_in_target_word(&self) -> bool {
        self.in_target > 0
    }
}

/// Recover the commands executed by `[...]` substitutions in `stmt` using the
/// exact lexer grammar selected for its registry profile.
///
/// This is effect analysis, so failure widens through [`Self::opaque`] rather
/// than being interpreted as an empty command list.  Dynamic/substituted heads
/// remain represented by [`CommandWord::substituted`]; consumers decide which
/// state domain that unknown identity invalidates.
#[must_use]
pub(crate) fn evaluated_command_substitutions(
    stmt: &Statement,
    registry: &CommandRegistry,
) -> Rc<EvaluatedCommandSubstitutions> {
    evaluated_command_substitutions_with_replay(stmt, registry, None, None, None)
}

/// [`evaluated_command_substitutions`], splitting only text `read` has not.
#[must_use]
pub(crate) fn evaluated_command_substitutions_reading(
    stmt: &Statement,
    registry: &CommandRegistry,
    read: Option<&ReadScripts>,
) -> Rc<EvaluatedCommandSubstitutions> {
    evaluated_command_substitutions_with_replay(stmt, registry, read, None, None)
}

/// [`evaluated_command_substitutions`] for a question about the whole module,
/// where a template that is run-time data (`subst $text`) counts as text and
/// not as code out of sight.
#[must_use]
pub(crate) fn evaluated_command_substitutions_but_templates(
    stmt: &Statement,
    registry: &CommandRegistry,
) -> Rc<EvaluatedCommandSubstitutions> {
    let surfaces = evaluated_command_substitution_surfaces(stmt, registry);
    let context = SubstitutionWalkContext {
        trusts_templates: true,
        ..SubstitutionWalkContext::at_statement(registry, None)
    };
    walk_surfaces_in(&surfaces, context)
}

/// [`evaluated_command_substitutions`] with a caller-supplied head resolver.
///
/// A caller holding the module's command bindings can answer *which command a
/// recovered head actually reaches*, which the registry alone cannot: after
/// `interp alias {} e {} expr`, `[e {$x + [incr x]}]` runs `expr` on a word
/// the raw spelling `e` has no role for, and the `[incr x]` in it was missed.
/// Callers without bindings pass `None` and get the raw spelling, as before.
#[must_use]
pub(crate) fn evaluated_command_substitutions_with_heads(
    stmt: &Statement,
    registry: &CommandRegistry,
    heads: Option<EmbeddedHeadResolver<'_>>,
) -> Rc<EvaluatedCommandSubstitutions> {
    evaluated_command_substitutions_with_replay(stmt, registry, None, heads, None)
}

/// Recover invocations while replaying each completed command before the next
/// head's expression roles are queried. Both callbacks share the caller's
/// binding state, so earlier alias transitions affect later descent.
#[must_use]
pub(crate) fn evaluated_command_substitutions_with_replay(
    stmt: &Statement,
    registry: &CommandRegistry,
    read: Option<&ReadScripts>,
    heads: Option<EmbeddedHeadResolver<'_>>,
    observe: Option<EmbeddedCommandObserver<'_>>,
) -> Rc<EvaluatedCommandSubstitutions> {
    let surfaces = evaluated_command_substitution_surfaces(stmt, registry);
    walk_surfaces(&surfaces, registry, read, heads, observe)
}

/// The command a recovered substitution head reaches, and the words an alias
/// chain prepends ahead of the ones written at the call site.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ResolvedEmbeddedHead {
    /// The spelling whose registry descriptor answers for this call.
    pub command: String,
    /// Arguments the alias chain supplies before the written ones, which
    /// shift every written word's index in the callee's own argv.
    pub prepended: Vec<String>,
}

/// Resolves a recovered substitution's head. `None` for a spelling with no
/// single statically known registry-backed target — the raw spelling is then
/// used, exactly as when no resolver is supplied.
pub(crate) type EmbeddedHeadResolver<'a> = &'a dyn Fn(&str) -> Option<ResolvedEmbeddedHead>;
/// The text of the script a word such as `[list puts $x]` builds.
pub(crate) type ScriptBuilder<'a> = &'a dyn Fn(&str) -> Option<String>;
/// Observes a completed command and how the statement reaches it.
pub(crate) type EmbeddedCommandObserver<'a> = &'a dyn Fn(&Rc<Vec<CommandWord>>, CommandReach);

/// How a statement reaches a command one of its substitutions runs.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CommandReach {
    /// Control flow inside the statement may skip the command.
    pub(crate) may_skip: bool,
    /// The command is inside a script other than a protected one
    /// ([`EvaluatedCommandSubstitutions::is_in_body`]).
    pub(crate) in_body: bool,
}

#[derive(Clone, Copy)]
struct SubstitutionWalkContext<'a> {
    config: LexerConfig,
    registry: &'a CommandRegistry,
    read: Option<&'a ReadScripts>,
    heads: Option<EmbeddedHeadResolver<'a>>,
    observe: Option<EmbeddedCommandObserver<'a>>,
    /// How the statement reaches the commands here.
    reach: CommandReach,
    /// Inside a script whose `break` and `continue` its command takes.
    holds_jumps: bool,
    /// A `subst` template that is run-time data is taken to run no command.
    trusts_templates: bool,
    built: Option<ScriptBuilder<'a>>,
}

impl<'a> SubstitutionWalkContext<'a> {
    fn at_statement(
        registry: &'a CommandRegistry,
        heads: Option<EmbeddedHeadResolver<'a>>,
    ) -> Self {
        Self {
            config: registry
                .profile()
                .map_or_else(LexerConfig::default, |profile| {
                    LexerConfig::from_grammar(profile.grammar)
                }),
            registry,
            read: None,
            heads,
            observe: None,
            reach: CommandReach::default(),
            holds_jumps: false,
            trusts_templates: false,
            built: None,
        }
    }

    /// The script `word` builds, for the word of a script whose text is not
    /// written.
    fn built_script(&self, word: Option<&CommandWord>) -> Option<String> {
        let word = word.filter(|word| !word.expanded)?;
        self.built.and_then(|built| built(&word.text))
    }

    fn commands(&self, script: &str) -> SplitCommands {
        match self.read {
            Some(read) => read.commands(script, self.config),
            None => text_commands(script, self.config),
        }
    }
}

/// Where a recovered command runs, relative to the statement whose
/// substitutions the walk recovers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// A substitution the statement runs itself.
    Statement,
    /// A word a recovered command evaluates in this frame: an expression.
    InFrame,
    /// A protected script, or a word or substitution inside one.
    Protected,
}

/// Recovers the commands `text`'s substitutions run, in evaluation order,
/// the ones in the index of a `$name(index)` included (#3295).
fn walk_text(
    text: &str,
    context: &SubstitutionWalkContext<'_>,
    depth: u32,
    reach: Reach,
    out: &mut EvaluatedCommandSubstitutions,
) {
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        out.opaque = true;
        return;
    }
    // Such text runs nothing and cannot fail to lex.
    if !text.contains(['[', '$', '{', '"']) {
        return;
    }
    let Some(substitutions) = text_substitutions(text, context.config) else {
        out.opaque = true;
        return;
    };
    for substitution in substitutions.iter() {
        let inner = &text[substitution.text.clone()];
        match substitution.kind {
            SubstitutionKind::Index => {
                let first = out.evaluation_order.len();
                walk_text(inner, context, depth + 1, reach, out);
                if context.reach.may_skip && reach != Reach::Protected {
                    out.protect_from(first);
                }
            }
            SubstitutionKind::Expression => {
                let reach = match reach {
                    Reach::Protected => Reach::Protected,
                    Reach::Statement | Reach::InFrame => Reach::InFrame,
                };
                FrameExpressionWalk {
                    context,
                    depth,
                    reach,
                }
                .walk(inner, out);
            }
            SubstitutionKind::Command => {
                for words in context.commands(inner).iter() {
                    walk_recovered_command(words, context, depth, reach, out);
                }
            }
        }
    }
}

fn walk_recovered_command(
    words: &Rc<Vec<CommandWord>>,
    context: &SubstitutionWalkContext<'_>,
    depth: u32,
    reach: Reach,
    out: &mut EvaluatedCommandSubstitutions,
) {
    // Tcl substitutes each word before dispatching its enclosing command.
    for word in words.iter() {
        if !word.braced_literal {
            walk_text(&word.text, context, depth + 1, reach, out);
        }
    }
    walk_in_frame_words(words, context, (depth, reach == Reach::Protected), out);
    if let Some(observe) = context.observe {
        observe(words, context.reach);
    }
    out.record(reach, context, Rc::clone(words));
}

/// The argument indices `lookup` evaluates **as an expression in this frame**,
/// as indices into its own argv-minus-head.
///
/// The single owner of that question, shared by the two walks that ask it: the
/// variable-effect walk ([`walk_in_frame_words`]) and the call-site walk
/// ([`crate::word_subst::lifted_calls_with_registry`]). The two disagreeing
/// about which commands a statement runs is what let `return [expr {[fact …]}]`
/// hide a recursive call from the caller-evidence scan (#2118).
///
/// Two shapes reach the same expression, and both come from the registry
/// rather than from the spelling `expr`:
///
/// * a single [`tcl_registry::ArgRole::Expr`] word — `[expr {$x + 1}]`;
/// * every word of a command that
///   [concatenates its arguments into one expression](tcl_registry::Traits::EXPR_CONCATENATES_ARGS).
///   `expr 1 + {[incr x]}` joins its words into `1 + [incr x]` and then
///   parses *that*, so the braced word's `[…]` runs: tclsh 8.6.18 and
///   9.0.4 both print `3` then `2` for
///   `set x 1; puts [expr 1 + {[incr x]}]; puts $x`.
///
/// Only `Expr` is named, never `Body`: a body word runs in this frame too but
/// may bind names of its own, which a flat command list cannot represent.
///
/// Read through the document's command *surface*, not the bare catalogue: a
/// `# tcl-lsp: stub myexpr {value:expr}` declares an expression word exactly
/// as a shipped command does, and lowering honours that role, so `myexpr
/// {[id 9]}` runs the call it holds. A declaration only ever *adds* a role
/// position, so this can widen the answer and never narrow it.
pub(crate) fn in_frame_expression_arg_indices(
    lookup: &str,
    args: &[&str],
    surface: &tcl_registry::model::DocumentCommandSurface<'_>,
) -> Vec<usize> {
    let mut descend: Vec<usize> =
        surface.arg_indices_for_role(lookup, args, tcl_registry::ArgRole::Expr);
    if surface.commands().get(lookup).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::EXPR_CONCATENATES_ARGS)
    }) {
        descend.extend(0..args.len());
    }
    descend.sort_unstable();
    descend.dedup();
    descend
}

/// Recover the written substitutions in one expression using expression
/// token boundaries. A braced expression operand is literal, while a quoted
/// operand substitutes brackets even when they are surrounded by braces.
pub(crate) fn expression_substitution_tokens(
    expression: &str,
    base: u32,
    registry: Option<&CommandRegistry>,
    config: LexerConfig,
) -> Option<Vec<tcl_lexer::Token>> {
    use tcl_lexer::{ExprTokenType, Token};

    let profile = registry
        .and_then(CommandRegistry::profile)
        .unwrap_or_else(tcl_dialect::DialectProfile::plain_tcl);
    let (tokens, incomplete) = tcl_lexer::tokenise_expr_checked_for_profile(expression, profile);
    if incomplete {
        return None;
    }
    let mut substitutions = Vec::new();
    for token in tokens {
        let start = base + token.start;
        let end = base + token.end;
        match token.kind {
            ExprTokenType::Command => substitutions.push(Token::with_content_offset(
                TokenType::Cmd,
                Span::new(start, end),
                1,
            )),
            ExprTokenType::Variable => substitutions.push(Token::with_content_offset(
                TokenType::Var,
                Span::new(start, end + 1),
                if token.text.starts_with("${") { 2 } else { 1 },
            )),
            ExprTokenType::String if token.text.starts_with('"') => {
                for mut inner in tcl_lexer::Lexer::with_config(&token.text, config)
                    .tokenise_all()
                    .ok()?
                {
                    if matches!(inner.kind, TokenType::Cmd | TokenType::Var) {
                        inner.span =
                            Span::new(start + inner.span.start(), start + inner.span.end());
                        substitutions.push(inner);
                    }
                }
            }
            _ => {}
        }
    }
    Some(substitutions)
}

/// Descend the brace-quoted words a recovered command evaluates **in this
/// frame**: an expression, and a protected script.
///
/// The word lexer is right to stop at `{…}` — the *command* parser
/// substitutes nothing there — but `expr` re-parses that text as an
/// expression, and a `[…]` in it is a substitution the statement really
/// runs. `puts [expr {$x + [incr x]}]` writes `x` exactly as
/// `puts [incr x]` does, and without this descent the write was invisible
/// and O102 forwarded a stale literal across it (#2141).
///
/// Which words are an expression is [`in_frame_expression_arg_indices`]' to
/// answer; this walks the brace-quoted ones among them.
///
/// A script the call's clause plan places as protected
/// ([`tcl_registry::ClauseTiming::Protected`]: the body of `catch` and of
/// `try`) runs once in this frame whatever it does, and its completion is
/// observed rather than propagated, so what it writes and reads is the
/// statement's: `set c [catch {incr x}]` writes `x`, and an `if` that reads
/// it was folded on the value `x` held before (#2231). Its commands are
/// descended, and their own protected scripts and expression words with
/// them, where the script is known text: brace-quoted, or a quoted or bare
/// word that substitutes nothing (`[catch "incr x"]`). A script that is
/// run-time data (`[catch $script]`) is unreadable, and the walk is marked
/// [`EvaluatedCommandSubstitutions::opaque`]. A body that may run zero or
/// many times in this frame is descended in the same way (#3271); one that
/// runs in another frame is left. What the walk reaches inside such a
/// script, or inside a word of a command `in_protected` says
/// is in one, is also [`EvaluatedCommandSubstitutions::protected_commands`].
fn walk_in_frame_words(
    words: &[CommandWord],
    context: &SubstitutionWalkContext<'_>,
    (depth, in_protected): (u32, bool),
    out: &mut EvaluatedCommandSubstitutions,
) {
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        out.opaque = true;
        return;
    }
    let Some(head) = words.first().and_then(CommandWord::literal) else {
        return;
    };
    let resolved = context.heads.and_then(|resolve| resolve(head));
    let unresolved = context.heads.is_some() && resolved.is_none();
    let (lookup, prepended) = resolved.as_ref().map_or((head, [].as_slice()), |target| {
        (target.command.as_str(), target.prepended.as_slice())
    });
    // The callee's own argv: whatever an alias chain prepends, then the
    // words written here. Every role index the registry answers with is
    // an index into *that*, so a written word sits at `index - shift`.
    let shift = prepended.len();
    let mut args: Vec<&str> = prepended.iter().map(String::as_str).collect();
    args.extend(
        words
            .iter()
            .skip(1)
            .map(|word| word.literal().unwrap_or("")),
    );

    // The variable-effect walk is reached from consumers that hold only a
    // catalogue, so it asks the same owner with no declarations attached.
    let surface = tcl_registry::model::DocumentCommandSurface::new(context.registry, None);
    let indices = in_frame_expression_arg_indices(lookup, &args, &surface);
    let substitutes = surface
        .commands()
        .get(lookup)
        .is_some_and(|spec| spec.traits.contains(Traits::PERFORMS_SUBSTITUTION));
    out.opaque |= substitutes
        && words
            .iter()
            .skip(1)
            .any(|word| !word.braced_literal && has_escaped_bracket(&word.raw));
    let concatenated = surface.commands().get(lookup).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::EXPR_CONCATENATES_ARGS)
    });
    let joined = concatenated.then(|| args.join(" "));
    let dynamic_join = concatenated && words.iter().skip(1).any(|word| word.literal().is_none());
    let reach = if in_protected {
        Reach::Protected
    } else {
        Reach::InFrame
    };
    let analysis = FrameExpressionWalk {
        context,
        depth,
        reach,
    };
    if let Some(text) = joined.filter(|_| {
        !dynamic_join && (shift > 0 || words.iter().skip(1).any(|word| word.braced_literal))
    }) {
        if !indices.is_empty() {
            analysis.walk(&text, out);
            out.in_frame_texts.push(text);
        }
    } else {
        for index in indices {
            // A prepended word is a value, as a braced one is. Unbraced words
            // already substituted before the call.
            let text = match index.checked_sub(shift) {
                None => prepended.get(index).map(String::as_str),
                Some(index) => words
                    .get(index + 1)
                    .filter(|word| word.braced_literal)
                    .map(|word| word.text.as_str()),
            };
            let Some(text) = text else {
                continue;
            };
            if dynamic_join {
                let conditional = SubstitutionWalkContext {
                    reach: CommandReach {
                        may_skip: true,
                        ..context.reach
                    },
                    ..*context
                };
                walk_text(text, &conditional, depth + 1, reach, out);
            } else {
                analysis.walk(text, out);
            }
            out.in_frame_texts.push(text.to_owned());
        }
    }

    walk_frame_scripts(
        words,
        (lookup, &args, shift, unresolved),
        context,
        (depth, reach),
        out,
    );
}

struct FrameExpressionWalk<'a> {
    context: &'a SubstitutionWalkContext<'a>,
    depth: u32,
    reach: Reach,
}

impl FrameExpressionWalk<'_> {
    fn walk(&self, text: &str, out: &mut EvaluatedCommandSubstitutions) {
        let context = self.context;
        let policy = crate::tcl_expr_eval::FoldPolicy::from_registry(context.registry);
        let expr = crate::parse_expr_for_profile(text, context.registry.profile());
        let mut surfaces = Vec::new();
        let mut may_skip = context.reach.may_skip;
        collect_expr_command_surface_refs(
            &expr,
            &mut surfaces,
            &mut out.opaque,
            &mut may_skip,
            policy,
        );
        let context = SubstitutionWalkContext {
            reach: CommandReach {
                may_skip,
                ..context.reach
            },
            ..*context
        };
        for surface in &surfaces {
            walk_surface(surface, &context, self.depth + 1, self.reach, out);
        }
    }
}

/// The arguments of a command that are scripts it protects.
fn protected_scripts(registry: &CommandRegistry, lookup: &str, args: &[&str]) -> Vec<usize> {
    registry.clause_plan(lookup, args).map_or_default(|plan| {
        plan.clauses
            .iter()
            .filter(|clause| clause.timing == tcl_registry::ClauseTiming::Protected)
            .flat_map(|clause| clause.operands(tcl_registry::ArgRole::Body))
            .collect()
    })
}

/// The variables that the command `words` leaves set by the scripts it runs in
/// any case (the body and the `finally` of a `try`), or as the one command that
/// a `{*}` word spells. A script that is neither literal nor `built` sets none
/// here.
pub(crate) fn variables_set_in_any_case(
    words: &[CommandWord],
    registry: &CommandRegistry,
    heads: EmbeddedHeadResolver<'_>,
    built: ScriptBuilder<'_>,
) -> BTreeSet<String> {
    use tcl_registry::ClauseTiming::{Always, PerIteration, Protected};
    let context = SubstitutionWalkContext::at_statement(registry, Some(heads));
    let text = |word: &CommandWord| script_text(word, context.config).or_else(|| built(&word.text));
    let mut set = BTreeSet::new();
    let scripts: Vec<String> = match words {
        [word] if word.expanded => text(word).into_iter().collect(),
        _ if words.iter().any(|word| word.expanded) => return set,
        _ => (clause_scripts(words, registry, heads, &[Protected, Always]).into_iter())
            .filter_map(|index| text(&words[index + 1]))
            .collect(),
    };
    for command in scripts.iter().flat_map(|script| context.commands(script).to_vec()) {
        if never_completes(&command, registry).is_some() {
            break;
        }
        let unbound = unbind_only_variables([&*command], registry);
        // `foreach b {} …` sets no `b`.
        if clause_scripts(&command, registry, heads, &[PerIteration]).is_empty() {
            set.extend(variable_write_effects_from_commands([&*command], registry).names);
        }
        set.retain(|name| !unbound.contains(name));
    }
    set
}

/// The arguments of the command `words` that are scripts of a clause it runs at
/// one of `timings`.
fn clause_scripts(
    words: &[CommandWord],
    registry: &CommandRegistry,
    heads: EmbeddedHeadResolver<'_>,
    timings: &[tcl_registry::ClauseTiming],
) -> Vec<usize> {
    let Some(head) = words.first().and_then(CommandWord::literal) else {
        return Vec::new();
    };
    let target = heads(head);
    if (target.as_ref()).is_some_and(|target| !target.prepended.is_empty()) {
        return Vec::new();
    }
    let lookup = target.as_ref().map_or(head, |target| &target.command);
    let args: Vec<&str> = words[1..].iter().map(|word| word.text.as_str()).collect();
    registry.clause_plan(lookup, &args).map_or_default(|plan| {
        (plan.clauses.iter())
            .filter(|clause| timings.contains(&clause.timing))
            .flat_map(|clause| clause.operands(tcl_registry::ArgRole::Body))
            .collect()
    })
}

/// Whether the command gives its script to another interpreter
/// (`interp eval child {…}`), where `written` gives the word of an argument.
fn runs_in_a_child<'w>(
    registry: &CommandRegistry,
    (command, args): (&str, &[&str]),
    written: impl Fn(usize) -> Option<&'w CommandWord>,
) -> bool {
    let interpreter = registry
        .body_interpreter(command, args)
        .resolve_with(|index| {
            let word = written(index)?;
            word.literal()
                .or_else(|| word.braced_literal.then_some(word.text.as_str()))
        });
    matches!(interpreter, tcl_registry::InterpreterScope::Named(_))
}

/// The script a word holds: the text of a brace-quoted word, or what a quoted
/// or bare word that substitutes no variable or command evaluates to.
fn script_text(word: &CommandWord, config: tcl_lexer::LexerConfig) -> Option<String> {
    if word.braced_literal {
        return Some(word.text.clone());
    }
    word.literal()
        .map(|text| tcl_lexer::backslash_subst_in(text, config.escapes).into_owned())
}

/// The first of the arguments that a command joins into one script for this
/// frame (`eval set n 5`, `interp eval {} set n 5`).
fn joined_script_start<'w>(
    registry: &CommandRegistry,
    (lookup, args): (&str, &[&str]),
    written: impl Fn(usize) -> Option<&'w CommandWord>,
) -> Option<usize> {
    registry
        .frame_effect(lookup)
        .and_then(|effect| effect.current_frame_script_start(args, registry))
        .or_else(|| {
            let joins = registry
                .invocation_traits(lookup, args, registry.own_surface_query())
                .contains(tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS)
                && !runs_in_a_child(registry, (lookup, args), written);
            let bodies = joins.then(|| registry.plain_body_arg_indices(lookup, args))?;
            bodies
                .into_iter()
                .min()
                .filter(|start| start + 1 < args.len())
        })
}

/// The script a command joins for a frame that it selects (`namespace eval ::
/// {…}`, `uplevel #0 {…}`); a computed command stands for one whose text is not
/// known here.
pub(crate) fn script_run_elsewhere(
    words: &[CommandWord],
    registry: &CommandRegistry,
) -> Option<String> {
    let lookup = words.first()?.literal()?;
    let args: Vec<&str> = words[1..]
        .iter()
        .map(|word| word.literal().unwrap_or_default())
        .collect();
    let written = |index: usize| words.get(index + 1);
    let joins = registry
        .invocation_traits(lookup, &args, registry.own_surface_query())
        .contains(tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS);
    if !joins
        || runs_in_a_child(registry, (lookup, &args), written)
        || joined_script_start(registry, (lookup, &args), written).is_some()
        || !registry.plain_body_arg_indices(lookup, &args).is_empty()
    {
        return None;
    }
    let bodies = registry.arg_indices_for_role(lookup, &args, tcl_registry::ArgRole::Body);
    let start = bodies.into_iter().min()?;
    let script = words[start + 1..].iter();
    let script: Option<Vec<&str>> = script
        .map(|word| word.literal().filter(|_| !word.expanded))
        .collect();
    Some(script.map_or_else(|| "$script".to_owned(), concat_strings))
}

/// The arguments that are scripts the command runs in this interpreter before
/// it returns: `namespace code` and `after` keep theirs for later.
fn bodies_run_here<'w>(
    registry: &CommandRegistry,
    (lookup, args): (&str, &[&str]),
    written: impl Fn(usize) -> Option<&'w CommandWord>,
) -> Vec<usize> {
    if runs_in_a_child(registry, (lookup, args), written) {
        return Vec::new();
    }
    let mut bodies = registry.plain_body_arg_indices(lookup, args);
    bodies.retain(|&index| {
        registry
            .script_timing(lookup, args, index, registry.own_surface_query())
            .is_none_or(|timing| timing == tcl_registry::ScriptTiming::SameInvocation)
    });
    bodies
}

/// Descend the scripts a recovered command runs in this frame: a protected
/// script, any other plain body (`if`, `foreach`, `time`), the words `eval`
/// and `uplevel 0` join, and the command regions of a `subst` template. Any
/// of their commands may be skipped, so each is
/// [`EvaluatedCommandSubstitutions::protected_commands`]. A script whose text
/// is not known here leaves the walk
/// [`EvaluatedCommandSubstitutions::opaque`]. Where the bindings give an
/// `unresolved` head no single builtin, only a protected script is read: a
/// procedure of that name takes the words as data.
fn walk_frame_scripts(
    words: &[CommandWord],
    (lookup, args, shift, unresolved): (&str, &[&str], usize, bool),
    context: &SubstitutionWalkContext<'_>,
    (depth, reach): (u32, Reach),
    out: &mut EvaluatedCommandSubstitutions,
) {
    let registry = context.registry;
    let protected = protected_scripts(registry, lookup, args);
    let written = |index: usize| words.get(index.checked_sub(shift)? + 1);
    let first = args.first().copied().filter(|word| !word.is_empty());
    if !unresolved
        && words.iter().skip(1).any(|word| word.expanded)
        && registry.may_evaluate_in_caller_frame(lookup, first)
    {
        // Which words the expansion gives, and so which is the script, is not
        // known here.
        out.opaque = true;
        return;
    }
    // A word an alias prepends is a value already.
    let script_at = |index: usize| {
        if index < shift {
            args.get(index).map(|text| (*text).to_owned())
        } else {
            written(index).and_then(|word| script_text(word, context.config))
        }
    };
    let joined = (!unresolved)
        .then(|| joined_script_start(registry, (lookup, args), written))
        .flatten();
    if let Some(start) = joined {
        let script: Option<Vec<String>> = (start..args.len()).map(script_at).collect();
        if let Some(script) = script {
            let script = concat_strings(script.iter().map(String::as_str));
            walk_frame_script(&script, ScriptRun::Joined(reach), context, depth, out);
        } else {
            let script: Option<Vec<String>> = (start..args.len())
                .map(|index| script_at(index).or_else(|| context.built_script(written(index))))
                .collect();
            let script = script.map(|script| concat_strings(script.iter().map(String::as_str)));
            // The code after `eval [list error $x]` does not run.
            let completes = |script: &String| {
                let commands = context.commands(script);
                !(commands.iter()).any(|words| never_completes(words, registry).is_some())
            };
            out.add_built(script.filter(|script| reach == Reach::Protected || completes(script)));
        }
        return;
    }
    let takes_jumps = registry.get(lookup).is_some_and(|spec| {
        spec.traits.contains(tcl_registry::Traits::HAS_LOOP_BODY)
            || spec.lowering_hook == Some(tcl_registry::hooks::LoweringHookId::Catch)
    });
    let context = &SubstitutionWalkContext {
        holds_jumps: context.holds_jumps || takes_jumps,
        ..*context
    };
    let mut bodies = if unresolved {
        Vec::new()
    } else {
        bodies_run_here(registry, (lookup, args), written)
    };
    bodies.extend(&protected);
    // A clause list is recognised by its shape, so it is asked about the value
    // the word has; one that is not known is taken to be a well-formed list.
    let list = args
        .len()
        .checked_sub(1)
        .map(|index| script_at(index).unwrap_or_else(|| "{} {}".to_owned()));
    let mut case_args = args.to_vec();
    if let (Some(last), Some(list)) = (case_args.last_mut(), &list) {
        *last = list;
    }
    let case = registry
        .case_invocation(lookup, &case_args, registry.own_surface_query())
        .filter(|_| !unresolved);
    let layout_is_known = case_layout_is_known(registry, lookup, &case_args, words, shift)
        || context.built.is_some() && first_word_is_the_subject(args, shift);
    out.opaque |= !unresolved && !layout_is_known;
    bodies.extend(case.as_ref().and_then(|(_, call)| call.clause_list_index));
    bodies.sort_unstable();
    bodies.dedup();
    let fallthrough = case.as_ref().and_then(|(spec, _)| spec.fallthrough_body);
    let clause_list = case.as_ref().and_then(|(_, call)| call.clause_list_index);
    for index in bodies {
        match script_at(index) {
            Some(script) if fallthrough == Some(script.as_str()) => {}
            Some(list) if clause_list == Some(index) => {
                for arm in case
                    .iter()
                    .flat_map(|(spec, _)| case_list_scripts(&list, spec))
                {
                    walk_frame_script(arm, ScriptRun::Body, context, depth, out);
                }
            }
            Some(script) => {
                let run = if protected.contains(&index) {
                    ScriptRun::Protected
                } else {
                    ScriptRun::Body
                };
                walk_frame_script(&script, run, context, depth, out);
            }
            // `[list 1 $script]` builds patterns and scripts there, no command.
            None if clause_list == Some(index) => out.opaque = true,
            None => out.add_built(context.built_script(written(index))),
        }
    }
    if !unresolved {
        walk_template_regions(words, (lookup, args, shift), context, depth, out);
    }
}

/// Whether the first word of a command with a clause list is the value it
/// compares, computed or not: as an option (`switch $o a b {…}`) it would leave
/// a pattern without a body.
fn first_word_is_the_subject(args: &[&str], shift: usize) -> bool {
    shift == 0 && args.len() > 3 && args.len() % 2 == 1 && args[0].is_empty()
}

/// Whether a command that takes a clause list has one layout whatever its
/// computed words hold: `switch $o a {…}` may read `$o` as an option.
fn case_layout_is_known(
    registry: &CommandRegistry,
    lookup: &str,
    args: &[&str],
    words: &[CommandWord],
    shift: usize,
) -> bool {
    if registry
        .get(lookup)
        .is_none_or(|spec| spec.case_list.is_none())
    {
        return true;
    }
    let last = args.len().saturating_sub(1);
    let arguments: Vec<InvocationWord<'_>> = args
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let computed = index != last
                && index
                    .checked_sub(shift)
                    .and_then(|index| words.get(index + 1))
                    .is_some_and(|word| word.literal().is_none());
            if computed {
                InvocationWord::Dynamic
            } else {
                InvocationWord::Literal(text)
            }
        })
        .collect();
    registry
        .resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal(lookup), &arguments),
            registry.own_surface_query(),
        )
        .resolved()
        .is_some_and(|call| call.case_invocation().is_some())
}

/// Descend the command regions of the `subst` template a command evaluates.
/// A template that is run-time data, or that `subst` rejects part way, may
/// run any command.
fn walk_template_regions(
    words: &[CommandWord],
    (lookup, args, shift): (&str, &[&str], usize),
    context: &SubstitutionWalkContext<'_>,
    depth: u32,
    out: &mut EvaluatedCommandSubstitutions,
) {
    let registry = context.registry;
    if !registry.get(lookup).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::PERFORMS_SUBSTITUTION)
    }) {
        return;
    }
    let written = |index: usize| {
        index
            .checked_sub(shift)
            .and_then(|index| words.get(index + 1))
    };
    let texts: Vec<&str> = args
        .iter()
        .enumerate()
        .map(|(index, text)| written(index).map_or(*text, |word| word.text.as_str()))
        .collect();
    let source = |index: usize| {
        crate::value_transfer::SourceWord::of(
            texts.get(index).copied(),
            index < shift || written(index).is_some_and(|word| word.braced_literal),
        )
    };
    match crate::value_transfer::literal_template_plan(registry, lookup, &texts, source) {
        Some(plan) => {
            out.opaque |= !context.trusts_templates
                && plan.dynamic
                && (plan.kinds.commands || plan.kinds.variables);
            for region in &plan.script_regions {
                walk_frame_script(&region.script.script, ScriptRun::Body, context, depth, out);
            }
        }
        None => out.opaque |= !context.trusts_templates,
    }
}

/// The scripts of a clause list (`switch $x {a {…} default {…}}`).
pub(crate) fn case_list_scripts<'a>(
    list: &'a str,
    spec: &tcl_registry::CaseListSpec,
) -> impl Iterator<Item = &'a str> {
    let shape = tcl_syntax::case_list::CaseListShape {
        clause_flags: spec.clause_flags,
        clause_value_flags: spec.clause_value_flags,
    };
    let fallthrough = spec.fallthrough_body;
    tcl_syntax::case_list::split_case_list(list, &shape)
        .into_iter()
        .filter_map(|clause| list.get(clause.body?.content_range()))
        .filter(move |body| fallthrough != Some(*body))
}

/// How a script [`walk_frame_script`] descends is run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScriptRun {
    /// The protected script of a `catch` or a `try`.
    Protected,
    /// A script that may not run, or may run many times.
    Body,
    /// The words `eval` or `uplevel 0` joins, run once by a command of this
    /// reach. An error in it ends the statement, so its first command is as
    /// certain as that command; a later one may follow a `break`.
    Joined(Reach),
}

/// Descend one script of known text: its commands run in order, each after
/// the substitutions of its own words, and an error or a clause not taken
/// skips any of them.
fn walk_frame_script(
    script: &str,
    run: ScriptRun,
    context: &SubstitutionWalkContext<'_>,
    depth: u32,
    out: &mut EvaluatedCommandSubstitutions,
) {
    out.in_frame_texts.push(script.to_owned());
    let in_body = context.reach.in_body || run != ScriptRun::Protected;
    let commands = context.commands(script);
    let mut exit: Option<String> = None;
    for (position, inner) in commands.iter().enumerate() {
        let first = out.evaluation_order.len();
        let exits = never_completes(inner, context.registry);
        let (reach, may_skip) = match run {
            ScriptRun::Joined(reach) if position == 0 => (reach, context.reach.may_skip),
            _ => (Reach::Protected, true),
        };
        let context = SubstitutionWalkContext {
            reach: CommandReach { may_skip, in_body },
            ..*context
        };
        for word in inner.iter().filter(|word| !word.braced_literal) {
            walk_text(&word.text, &context, depth + 1, reach, out);
        }
        let in_protected = reach == Reach::Protected;
        walk_in_frame_words(inner, &context, (depth + 1, in_protected), out);
        if let Some(observe) = context.observe {
            observe(inner, context.reach);
        }
        out.record(reach, &context, Rc::clone(inner));
        if let Some(exit) = &exit {
            for at in first..out.evaluation_order.len() {
                out.behind_exit.entry(at).or_insert_with(|| exit.clone());
            }
        }
        exit = exit.or(exits);
    }
}

/// The head of the command `words` calls, where the registry says that the
/// call never completes normally (`error`, `return`, `break`).
pub(crate) fn never_completes(words: &[CommandWord], registry: &CommandRegistry) -> Option<String> {
    let (head, args) = words.split_first()?;
    let args: Vec<tcl_registry::InvocationWord<'_>> = args
        .iter()
        .map(|word| match word.literal() {
            Some(text) if !word.expanded => tcl_registry::InvocationWord::Literal(text),
            _ if word.expanded => tcl_registry::InvocationWord::Expanded,
            _ => tcl_registry::InvocationWord::Dynamic,
        })
        .collect();
    let completion = registry.exact_invocation_completion_words(
        head.literal()?,
        tcl_registry::InvocationArguments::structured(&args),
        registry.own_surface_query(),
    )?;
    (completion
        != tcl_registry::registry::ExactInvocationCompletion::Tcl(
            tcl_registry::completion::CompletionCode::Ok,
        ))
    .then(|| head.text.clone())
}

/// The words of a statement that keeps its own raw argv, minus the
/// brace-quoted ones: Tcl substitutes nothing inside braces, so a `[…]`
/// there is text the statement does not run.
fn unbraced_words<'a>(
    args: &'a [String],
    tokens: Option<&CommandTokens>,
) -> impl Iterator<Item = &'a str> {
    let braced: Vec<bool> = (0..args.len())
        .map(|idx| tokens.is_some_and(|tokens| tokens.arg_is_braced_literal(idx)))
        .collect();
    args.iter()
        .enumerate()
        .filter(move |(idx, _)| !braced[*idx])
        .map(|(_, arg)| arg.as_str())
}

/// The argument words of an invocation that are this statement's own
/// substitution surface.
///
/// A *structural* body — one the registry says runs in a separate definition
/// or dispatch context rather than in this frame — is excluded. The module
/// doc already says bodies are [`nested_bodies`]' job; the invocation arm of
/// [`evaluated_command_substitution_surfaces`] simply never applied it.
///
/// `proc q {} {…}` is the case that matters. Its body is lowered into a
/// procedure of its own, so reading it here attributed the body's
/// substitutions to the enclosing `proc` statement: once those carried reads
/// as well as writes, `puts [incr m]` inside the body reported `W210 'm' is
/// read before it is set` against the caller's frame, on a program tclsh
/// 9.0.4 runs cleanly (it prints `2`).
///
/// A `Plain` body — `catch`, `eval`, a loop — shares this frame and stays,
/// exactly where [`crate::ssa::structural_body_indices`] draws the line for
/// `ssa::scan_command_words`. Any other braced word is literal data, save
/// a template `subst` reads: `puts {[set i 7]}` prints the brackets.
fn invoked_word_surfaces<'a>(
    lookup: &str,
    args: &'a [String],
    tokens: Option<&CommandTokens>,
    registry: &CommandRegistry,
) -> impl Iterator<Item = &'a str> {
    let structural = crate::ssa::structural_body_indices(lookup, args, tokens, registry);
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let evaluated = registry.arg_indices_evaluated_in_frame(lookup, &words);
    let braced: std::collections::HashSet<usize> = (0..args.len())
        .filter(|&idx| tokens.is_some_and(|tokens| tokens.arg_is_braced_literal(idx)))
        .collect();
    let templates = registry
        .get(lookup)
        .is_some_and(|spec| spec.traits.contains(Traits::PERFORMS_SUBSTITUTION))
        && template_runs_commands(lookup, &words, &braced, registry);
    args.iter()
        .enumerate()
        .filter(move |(idx, _)| {
            !structural.contains(idx)
                && (templates || !braced.contains(idx) || evaluated.contains(idx))
        })
        .map(|(_, arg)| arg.as_str())
}

/// Whether a `subst` template gains a `[` when the backslashes of its word are
/// read, as `"\[set i 7]"` does (#3506). The written word does not show it.
fn template_escapes_command(
    lookup: &str,
    args: &[String],
    tokens: Option<&CommandTokens>,
    registry: &CommandRegistry,
) -> bool {
    registry
        .get(lookup)
        .is_some_and(|spec| spec.traits.contains(Traits::PERFORMS_SUBSTITUTION))
        && args.iter().enumerate().any(|(index, arg)| {
            !tokens.is_some_and(|tokens| tokens.arg_is_braced_literal(index))
                && has_escaped_bracket(arg)
        })
}

/// Whether reading the backslashes of `word` gives a `[` that opens nothing in
/// the word as written.
fn has_escaped_bracket(word: &str) -> bool {
    let brackets = |text: &[u8]| text.split(|&byte| byte == b'[').count();
    word.contains('\\')
        && (word.contains("\\[")
            || brackets(&tcl_syntax::backslash::decode_bytes(word.as_bytes()))
                > brackets(word.as_bytes()))
}

/// Whether a `subst` call may run a `[…]` of its template: `-nocommands` leaves
/// only those in the index of a `$a(…)`. A call whose switches or template are
/// not plain runs them.
fn template_runs_commands(
    lookup: &str,
    words: &[&str],
    braced: &std::collections::HashSet<usize>,
    registry: &CommandRegistry,
) -> bool {
    let source = |idx: usize| {
        crate::value_transfer::SourceWord::of(words.get(idx).copied(), braced.contains(&idx))
    };
    crate::value_transfer::literal_template_plan(registry, lookup, words, source)
        .is_none_or(|plan| plan.dynamic || plan.kinds.commands || !plan.script_regions.is_empty())
}

/// Positions that the registry identifies as regex operands and the source
/// supplies as braced data. A POSIX class in such an operand has no Tcl
/// substitutions, even though the flattened argument text contains brackets.
pub(crate) fn braced_regex_arguments(
    lookup: &str,
    args: &[String],
    tokens: Option<&CommandTokens>,
    registry: &CommandRegistry,
) -> Vec<usize> {
    use crate::registry_invocation::invocation_word;
    use tcl_registry::patterns::PatternType;

    let Some(tokens) = tokens else {
        return Vec::new();
    };
    let Some((head, words)) = tokens.words().split_first() else {
        return Vec::new();
    };
    if tokens.argv_texts.get(1..) != Some(args)
        || words.len() != args.len()
        || !matches!(invocation_word(head), InvocationWord::Literal(_))
        || !args.iter().zip(words).any(|(text, word)| {
            text.contains('[') && matches!(word, WordExpr::BracedLiteral { .. })
        })
    {
        return Vec::new();
    }
    let arguments: Vec<_> = words.iter().map(invocation_word).collect();
    let Some(resolved) = tcl_registry::model::resolve_invocation_words_in_context(
        registry,
        None,
        InvocationWords::structured(InvocationWord::Literal(lookup), &arguments),
    ) else {
        return Vec::new();
    };
    if !resolved.option_effects().complete {
        return Vec::new();
    }
    resolved
        .pattern_args()
        .into_iter()
        .filter_map(|pattern| {
            let index = usize::from(pattern.index);
            (pattern.kind == PatternType::Regex
                && matches!(words.get(index), Some(WordExpr::BracedLiteral { .. })))
            .then_some(index)
        })
        .collect()
}

/// Recover commands from an already-selected collection of evaluated Tcl
/// source surfaces, resolving each recovered head through `heads` when the
/// caller can supply one.
#[must_use]
pub(crate) fn command_substitutions_in_surfaces_with_replay(
    surfaces: &[&str],
    initially_opaque: bool,
    conditional: bool,
    registry: &CommandRegistry,
    heads: Option<EmbeddedHeadResolver<'_>>,
    observe: Option<EmbeddedCommandObserver<'_>>,
) -> Rc<EvaluatedCommandSubstitutions> {
    walk_surfaces(
        &EvaluatedCommandSubstitutionSurfaces {
            surfaces: surfaces
                .iter()
                .map(|text| CommandSurface::certain(text))
                .collect(),
            opaque: initially_opaque,
            conditional,
            target: false,
        },
        registry,
        None,
        heads,
        observe,
    )
}

/// The commands the scripts and expressions among the words of one command
/// run in this frame: `break` for `eval break`.
pub(crate) fn commands_of_scripts(
    words: &[CommandWord],
    registry: &CommandRegistry,
    heads: Option<EmbeddedHeadResolver<'_>>,
) -> EvaluatedCommandSubstitutions {
    let mut out = EvaluatedCommandSubstitutions::default();
    let context = SubstitutionWalkContext::at_statement(registry, heads);
    walk_in_frame_words(words, &context, (0, false), &mut out);
    out
}

/// The commands `script` runs, wherever it is run.
pub(crate) fn commands_of_script(
    script: &str,
    registry: &CommandRegistry,
    heads: Option<EmbeddedHeadResolver<'_>>,
) -> EvaluatedCommandSubstitutions {
    let mut out = EvaluatedCommandSubstitutions::default();
    let context = SubstitutionWalkContext::at_statement(registry, heads);
    walk_frame_script(script, ScriptRun::Body, &context, 0, &mut out);
    out
}

/// Recover the commands every one of `surfaces` runs, in order, counting
/// those an assignment's target word runs.
fn walk_surfaces(
    surfaces: &EvaluatedCommandSubstitutionSurfaces<'_>,
    registry: &CommandRegistry,
    read: Option<&ReadScripts>,
    heads: Option<EmbeddedHeadResolver<'_>>,
    observe: Option<EmbeddedCommandObserver<'_>>,
) -> Rc<EvaluatedCommandSubstitutions> {
    let context = SubstitutionWalkContext {
        read,
        observe,
        ..SubstitutionWalkContext::at_statement(registry, heads)
    };
    walk_surfaces_in(surfaces, context)
}

fn walk_surfaces_in(
    surfaces: &EvaluatedCommandSubstitutionSurfaces<'_>,
    context: SubstitutionWalkContext<'_>,
) -> Rc<EvaluatedCommandSubstitutions> {
    if context.built.is_some() {
        return Rc::new(walk_surfaces_afresh(surfaces, context));
    }
    let outside = Outside {
        heads: context.heads,
        observe: context.observe,
    };
    walk_once(
        surfaces,
        (context.registry, context.trusts_templates),
        outside,
        |outside| {
            let context = SubstitutionWalkContext {
                heads: outside.heads,
                observe: outside.observe,
                ..context
            };
            walk_surfaces_afresh(surfaces, context)
        },
    )
}

fn walk_surfaces_afresh(
    surfaces: &EvaluatedCommandSubstitutionSurfaces<'_>,
    context: SubstitutionWalkContext<'_>,
) -> EvaluatedCommandSubstitutions {
    let mut out = EvaluatedCommandSubstitutions {
        opaque: surfaces.opaque,
        ..EvaluatedCommandSubstitutions::default()
    };
    let context = SubstitutionWalkContext {
        reach: CommandReach {
            may_skip: surfaces.conditional,
            ..CommandReach::default()
        },
        ..context
    };
    for (at, surface) in surfaces.surfaces.iter().enumerate() {
        walk_surface(surface, &context, 0, Reach::Statement, &mut out);
        if surfaces.target && at == 0 {
            out.in_target = out.evaluation_order.len();
        }
    }
    out
}

fn walk_surface(
    surface: &CommandSurface<'_>,
    context: &SubstitutionWalkContext<'_>,
    depth: u32,
    reach: Reach,
    out: &mut EvaluatedCommandSubstitutions,
) {
    let first = out.evaluation_order.len();
    match surface.source {
        SurfaceSource::Word(text) => walk_text(text, context, depth, reach, out),
        SurfaceSource::MathCall { function, arity } => {
            if context
                .registry
                .profile()
                .is_some_and(|profile| !tcl_registry::mathfunc::command_wrappers_available(profile))
            {
                return;
            }
            let head = format!(
                "{}::{function}",
                tcl_registry::mathfunc::MATHFUNC_NAMESPACE_RELATIVE
            );
            let mut words = Vec::with_capacity(arity + 1);
            words.push(CommandWord {
                raw: head.clone(),
                text: head,
                substituted: false,
                expanded: false,
                braced_literal: false,
            });
            // The expression has already evaluated these operands. Their
            // Tcl values can differ from their source spellings.
            words.extend((0..arity).map(|_| CommandWord {
                raw: String::new(),
                text: String::new(),
                substituted: true,
                expanded: false,
                braced_literal: false,
            }));
            let words = Rc::new(words);
            if let Some(observe) = context.observe {
                observe(&words, context.reach);
            }
            out.record(reach, context, words);
        }
    }
    if surface.may_skip && reach != Reach::Protected {
        out.protect_from(first);
    }
}

/// Recover command substitutions and math function invocations in one expression.
#[must_use]
pub(crate) fn expression_command_substitutions(
    expr: &ExprNode,
    registry: &CommandRegistry,
    heads: Option<EmbeddedHeadResolver<'_>>,
) -> Rc<EvaluatedCommandSubstitutions> {
    expression_command_substitutions_with_replay(expr, registry, None, heads, None)
}

#[must_use]
pub(crate) fn expression_command_substitutions_with_replay(
    expr: &ExprNode,
    registry: &CommandRegistry,
    read: Option<&ReadScripts>,
    heads: Option<EmbeddedHeadResolver<'_>>,
    observe: Option<EmbeddedCommandObserver<'_>>,
) -> Rc<EvaluatedCommandSubstitutions> {
    walk_surfaces(
        &condition_surfaces(expr, registry),
        registry,
        read,
        heads,
        observe,
    )
}

fn condition_surfaces<'a>(
    expr: &'a ExprNode,
    registry: &CommandRegistry,
) -> EvaluatedCommandSubstitutionSurfaces<'a> {
    let mut surfaces = Vec::new();
    let mut opaque = false;
    let mut conditional = false;
    let policy = crate::tcl_expr_eval::FoldPolicy::from_registry(registry);
    collect_expr_command_surface_refs(expr, &mut surfaces, &mut opaque, &mut conditional, policy);
    EvaluatedCommandSubstitutionSurfaces {
        surfaces,
        opaque,
        conditional,
        target: false,
    }
}

/// The commands of the scripts `stmt`'s own command runs in this frame: the
/// `unset $n` of a `catch {unset $n}` kept whole.
#[must_use]
pub(crate) fn own_script_commands(
    stmt: &Statement,
    registry: &CommandRegistry,
    heads: Option<EmbeddedHeadResolver<'_>>,
) -> EvaluatedCommandSubstitutions {
    statement_command_words(stmt).map_or_else(EvaluatedCommandSubstitutions::default, |words| {
        own_word_commands(
            &words,
            &SubstitutionWalkContext::at_statement(registry, heads),
        )
    })
}

/// [`own_script_commands`] for the words of a command.
fn own_word_commands(
    words: &[CommandWord],
    context: &SubstitutionWalkContext<'_>,
) -> EvaluatedCommandSubstitutions {
    let mut out = EvaluatedCommandSubstitutions::default();
    walk_in_frame_words(words, context, (0, false), &mut out);
    out
}

/// Where a script that runs in this frame may be written.
#[derive(Clone, Copy)]
pub(crate) enum ScriptPlace<'a> {
    /// The words of a statement's own command.
    Command(&'a Statement),
    /// The substitutions of a condition.
    Condition(&'a ExprNode),
}

/// The commands the scripts at `place` run, with the scripts that `built`
/// reads apart ([`EvaluatedCommandSubstitutions::built`]).
pub(crate) fn commands_and_built_scripts(
    place: ScriptPlace<'_>,
    registry: &CommandRegistry,
    heads: EmbeddedHeadResolver<'_>,
    built: ScriptBuilder<'_>,
) -> Rc<EvaluatedCommandSubstitutions> {
    let context = SubstitutionWalkContext {
        built: Some(built),
        ..SubstitutionWalkContext::at_statement(registry, Some(heads))
    };
    match place {
        ScriptPlace::Command(stmt) => statement_command_words(stmt)
            .map_or_default(|words| own_word_commands(&words, &context)).into(),
        ScriptPlace::Condition(condition) => {
            walk_surfaces_in(&condition_surfaces(condition, registry), context)
        }
    }
}

/// The commands the `[…]` substitutions of a value word run, as
/// [`evaluated_command_substitutions`] recovers them for a statement.
#[must_use]
pub(crate) fn text_command_substitutions(
    text: &str,
    registry: &CommandRegistry,
) -> Rc<EvaluatedCommandSubstitutions> {
    let mut surfaces = Vec::new();
    push_command_substitution_text(text, &mut surfaces);
    walk_surfaces(
        &EvaluatedCommandSubstitutionSurfaces {
            surfaces,
            opaque: false,
            conditional: false,
            target: false,
        },
        registry,
        None,
        None,
        None,
    )
}

/// Every variable `stmt` may read by substitution, wherever the read sits: in
/// its own words or expression, in the commands its `[…]` substitutions run,
/// and in the expression words those commands evaluate in this frame
/// (`embedded`, recovered from the same statement).
///
/// The statement's own uses cover its words. The commands its substitutions
/// run and the expression words they evaluate are scanned as text, because the
/// lowering keeps no word structure for them (an expression's
/// `ExprNode::Command` is one opaque spelling, an `incr` amount is a string).
/// The effect call that carries an embedded command's write needs the whole
/// set: a name that write defines is read by the words before, between and
/// after it.
#[must_use]
pub(crate) fn statement_substituted_reads(
    stmt: &Statement,
    embedded: &EvaluatedCommandSubstitutions,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let mut reads: BTreeSet<String> = crate::ssa::uses_of(stmt, scanner, registry)
        .into_iter()
        .collect();
    let surfaces = evaluated_command_substitution_surfaces(stmt, registry);
    for text in surfaces
        .surfaces
        .iter()
        .filter_map(CommandSurface::word)
        .chain(embedded.in_frame_texts.iter().map(String::as_str))
    {
        reads.extend(scanner.scan_word(text, registry));
    }
    reads
}

/// [`statement_substituted_reads`] for a branch condition: its own variables,
/// the commands its substitutions run, and the expression words they evaluate.
#[must_use]
pub(crate) fn condition_substituted_reads(
    condition: &ExprNode,
    embedded: &EvaluatedCommandSubstitutions,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let mut reads: BTreeSet<String> = condition
        .vars_element_qualified_with_config(scanner.lexer_config())
        .into_iter()
        .collect();
    let mut surfaces = Vec::new();
    let (mut opaque, mut conditional) = (false, false);
    let policy = crate::tcl_expr_eval::FoldPolicy::from_registry(registry);
    collect_expr_command_surface_refs(
        condition,
        &mut surfaces,
        &mut opaque,
        &mut conditional,
        policy,
    );
    for text in surfaces
        .iter()
        .filter_map(CommandSurface::word)
        .chain(embedded.in_frame_texts.iter().map(String::as_str))
    {
        reads.extend(scanner.scan_word(text, registry));
    }
    reads
}

/// The words of the command `stmt` dispatches, as an embedded command's are
/// recovered; `None` for a statement that is not a written command.
pub(crate) fn statement_command_words(stmt: &Statement) -> Option<Vec<CommandWord>> {
    let (Statement::Call {
        command,
        args,
        tokens,
        ..
    }
    | Statement::Barrier {
        command,
        args,
        tokens,
        ..
    }) = stmt
    else {
        return None;
    };
    if tokens
        .as_ref()
        .is_some_and(|tokens| tokens.synthetic.is_some())
    {
        return None;
    }
    let word = |index: usize, text: &String| {
        let written = tokens.as_ref().and_then(|tokens| tokens.words().get(index));
        let source = written.map(crate::registry_invocation::invocation_word);
        // A quoted word that substitutes nothing is its text.
        let only_text = matches!(
            written,
            Some(crate::ir::WordExpr::Template { parts, .. })
                if parts.iter().all(|part| matches!(part, crate::ir::WordPart::Text { .. }))
        );
        CommandWord {
            text: text.clone(),
            raw: text.clone(),
            substituted: !only_text && source.is_some_and(|word| word.literal().is_none()),
            expanded: matches!(source, Some(InvocationWord::Expanded)),
            braced_literal: index > 0
                && tokens
                    .as_ref()
                    .is_some_and(|tokens| tokens.arg_is_braced_literal(index - 1)),
        }
    };
    Some(
        std::iter::once(command)
            .chain(args)
            .enumerate()
            .map(|(index, text)| word(index, text))
            .collect(),
    )
}

/// Map one segmented command onto its per-word [`CommandWord`] facts.
fn command_words(
    sm: &SourceMap<'_>,
    command: &SegmentedCommand,
    tokens: &CommandTokens,
) -> Vec<CommandWord> {
    command
        .argv
        .iter()
        .enumerate()
        .map(|(idx, token)| CommandWord {
            text: command.texts.get(idx).cloned().unwrap_or_default(),
            raw: sm.text(token.span).to_owned(),
            substituted: tokens.words().get(idx).is_some_and(word_substitutes),
            expanded: command
                .expand_word
                .as_ref()
                .and_then(|markers| markers.get(idx))
                .copied()
                .unwrap_or(false),
            // `{…}` and nothing welded to it — the same question
            // `CommandTokens::arg_is_braced_literal` answers for an IR
            // statement's arguments, asked here in whole-argv indexing.
            braced_literal: token.kind == TokenType::Str
                && command.single_token_word.get(idx).copied().unwrap_or(false),
        })
        .collect()
}

/// Whether a word's value comes from run-time data rather than its own source
/// text — the [`WordExpr`] forms that substitute.
///
/// `Template` is the compound case (`a$b`, `{a}[c]`): one substituting part is
/// enough, exactly as the whole word's value stops being its written text.
/// `Expand` wraps the word `{*}` expands and answers for that word.
fn word_substitutes(word: &WordExpr) -> bool {
    match word {
        WordExpr::Variable { .. } | WordExpr::CommandSubstitution { .. } => true,
        WordExpr::Template { parts, .. } => parts.iter().any(|part| {
            matches!(
                part,
                WordPart::Variable { .. } | WordPart::CommandSubstitution { .. }
            )
        }),
        WordExpr::Expand { word, .. } => word_substitutes(word),
        WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } | WordExpr::Opaque { .. } => {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{ForeachIterator, IfClause, Script};
    use tcl_lexer::Span;

    #[test]
    fn defs_from_empty_script() {
        let script = Script::new();
        assert!(defs_from_ir_script(&script).is_empty());
    }

    /// #2268: an existence query under a computed key observes its array
    /// unless the key reads the array's own name, which raises first.
    #[test]
    fn an_existence_key_that_reads_its_array_observes_nothing() {
        let registry = tcl_registry::default_registry();
        for (query, array) in [
            ("a($k)", Some("a")),
            ("a(${k},$k)", Some("a")),
            ("a([lindex $l 0])", Some("a")),
            ("a($a)", None),
            ("a(${a})", None),
            ("a([set a])", None),
            ("a($a(x))", None),
            ("a(k)", None),
            // A qualified base names an array populated outside the
            // function's view, so its computed key decides nothing (S14).
            ("::env($k)", None),
            ("ns::a($k)", None),
        ] {
            assert_eq!(existence_query_key_array(query, registry), array, "{query}");
        }
    }

    /// `expr_has_command` and
    /// `collect_expr_commands` each recurse once per `ExprNode` level, so both
    /// need a depth cap. A tree built directly is unbounded (the
    /// Pratt parser caps its own output at 256) and empirically overflowed
    /// the native stack (SIGABRT) in the low thousands of levels on a 2 MiB
    /// thread. 3000 is past that crash range and past `MAX_EXPR_NODE_DEPTH`
    /// (256); the assertion is that each returns at all.
    #[test]
    fn deeply_nested_expr_command_walks_survive() {
        use crate::expr_ast::UnaryOp;
        let mut node = ExprNode::Command {
            text: "[x]".into(),
            start: 0,
            end: 3,
        };
        for _ in 0..3000 {
            node = ExprNode::Unary {
                op: UnaryOp::Not,
                operand: Box::new(node),
            };
        }
        let _ = expr_has_command(&node);
        let mut cmds = Vec::new();
        collect_expr_commands(&node, &mut cmds);
    }

    #[test]
    fn defs_from_assign() {
        let script = Script::from_statements(vec![Statement::AssignConst {
            span: Span::new(0, 7),
            name: "x".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        }]);
        assert_eq!(defs_from_ir_script(&script), vec!["x"]);
    }

    #[test]
    fn defs_from_call_defs() {
        let script = Script::from_statements(vec![Statement::Call {
            span: Span::new(0, 10),
            command: "set".into(),
            canonical_command: None,
            args: vec!["x".into(), "1".into()],
            defs: vec!["x".into()],
            reads: vec![],
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        }]);
        assert_eq!(defs_from_ir_script(&script), vec!["x"]);
    }

    #[test]
    fn defs_from_nested_if() {
        let script = Script::from_statements(vec![Statement::If {
            span: Span::new(0, 30),
            clauses: vec![IfClause {
                condition: ExprNode::Literal {
                    text: "1".into(),
                    start: 0,
                    end: 1,
                },
                condition_span: Span::new(3, 4),
                body: Script::from_statements(vec![Statement::AssignConst {
                    span: Span::new(6, 13),
                    name: "y".into(),
                    name_braced: false,
                    value: "2".into(),
                    value_span: None,
                }]),
                body_span: Span::new(5, 14),
                condition_base: None,
            }],
            else_body: None,
            else_span: None,
        }]);
        assert_eq!(defs_from_ir_script(&script), vec!["y"]);
    }

    /// `collect_defs_from_script`
    /// recurses once per nested `If`/`For`/`While`/`Foreach`/`Catch`/`Try`/
    /// `Switch` body, so it needs a depth cap of its own.
    /// Transitively bounded to `MAX_LOWER_NEST_DEPTH` (256) by the lowering
    /// pass today, so this is defence-in-depth / consistency with every
    /// other full-tree walker in this crate, not a currently-reproducible
    /// crash. 2000 levels is comfortably past this new cap; the assertion
    /// is that `defs_from_ir_script` returns at all, not what it returns.
    #[test]
    fn deeply_nested_if_survives_defs_from_ir_script() {
        const DEPTH: usize = 2000;
        let leaf = Statement::AssignConst {
            span: Span::new(0, 0),
            name: "leaf".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        };
        let mut script = Script::from_statements(vec![leaf]);
        for _ in 0..DEPTH {
            script = Script::from_statements(vec![Statement::If {
                span: Span::new(0, 0),
                clauses: vec![IfClause {
                    condition: ExprNode::Literal {
                        text: "1".into(),
                        start: 0,
                        end: 1,
                    },
                    condition_span: Span::new(0, 0),
                    body: script,
                    body_span: Span::new(0, 0),
                    condition_base: None,
                }],
                else_body: None,
                else_span: None,
            }]);
        }

        // 2000 levels of nesting exceeds the new 256-deep cap, so the
        // innermost `leaf` def is never reached — the assertion is that
        // this returns at all (no stack overflow), not what it returns.
        let _ = defs_from_ir_script(&script);
    }

    #[test]
    fn defs_from_foreach() {
        let script = Script::from_statements(vec![Statement::Foreach {
            span: Span::new(0, 30),
            iterators: vec![ForeachIterator {
                vars: vec!["k".into(), "v".into()],
                vars_word: None,
                list_arg: "$d".into(),
                list_braced: false,
            }],
            body: Script::new(),
            body_span: Span::new(20, 25),
            is_lmap: false,
            raw_args: vec![],
            is_dict_iteration: false,
            is_array_iteration: false,
            is_file_iteration: false,
            raw_tokens: None,
        }]);
        assert_eq!(defs_from_ir_script(&script), vec!["k", "v"]);
    }

    #[test]
    fn defs_from_catch() {
        let script = Script::from_statements(vec![Statement::Catch {
            span: Span::new(0, 30),
            body: Script::from_statements(vec![Statement::AssignConst {
                span: Span::new(7, 14),
                name: "inner".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            }]),
            body_span: Span::new(6, 15),
            result_var: Some("result".into()),
            options_var: None,
            raw_args: vec![],
            tokens: None,
        }]);
        let d = defs_from_ir_script(&script);
        assert!(d.contains(&"inner".to_string()));
        assert!(d.contains(&"result".to_string()));
    }

    #[test]
    fn tokenise_simple_command() {
        let words = tokenise_to_words("set x 1", &CommandRegistry::build_default());
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, vec!["set", "x", "1"]);
        assert!(words.iter().all(|w| !w.substituted));
    }

    #[test]
    fn tokenise_keeps_both_spellings_and_the_substitution_flag() {
        let words = tokenise_to_words("set $x {a $b}", &CommandRegistry::build_default());
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        let raws: Vec<&str> = words.iter().map(|w| w.raw.as_str()).collect();
        // The reconstructed text canonicalises the substitution to its braced
        // spelling (`$x` → `${x}`, the same form an IR statement's arguments
        // carry) and de-braces a braced word; raw keeps what was written. A
        // delimited word's closer is one past its span, so the braced word's
        // raw spelling stops at `b`.
        assert_eq!(texts, vec!["set", "${x}", "a $b"]);
        assert_eq!(raws, vec!["set", "$x", "{a $b"]);
        assert_eq!(
            words.iter().map(|w| w.substituted).collect::<Vec<_>>(),
            vec![false, true, false]
        );
        assert!(words[2].braced_literal, "`{{a $b}}` is a literal word");
    }

    #[test]
    fn a_text_split_again_gives_the_same_words_after_the_kept_answers_are_dropped() {
        let spell =
            |text: &str| format!("{:?}", tokenise_command_words(text, LexerConfig::default()));
        let first = spell("set a [b]; c {d}");
        assert_eq!(spell("set a [b]; c {d}"), first);
        let long = "x ".repeat(1 << 19);
        for text in [format!("{long}1"), format!("{long}y")] {
            assert_eq!(
                tokenise_command_words(&text, LexerConfig::default())[0].len(),
                (1 << 19) + 1
            );
        }
        assert_eq!(spell("set a [b]; c {d}"), first);
    }

    #[test]
    fn tokenise_preserves_release_aware_argument_expansion() {
        let config_for = |dialect| {
            let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
            LexerConfig::from_grammar(registry.profile().unwrap().grammar)
        };

        let tcl90 = tokenise_command_words("cmd {*}$x {*}{a b}", config_for("tcl9.0"));
        let words = &tcl90[0];
        assert_eq!(
            words
                .iter()
                .map(CommandWord::invocation_word)
                .map(InvocationWord::kind)
                .collect::<Vec<_>>(),
            vec![
                tcl_registry::InvocationWordKind::Literal,
                tcl_registry::InvocationWordKind::Expanded,
                tcl_registry::InvocationWordKind::Expanded,
            ]
        );

        let tcl84 = tokenise_command_words("cmd {*}$x {*}{a b}", config_for("tcl8.4"));
        assert!(
            tcl84[0].iter().all(|word| !word.expanded),
            "Tcl 8.4 predates argument expansion"
        );
    }

    #[test]
    fn variable_write_projection_marks_expanded_set_opaque() {
        let registry = CommandRegistry::build_default();
        let commands = tokenise_command_words("set {*}{x 99}", LexerConfig::default());
        let effects = variable_write_effects_from_commands(&commands, &registry);
        assert!(effects.names.is_empty());
        assert!(effects.opaque);
    }

    #[test]
    fn variable_write_projection_keeps_all_trailing_regexp_targets() {
        let registry = CommandRegistry::build_default();
        let commands = tokenise_command_words(
            "regexp {(a)(b)} ab whole first second",
            LexerConfig::default(),
        );
        let effects = variable_write_effects_from_commands(&commands, &registry);
        assert_eq!(effects.names, ["whole", "first", "second"]);
        assert!(!effects.opaque);
    }

    /// An unbind defines its targets after reading their existence (#2263);
    /// a computed target stays the dynamic-name owner's.
    #[test]
    fn variable_write_effects_define_and_read_an_unbinds_targets() {
        let registry = CommandRegistry::build_default();
        let commands =
            tokenise_command_words("unset -nocomplain a; ::unset b", LexerConfig::default());
        let effects = variable_write_effects_from_commands(&commands, &registry);
        assert_eq!(effects.names, ["a", "b"]);
        assert_eq!(effects.read_names, ["a", "b"]);
        assert!(!effects.opaque);
        let computed = tokenise_command_words("unset $n", LexerConfig::default());
        let effects = variable_write_effects_from_commands(&computed, &registry);
        assert!(effects.names.is_empty() && !effects.opaque);
    }

    #[test]
    fn collect_expr_command_nodes() {
        let expr = ExprNode::Command {
            text: "[set x 1]".into(),
            start: 0,
            end: 9,
        };
        let mut cmds = Vec::new();
        collect_expr_commands(&expr, &mut cmds);
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0], "[set x 1]");
    }

    #[test]
    fn compiled_word_surfaces_only_execute_when_unbraced() {
        let registry = CommandRegistry::build_default();
        let commands = |braced| {
            expression_command_substitutions(
                &ExprNode::CompiledWord {
                    text: "prefix[set x 1]".into(),
                    braced,
                },
                &registry,
                None,
            )
            .commands
        };

        assert_eq!(commands(false)[0][0].text, "set");
        assert!(commands(true).is_empty());
    }

    /// The commands of `surface` a statement's substitution recovers, under
    /// the 8.6 registry.
    fn recovered(surface: &str) -> EvaluatedCommandSubstitutions {
        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        command_substitutions_in_surfaces_with_replay(
            &[surface],
            false,
            false,
            registry,
            None,
            None,
        )
    }

    /// The head spelling of each command, sorted.
    fn heads<'a>(commands: impl IntoIterator<Item = &'a Vec<CommandWord>>) -> Vec<&'a str> {
        let mut heads: Vec<&str> = commands
            .into_iter()
            .filter_map(|words| words.first())
            .map(|word| word.text.as_str())
            .collect();
        heads.sort_unstable();
        heads
    }

    /// Every script a recovered command runs in this frame is the statement's:
    /// `[catch {incr x}]` writes `x`, and so does `[catch "incr x"]`, whose
    /// word substitutes nothing. A script that runs in another frame is not,
    /// and a protected one that is run-time data is not known text: the walk
    /// is incomplete.
    #[test]
    fn a_script_run_in_this_frame_is_descended_and_no_other_is() {
        let one = recovered("[catch {incr x}]");
        assert_eq!(heads(&one.commands), ["catch"]);
        assert_eq!(heads(&one.in_frame_commands), ["incr"]);
        assert_eq!(one.in_frame_texts, ["incr x"]);

        let two = recovered("[catch {catch {incr x}}]");
        assert_eq!(heads(&two.in_frame_commands), ["catch", "incr"]);
        assert_eq!(two.in_frame_texts, ["catch {incr x}", "incr x"]);

        let in_expr = recovered("[catch {expr {[incr x] + 1}}]");
        assert_eq!(heads(&in_expr.in_frame_commands), ["expr", "incr"]);

        let in_substitution = recovered("[catch {set y [incr x]}]");
        assert_eq!(heads(&in_substitution.in_frame_commands), ["incr", "set"]);

        let handlers = recovered("[try {incr x} on error {} {incr y} finally {incr z}]");
        assert_eq!(handlers.in_frame_texts, ["incr x", "incr y", "incr z"]);

        let quoted = recovered("[catch \"incr x; set y 2\"]");
        assert_eq!(heads(&quoted.in_frame_commands), ["incr", "set"]);
        assert_eq!(quoted.in_frame_texts, ["incr x; set y 2"]);
        assert!(!quoted.opaque);
        let nested_quoted = recovered("[catch \"catch {incr x}\"]");
        assert_eq!(heads(&nested_quoted.in_frame_commands), ["catch", "incr"]);

        for script in [
            "[if {1} {incr x}]",
            "[foreach v {1} {incr x}]",
            "[while {1} {incr x}]",
            "[time {incr x}]",
            "[switch a {a {incr x}}]",
            "[switch a {a - b {incr x}}]",
            "[switch a a - b {incr x}]",
            "[switch a \"a \\{incr x\\}\"]",
            "[catch \"incr x\\n\"]",
            "[subst {<[incr x]>}]",
            "[interp eval {} {incr x}]",
            "[interp eval $child {incr x}]",
        ] {
            let embedded = recovered(script);
            assert_eq!(heads(&embedded.protected_commands), ["incr"], "{script}");
            assert!(!embedded.opaque, "{script}");
        }
        for script in ["[eval {incr x}]", "[eval incr x]", "[uplevel 0 {incr x}]"] {
            let embedded = recovered(script);
            assert_eq!(heads(&embedded.in_frame_commands), ["incr"], "{script}");
            assert!(embedded.protected_commands.is_empty(), "{script}");
        }
        let later = recovered("[eval {incr x; incr y}]");
        assert_eq!(later.protected_commands.len(), 1);
        for other in [
            "[uplevel 1 {incr x}]",
            "[namespace eval n {incr x}]",
            "[apply {{} {incr x}}]",
            "[proc q {} {incr x}]",
            "[subst -nocommands {[incr x]}]",
            "[namespace code {incr x}]",
            "[namespace code $script]",
            "[after 100 {incr x}]",
            "[interp eval child {incr x}]",
            "[interp eval {a b} {incr x}]",
            "[console eval {incr x}]",
            "[consoleinterp eval {incr x}]",
            "[consoleinterp record {incr x}]",
            "[itcl::body C::m {} {incr x}]",
            "[itcl::configbody C::v {incr x}]",
            "[generator define g {} {incr x}]",
            "[snit::compile type ::t {incr x}]",
        ] {
            let embedded = recovered(other);
            assert!(
                !heads(&embedded.in_frame_commands).contains(&"incr")
                    && embedded
                        .in_frame_texts
                        .iter()
                        .all(|text| !text.contains("incr"))
                    && !embedded.opaque,
                "{other}"
            );
        }
        for computed in [
            "[catch $script]",
            "[catch [list incr x]]",
            "[catch \"incr $name\"]",
            "[catch {*}$script]",
            "[switch a $list]",
            "[switch a [list a {incr x}]]",
            "[try $script on error {} {}]",
        ] {
            let embedded = recovered(computed);
            assert!(
                embedded.opaque
                    && !heads(&embedded.in_frame_commands).contains(&"incr")
                    && embedded
                        .in_frame_texts
                        .iter()
                        .all(|text| !text.contains("incr")),
                "{computed}"
            );
        }
        assert!(!recovered("[catch {incr x}]").opaque);
    }

    #[test]
    fn complete_substitution_inventory_preserves_expression_sibling_order() {
        let registry = CommandRegistry::build_default();
        let embedded = command_substitutions_in_surfaces_with_replay(
            &["[expr {[rename aaa {}; rename eval aaa; set _ 0]}] [aaa {set x 6}]"],
            false,
            false,
            &registry,
            None,
            None,
        );
        let heads = |commands: Vec<&Vec<CommandWord>>| {
            commands
                .into_iter()
                .map(|words| words[0].text.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            heads(embedded.all_commands().collect()),
            ["rename", "rename", "set", "expr", "aaa"]
        );
        assert_eq!(heads(embedded.commands.iter().collect()), ["expr", "aaa"]);
        assert_eq!(
            heads(embedded.in_frame_commands.iter().collect()),
            ["rename", "rename", "set"]
        );
        assert!(!embedded.opaque);
    }

    #[test]
    fn defs_from_expr_set_command() {
        let reg = CommandRegistry::build_default();
        let expr = ExprNode::Command {
            text: "[set x 1]".into(),
            start: 0,
            end: 9,
        };
        let d = defs_from_expr(&expr, &reg);
        assert!(
            d.contains(&"x".to_string()),
            "should find set's VarWrite; got {d:?}"
        );
    }

    /// Out-vars a condition-embedded `[cmd …]` contributes, as
    /// [`condition_command_out_vars`] sees them.
    fn cond_out_vars(cmd_text: &str) -> Vec<String> {
        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        let expr = ExprNode::Command {
            text: format!("[{cmd_text}]"),
            start: 0,
            end: 0,
        };
        condition_command_out_vars(&expr, registry)
    }

    #[test]
    fn expanded_words_do_not_manufacture_condition_out_vars() {
        // Tcl 9.0.4 expands the list into extra `catch` arguments, reports
        // wrong-arity, and creates neither `x` nor `result`. Source positions
        // before expansion therefore cannot be used as registry role indices.
        assert!(cond_out_vars("catch {*}{set x 1} result").is_empty());
    }

    /// The registry's `ArgRole::VarWrite` query must answer for every command
    /// a `catch` / `scan` / `gets` / `regexp` name list would cover.
    #[test]
    fn registry_query_covers_the_deleted_hardcoded_four() {
        for (cmd_text, expected) in [
            ("catch {error x} msg opts", vec!["msg", "opts"]),
            ("scan $t {%d %d} a b", vec!["a", "b"]),
            ("gets $fp line", vec!["line"]),
            ("regexp {(a)(b)} $s m p q", vec!["m", "p", "q"]),
            // The switch-skipping the hand-rolled `regexp` loop did by hand
            // is the registry resolver's job now.
            ("regexp -nocase -- $re $s m", vec!["m"]),
        ] {
            let got = cond_out_vars(cmd_text);
            for name in &expected {
                assert!(
                    got.iter().any(|v| v == name),
                    "`{cmd_text}` must still yield `{name}`; got {got:?}"
                );
            }
        }
    }

    /// …and it exceeds that list: commands the hardcoded four never covered,
    /// each verified against tclsh 9.0.4 / 8.6.14 first.
    #[test]
    fn registry_query_exceeds_the_deleted_hardcoded_four() {
        for (cmd_text, expected) in [
            // `proc bar {lst} {if {[set idx [lsearch $lst foo]] > -1} {puts $idx}}`
            // `bar {a foo b}` → 1
            ("set idx [lsearch $lst foo]", vec!["idx"]),
            // `proc loopy {} {set i 0; while {[incr i] < 3} {puts $i}}` → 1 2
            ("incr i", vec!["i"]),
            // `proc lass {lst} {lassign $lst a b; puts "$a-$b"}`
            // `lass {1 2}` → 1-2
            ("lassign $lst a b", vec!["a", "b"]),
            // `proc binscan {} {binary scan "AB" H2H2 hi lo; puts "$hi $lo"}`
            // → 41 42
            ("binary scan $d H2H2 hi lo", vec!["hi", "lo"]),
            // `regsub` writes its result variable.
            ("regsub $re $s $r out", vec!["out"]),
        ] {
            let got = cond_out_vars(cmd_text);
            for name in &expected {
                assert!(
                    got.iter().any(|v| v == name),
                    "`{cmd_text}` must yield `{name}`; got {got:?}"
                );
            }
        }
    }

    /// A `Plain` body (`catch`'s script) runs in the caller's own frame, so
    /// its writes are harvested; a destroyer is not a definition.
    #[test]
    fn condition_out_vars_descends_plain_bodies_but_skips_destroyers() {
        let got = cond_out_vars("catch {set inner 1} msg");
        assert!(got.iter().any(|v| v == "inner"), "got {got:?}");
        assert!(got.iter().any(|v| v == "msg"), "got {got:?}");

        // tclsh 9.0.4 / 8.6.14:
        // `proc t {} {if {[catch {unset gone}]} {puts $gone}}`
        // `catch {t} err` → 1, err → `can't read "gone": no such variable`
        let got = cond_out_vars("catch {unset gone}");
        assert!(
            !got.iter().any(|v| v == "gone"),
            "`unset` destroys rather than defines; got {got:?}"
        );
    }

    /// A dynamic target contributes no *name* — `push_out_var` only accepts a
    /// bare identifier, so `set $n 1` in a condition stays silent rather than
    /// inventing a def called `n`.
    #[test]
    fn condition_out_vars_ignores_a_dynamic_target() {
        let got = cond_out_vars("set $n 1");
        assert!(got.is_empty(), "got {got:?}");
    }

    /// A command word that is itself a substitution names
    /// an unknown command, so nothing may be harvested from it — not even when
    /// its *content* spelling collides with a builtin.
    ///
    /// tclsh 9.0.4 / 8.6.14: `proc f {set} {if {[$set length foo]} {puts
    /// $length}}; f string` runs `string length foo` and then errors
    /// `can't read "length": no such variable`.
    #[test]
    fn condition_out_vars_ignores_a_substituted_command_head() {
        for cmd_text in ["$set length foo", "$catch {error x} msg", "[pick] $fp line"] {
            let got = cond_out_vars(cmd_text);
            assert!(
                got.is_empty(),
                "`{cmd_text}` has a computed head; nothing is knowable about \
what it writes, got {got:?}"
            );
        }
    }

    /// TP control for the pair above: the same words under a *literal* head
    /// keep harvesting, so the guard keys on substitution rather than on the
    /// spelling.
    #[test]
    fn condition_out_vars_still_harvests_a_literal_head() {
        assert!(
            cond_out_vars("set length foo")
                .iter()
                .any(|v| v == "length")
        );
        assert!(
            cond_out_vars("catch {error x} msg")
                .iter()
                .any(|v| v == "msg")
        );
        assert!(cond_out_vars("gets $fp line").iter().any(|v| v == "line"));
    }

    #[test]
    fn runtime_selected_method_namespace_inventory_requires_absolute_heads() {
        let registry = tcl_registry::default_registry();
        let module = crate::lowering::lower_to_ir(
            "interp alias {} e {} expr\n\
             oo::class create C {\n\
                 method helper {} {::return 42}\n\
                 method m {} {::set unused [my helper]; ::puts done}\n\
                 method dynamic {cmd} {$cmd value}\n\
                 method global_body {} {::uplevel #0 {set x 1}}\n\
                 method exact {p} {::return [::expr {$p + 1}]}\n\
                 method exact_info {p} {::if {[::info exists p]} {::puts yes}}\n\
                 method exact_regex {s} {::set re {a+}; ::regexp $re $s}\n\
                 method nested_alias {p} {::set x [e {$p + 1}]}\n\
             }",
            registry,
        );
        assert!(!requires_runtime_command_namespace(
            &module.methods["::C::helper"].body,
            registry
        ));
        assert!(
            requires_runtime_command_namespace(&module.methods["::C::m"].body, registry),
            "the receiver namespace can shadow TclOO's injected `my` command"
        );
        assert!(
            !requires_runtime_command_namespace(&module.methods["::C::dynamic"].body, registry),
            "a computed head is already an opaque CFG barrier, not a lexical fallback dependency"
        );
        assert!(
            !requires_runtime_command_namespace(&module.methods["::C::global_body"].body, registry),
            "uplevel #0 selects the exact global namespace for its nested body"
        );
        for name in ["::C::exact", "::C::exact_info", "::C::exact_regex"] {
            let body = &module.methods[name].body;
            assert!(
                !requires_runtime_command_namespace(body, registry),
                "absolute-only method {name} must remain analysable: {body:#?}"
            );
        }
        assert!(
            requires_runtime_command_namespace(&module.methods["::C::nested_alias"].body, registry),
            "a relative nested binding consumed by typed lowering can be shadowed by the object namespace"
        );
        assert!(
            matches!(
                module.methods["::C::exact"].body.statements.first(),
                Some(Statement::Return { expr: Some(_), .. })
            ),
            "absolute nested expr must retain typed return IR: {:#?}",
            module.methods["::C::exact"].body
        );
        assert!(
            matches!(
                module.methods["::C::exact_info"].body.statements.first(),
                Some(Statement::If { .. })
            ),
            "absolute if must retain typed control IR: {:#?}",
            module.methods["::C::exact_info"].body
        );
        assert!(
            matches!(
                module.methods["::C::exact_regex"].body.statements.first(),
                Some(Statement::AssignConst { .. })
            ),
            "absolute set must retain typed assignment IR: {:#?}",
            module.methods["::C::exact_regex"].body
        );
    }
}
