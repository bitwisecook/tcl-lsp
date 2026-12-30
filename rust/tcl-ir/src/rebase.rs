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

//! Offset rebasing for IR and CFG spans.
//!
//! A procedure body is memoised by its source, not its position, so a body
//! that is unchanged but shifted (lines inserted above it) is reused. Its
//! retained spans are absolute, though, so the reuse shifts each by the
//! difference between the old and the new definition offset, after which the
//! IR is byte-identical to one built at the new position. `ExprNode` carries
//! offsets relative to a statement span, so it needs no rebasing, but the
//! absolute `expr_base` / `condition_base` anchors those offsets map through
//! do. A fact attached to a command shifts its own offsets ([`Rebase`]).

use tcl_lexer::Span;

use crate::cfg::{BodyErrorContext, Function, Terminator};
use crate::facts::Rebase;
use crate::{CommandTokens, Facts, Script, Statement};
use tcl_source::words::WordExpr;
use tcl_source::words::WordPart;

/// Shift every absolute span a CFG retains by `delta` bytes (signed): its
/// block statements and terminators, loop nodes, opaque `catch` bodies,
/// inlined-body error sites, binding sites and condition owners.
pub fn rebase_function<F: Facts>(cfg: &mut Function<F>, delta: i64) {
    if delta == 0 {
        return;
    }
    for block in cfg.blocks.values_mut() {
        for stmt in &mut block.statements {
            rebase_statement(stmt, delta);
        }
        if let Some(term) = &mut block.terminator {
            rebase_terminator(term, delta);
        }
    }
    for loop_node in cfg.loop_nodes.values_mut() {
        shift(&mut loop_node.span, delta);
        rebase_statement(&mut loop_node.statement, delta);
    }
    cfg.opaque_catch_bodies = std::mem::take(&mut cfg.opaque_catch_bodies)
        .into_iter()
        .map(|(mut span, mut body)| {
            shift(&mut span, delta);
            for stmt in &mut body.statements {
                rebase_statement(stmt, delta);
            }
            (span, body)
        })
        .collect();
    // Inlined-body error sites carry absolute spans too; without shifting them
    // a cache-hit, offset-rebased unit keeps stale offsets for error-region
    // mapping and explorer views.
    for site in &mut cfg.inline_body_error_sites {
        shift(&mut site.span, delta);
        shift(&mut site.region, delta);
        if let BodyErrorContext::Arm(pattern) = &mut site.context {
            shift(pattern, delta);
        }
    }
    for site in cfg.command_binding_sites.iter_mut() {
        shift(&mut site.span, delta);
        if let Some(tokens) = &mut site.source_tokens {
            rebase_command_tokens(tokens, delta);
        }
    }
    for site in cfg
        .command_boundary_sites
        .values_mut()
        .chain(cfg.condition_binding_sites.values_mut())
    {
        shift(&mut site.span, delta);
        if let Some(tokens) = &mut site.source_tokens {
            rebase_command_tokens(tokens, delta);
        }
    }
    cfg.condition_owners = std::mem::take(&mut cfg.condition_owners)
        .into_iter()
        .map(|(mut condition, mut owner)| {
            shift(&mut condition, delta);
            shift(&mut owner.command, delta);
            (condition, owner)
        })
        .collect();
}

/// Shift one span by `delta`, clamping at zero and at `u32::MAX`.
pub fn rebase_span(span: &mut Span, delta: i64) {
    shift(span, delta);
}

/// [`rebase_span`] for an optional span.
pub fn rebase_optional_span(span: &mut Option<Span>, delta: i64) {
    shift_opt(span, delta);
}

fn shift(span: &mut Span, delta: i64) {
    let start = (i64::from(span.start()) + delta).max(0);
    let end = (i64::from(span.end()) + delta).max(0);
    // `start`/`end` are clamped to `>= 0`; spans are `u32` offsets, so a
    // shifted offset past `u32::MAX` is degenerate and clamps to the max.
    let start = u32::try_from(start).unwrap_or(u32::MAX);
    let end = u32::try_from(end).unwrap_or(u32::MAX);
    *span = Span::new(start, end);
}

fn shift_opt(span: &mut Option<Span>, delta: i64) {
    if let Some(span) = span {
        shift(span, delta);
    }
}

/// Shift an absolute expression-text anchor (`expr_base` / `condition_base`)
/// — same clamping as [`shift`].
fn shift_base(base: &mut Option<u32>, delta: i64) {
    if let Some(b) = base {
        let shifted = (i64::from(*b) + delta).max(0);
        *b = u32::try_from(shifted).unwrap_or(u32::MAX);
    }
}

fn rebase_tokens<F: Facts>(tokens: &mut Option<CommandTokens<F>>, delta: i64) {
    if let Some(tokens) = tokens {
        rebase_command_tokens(tokens, delta);
    }
}

/// Shift every span of one command's tokens and of the facts attached to them.
pub fn rebase_command_tokens<F: Facts>(tokens: &mut CommandTokens<F>, delta: i64) {
    let bpf = tokens
        .source_bpf_command
        .take()
        .filter(|binding| binding.matches_tokens(tokens));
    for span in &mut tokens.argv {
        shift(span, delta);
    }
    for span in &mut tokens.all_tokens {
        shift(span, delta);
    }
    for word in &mut tokens.word_exprs {
        rebase_source_word(word, delta);
    }
    tokens.facts.rebase(delta);
    tokens.source_bpf_command = bpf.and_then(|binding| binding.rebased(delta));
}

/// Rebase the source sites retained by the structured word compatibility view.
pub fn rebase_source_word(word: &mut WordExpr, delta: i64) {
    match word {
        WordExpr::Literal { source, .. }
        | WordExpr::BracedLiteral { source, .. }
        | WordExpr::Variable { source, .. }
        | WordExpr::CommandSubstitution { source, .. }
        | WordExpr::Opaque { source, .. } => shift(&mut source.span, delta),
        WordExpr::Template { parts, source, .. } => {
            shift(&mut source.span, delta);
            for part in parts {
                rebase_word_part(part, delta);
            }
        }
        WordExpr::Expand { source, word } => {
            shift(&mut source.span, delta);
            rebase_source_word(word, delta);
        }
    }
}

/// Rebase one lexical template part.
fn rebase_word_part(part: &mut WordPart, delta: i64) {
    match part {
        WordPart::Text { source, .. }
        | WordPart::Variable { source, .. }
        | WordPart::CommandSubstitution { source, .. }
        | WordPart::Opaque { source, .. } => shift(&mut source.span, delta),
    }
}

/// Shift every absolute span in `script`'s statements by `delta` bytes.  Used
/// to normalise a procedure body to offset 0 before interning it as a
/// salsa-native lattice key (and reused for nested
/// `Try` bodies during unit rebasing).
pub fn rebase_script<F: Facts>(script: &mut Script<F>, delta: i64) {
    if delta == 0 {
        return;
    }
    for stmt in &mut script.statements {
        rebase_statement(stmt, delta);
    }
    for site in script.command_binding_sites.iter_mut() {
        shift(&mut site.span, delta);
        if let Some(tokens) = &mut site.source_tokens {
            rebase_command_tokens(tokens, delta);
        }
    }
}

/// Shift every span of one CFG terminator.
pub fn rebase_terminator<F: Facts>(term: &mut Terminator<F>, delta: i64) {
    match term {
        Terminator::Goto { span, .. } | Terminator::Complete { span, .. } => shift_opt(span, delta),
        Terminator::Return {
            span,
            value_word,
            expr_base,
            ..
        } => {
            shift_opt(span, delta);
            shift_base(expr_base, delta);
            if let Some(word) = value_word {
                rebase_source_word(word, delta);
            }
        }
        Terminator::Branch {
            span,
            condition_base,
            ..
        } => {
            shift_opt(span, delta);
            shift_base(condition_base, delta);
        }
    }
}

/// Shift every span of one statement and the scripts nested in it.
pub fn rebase_statement<F: Facts>(stmt: &mut Statement<F>, delta: i64) {
    match stmt {
        Statement::AssignConst {
            span, value_span, ..
        } => {
            shift(span, delta);
            shift_opt(value_span, delta);
        }
        Statement::Incr { span, .. } | Statement::NativeCall { span, .. } => shift(span, delta),
        Statement::Return {
            span,
            value_word,
            tokens,
            expr_base,
            ..
        } => {
            shift(span, delta);
            shift_base(expr_base, delta);
            rebase_tokens(tokens, delta);
            if let Some(word) = value_word {
                rebase_source_word(word, delta);
            }
        }
        Statement::AssignExpr {
            span, expr_base, ..
        }
        | Statement::ExprEval {
            span, expr_base, ..
        } => {
            shift(span, delta);
            shift_base(expr_base, delta);
        }
        Statement::AssignValue { span, tokens, .. }
        | Statement::Call { span, tokens, .. }
        | Statement::Barrier { span, tokens, .. } => {
            shift(span, delta);
            rebase_tokens(tokens, delta);
        }
        Statement::Block {
            span, body, tokens, ..
        }
        | Statement::UpFrame {
            span, body, tokens, ..
        } => {
            shift(span, delta);
            rebase_script(body, delta);
            rebase_tokens(tokens, delta);
        }
        Statement::If { .. } | Statement::Try { .. } | Statement::Switch { .. } => {
            rebase_branching_statement(stmt, delta);
        }
        Statement::For { .. }
        | Statement::While { .. }
        | Statement::Foreach { .. }
        | Statement::Catch { .. } => {
            rebase_loop_statement(stmt, delta);
        }
    }
}

/// Rebase the span-bearing looping/catch statements (`For` / `While` /
/// `Foreach` / `Catch`).  Split out of [`rebase_statement`] so each function
/// stays small.
fn rebase_loop_statement<F: Facts>(stmt: &mut Statement<F>, delta: i64) {
    match stmt {
        Statement::For {
            span,
            init,
            init_span,
            next,
            next_span,
            condition_span,
            condition_base,
            body,
            body_span,
            raw_tokens,
            ..
        } => {
            shift(span, delta);
            shift(init_span, delta);
            shift(condition_span, delta);
            shift_base(condition_base, delta);
            shift(next_span, delta);
            shift(body_span, delta);
            rebase_script(init, delta);
            rebase_script(next, delta);
            rebase_script(body, delta);
            if let Some(tokens) = raw_tokens.as_deref_mut() {
                rebase_command_tokens(tokens, delta);
            }
        }
        Statement::While {
            span,
            condition_span,
            condition_base,
            body,
            body_span,
            raw_tokens,
            ..
        } => {
            shift(span, delta);
            shift(condition_span, delta);
            shift_base(condition_base, delta);
            shift(body_span, delta);
            rebase_script(body, delta);
            rebase_tokens(raw_tokens, delta);
        }
        Statement::Foreach {
            span,
            body,
            body_span,
            raw_tokens,
            ..
        } => {
            shift(span, delta);
            shift(body_span, delta);
            rebase_script(body, delta);
            rebase_tokens(raw_tokens, delta);
        }
        Statement::Catch {
            span,
            body,
            body_span,
            tokens,
            ..
        } => {
            shift(span, delta);
            shift(body_span, delta);
            rebase_script(body, delta);
            rebase_tokens(tokens, delta);
        }
        _ => unreachable!("rebase_loop_statement called on non-loop statement"),
    }
}

/// Rebase the span-bearing branching statements (`If` / `Try` / `Switch`).
/// Split out of [`rebase_statement`] so each function stays small.
fn rebase_branching_statement<F: Facts>(stmt: &mut Statement<F>, delta: i64) {
    match stmt {
        Statement::If {
            span,
            clauses,
            else_body,
            else_span,
        } => {
            shift(span, delta);
            shift_opt(else_span, delta);
            for clause in clauses {
                shift(&mut clause.condition_span, delta);
                shift_base(&mut clause.condition_base, delta);
                shift(&mut clause.body_span, delta);
                rebase_script(&mut clause.body, delta);
            }
            if let Some(body) = else_body {
                rebase_script(body, delta);
            }
        }
        Statement::Try {
            span,
            body,
            body_span,
            handlers,
            finally_body,
            finally_span,
            ..
        } => {
            shift(span, delta);
            shift(body_span, delta);
            shift_opt(finally_span, delta);
            rebase_script(body, delta);
            for handler in handlers {
                shift(&mut handler.body_span, delta);
                rebase_script(&mut handler.body, delta);
            }
            if let Some(finally) = finally_body {
                rebase_script(finally, delta);
            }
        }
        Statement::Switch {
            span,
            subject_span,
            arms,
            default_body,
            default_span,
            ..
        } => {
            shift(span, delta);
            shift(subject_span, delta);
            shift_opt(default_span, delta);
            for arm in arms {
                shift(&mut arm.pattern_span, delta);
                shift_opt(&mut arm.body_span, delta);
                if let Some(body) = &mut arm.body {
                    rebase_script(body, delta);
                }
            }
            if let Some(body) = default_body {
                rebase_script(body, delta);
            }
        }
        _ => unreachable!("rebase_branching_statement called on non-branching statement"),
    }
}
