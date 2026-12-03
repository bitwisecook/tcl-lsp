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

//! The framework front-end: a `.bpftcl` source string → a priority-ordered
//! [`BpfModule`] of typed programs.
//!
//! F5-inspired `when <EVENT> priority N { body }` blocks define programs, but in
//! a *separate* event space: we load the profile-stamped `bpf` registry (not
//! iRules), so `when` flows through as a generic [`Statement::Call`] rather than
//! the F5 `::when::` lowering. We recognise that call, map the event via our own
//! table, and re-lower each handler body independently.

use tcl_compiler::command_binding::ir::{Module, Statement};
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
use tcl_registry::bpf_op::BpfDeclKind;
use tcl_registry::model::ingress::static_context_for;

use crate::deploy::resolve_attach;
use crate::diag::{BpfDiag, BpfError};
use crate::event::{BpfEventId, event_id, known_event_names, prog_type_of};
use crate::ir::{BpfModule, BpfProgramDecl, ProgType};
use crate::lower::{lower_prepared_function, parse_int};
use crate::source::{BpfSourceScript, OriginalBpfSource, lower_bpf_source};

/// Compile a `.bpftcl` translation unit into a bundle of typed programs.
///
/// # Errors
/// Returns the first [`BpfError`] encountered (bad event, out-of-subset
/// construct, type error, …).
pub fn compile_module(source: &str) -> Result<BpfModule, BpfError> {
    // The BPF profile provides the typed verbs + `when` *and* its exact Tcl 9.0
    // embedding facts. This is deliberately NOT the iRules dialect, and the BPF
    // `when` spec carries no lowering hook, so `when` stays a generic call we
    // re-lower ourselves — a separate event space from F5's `::when::`.
    let registry = bpf_registry();
    let module = lower_bpf_source(source, registry);
    let phase = BpfSourceScript::from_module(&module, registry)?;
    let source = phase.original_source();

    let mut programs = Vec::new();
    let mut saw_when = false;

    for stmt in &phase.script().statements {
        let kind = source.declaration_kind(stmt, registry, BpfDiag::OutOfSubset)?;
        if matches!(stmt, Statement::Call { .. }) && kind == Some(BpfDeclKind::When) {
            saw_when = true;
            programs.push(lower_when_decl(stmt, &phase, &module, registry)?);
        }
    }

    // When a `when` block is present, only `when` calls and recognised
    // declarations (`is_decl`) are consumed. Any other top-level statement —
    // a stray `drop`, `load16 …`, `set …`, or an unknown command — would be
    // silently dropped from the emitted program with no diagnostic, a silent
    // mishandle. Reject it instead.
    if saw_when {
        for stmt in &phase.script().statements {
            let kind = source.declaration_kind(stmt, registry, BpfDiag::OutOfSubset)?;
            let is_when = matches!(stmt, Statement::Call { .. }) && kind == Some(BpfDeclKind::When);
            if !is_when && !is_decl(stmt, registry, source)? {
                let (name, span) = stray_stmt_info(stmt);
                return Err(BpfError::new(
                    BpfDiag::StrayTopLevel,
                    span,
                    format!(
                        "top-level `{name}` is not a `when` block or a declaration; \
                         it would be silently dropped — move it inside a `when` handler"
                    ),
                ));
            }
        }
    }

    // No framework envelope: treat the top level (minus profile/field decls) as a
    // single anonymous SOCKET_FILTER program (the raw-DSL path, handy for tests).
    if !saw_when {
        let body = phase.clone().without_declarations(registry)?;
        if !body.script().statements.is_empty() {
            let cfg = body.prepare_function(&module, "main", ProgType::SocketFilter, registry)?;
            let program = lower_prepared_function(&cfg, ProgType::SocketFilter, registry)?;
            programs.push(BpfProgramDecl {
                event: "SOCKET_FILTER".to_owned(),
                event_id: crate::event::event_id_for_prog_type(ProgType::SocketFilter).ok_or_else(
                    || {
                        BpfError::new(
                            BpfDiag::Internal,
                            Span::empty(0),
                            "implicit socket program has no unique registry event",
                        )
                    },
                )?,
                priority: 500,
                program,
                attach: None,
                source_base: 0,
            });
        }
    }

    // Hang the (optional) deployment target off each program it governs.
    resolve_attach(phase.script(), &mut programs, registry, source)?;

    // Deterministic order: ascending priority (lower = runs first, F5-style),
    // then event name as a tiebreaker.
    programs.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.event_id.spec().name.cmp(b.event_id.spec().name))
    });

    let module = BpfModule { programs };

    // Two handlers of the *same* event at the *same* priority have no
    // deterministic order — the priority sort cannot distinguish them and
    // the event-name tiebreaker is identical. That is an ambiguous
    // composition; reject it rather than emit a non-deterministic chain
    // ("sorting independent object files is not sufficient").
    if let Some((event, priority)) = crate::compose::ambiguous_priorities(&module)
        .into_iter()
        .next()
    {
        return Err(BpfError::new(
            BpfDiag::AmbiguousComposition,
            Span::empty(0),
            format!(
                "two `when {event}` handlers share priority {priority}; give each a \
                 distinct priority so their composition order is deterministic"
            ),
        ));
    }

    Ok(module)
}

/// The canonical BPF registry, with the BPF profile and its Tcl 9.0 embedding
/// stamped by the registry owner.
fn bpf_registry() -> &'static CommandRegistry {
    static_context_for("bpf").commands()
}

/// The default handler priority when the `when` header names none
/// (F5-inspired: lower runs first).
const DEFAULT_PRIORITY: u32 = 500;

pub(crate) struct SelectedWhenDeclaration<'a> {
    phase: &'a BpfSourceScript,
    statement: &'a Statement,
    body: OriginalBpfSource,
    event: String,
    event_id: BpfEventId,
    prog_type: ProgType,
    priority: u32,
}

impl SelectedWhenDeclaration<'_> {
    pub(crate) fn original_body(&self) -> (&BpfSourceScript, &Statement, &OriginalBpfSource) {
        (self.phase, self.statement, &self.body)
    }
}

pub(crate) fn select_when_declaration<'a>(
    statement: &'a Statement,
    phase: &'a BpfSourceScript,
    registry: &CommandRegistry,
) -> Result<SelectedWhenDeclaration<'a>, BpfError> {
    let source = phase.original_source();
    if source.declaration_kind(statement, registry, BpfDiag::BadArity)? != Some(BpfDeclKind::When) {
        return Err(BpfError::new(
            BpfDiag::BadArity,
            statement.span(),
            "original when declaration required",
        ));
    }
    let Statement::Call {
        args,
        tokens,
        span: call_span,
        ..
    } = statement
    else {
        return Err(BpfError::new(
            BpfDiag::BadArity,
            statement.span(),
            "original when call required",
        ));
    };
    let tokens = tokens.as_ref();
    let call_span = *call_span;
    // The span of header word `i`, falling back to the whole call.
    let word_span = |i: usize| {
        tokens
            .and_then(|t| t.argv.get(i).copied())
            .unwrap_or(call_span)
    };

    // Accept exactly `when EVENT { body }` or `when EVENT priority N { body }`
    // — nothing else. A malformed header must never be silently normalised
    // (`when XDP priority nope { … }` must not become priority 500 with no
    // diagnostic).
    let priority = select_when_priority(source, tokens, args, call_span, registry, &word_span)?;

    let event = source.scalar(tokens, args, 0).ok_or_else(|| {
        BpfError::new(
            BpfDiag::BadEvent,
            word_span(0),
            "the `when` event must be a literal name (no substitutions)",
        )
    })?;
    let (event_id, prog_type) = resolve_event(&event, word_span(0))?;

    let body_idx = args.len() - 1;
    let body = source.body(tokens, args, body_idx).ok_or_else(|| {
        BpfError::new(
            BpfDiag::BadArity,
            word_span(body_idx),
            "when body requires unchanged original literal source",
        )
    })?;
    Ok(SelectedWhenDeclaration {
        phase,
        statement,
        body,
        event,
        event_id,
        prog_type,
        priority,
    })
}

fn select_when_priority(
    source: &OriginalBpfSource,
    tokens: Option<&tcl_compiler::command_binding::ir::CommandTokens>,
    args: &[String],
    call_span: Span,
    registry: &CommandRegistry,
    word_span: &impl Fn(usize) -> Span,
) -> Result<u32, BpfError> {
    Ok(match args.len() {
        2 => DEFAULT_PRIORITY,
        4 => {
            let keyword = source.scalar(tokens, args, 1).ok_or_else(|| {
                BpfError::new(
                    BpfDiag::BadArity,
                    word_span(1),
                    "the `when` keyword requires an original static scalar",
                )
            })?;
            if keyword != "priority" {
                return Err(BpfError::new(
                    BpfDiag::BadArity,
                    word_span(1),
                    format!(
                        "unknown `when` header keyword `{}` — the only supported \
                         forms are `when EVENT {{ body }}` and \
                         `when EVENT priority N {{ body }}`",
                        args[1]
                    ),
                ));
            }
            let value = source.scalar(tokens, args, 2).ok_or_else(|| {
                BpfError::new(
                    BpfDiag::BadArity,
                    word_span(2),
                    "the `when` priority must be a literal (no substitutions)",
                )
            })?;
            parse_int(&value, registry.numbers())
                .and_then(|value| u32::try_from(value).ok())
                .ok_or_else(|| {
                    BpfError::new(
                        BpfDiag::BadArity,
                        word_span(2),
                        format!(
                            "invalid `when` priority `{}` — must be a non-negative \
                         integer literal",
                            args[2]
                        ),
                    )
                })?
        }
        _ => {
            return Err(BpfError::new(
                BpfDiag::BadArity,
                call_span,
                "`when` expects: when EVENT { body }  or  when EVENT priority N { body }",
            ));
        }
    })
}

fn lower_when_decl(
    statement: &Statement,
    phase: &BpfSourceScript,
    module: &Module,
    registry: &CommandRegistry,
) -> Result<BpfProgramDecl, BpfError> {
    let selected = select_when_declaration(statement, phase, registry)?;
    let body = phase.handler_body(&selected, registry)?;
    let source_base = body.original_source().base();
    let cfg = body
        .prepare_function(
            module,
            &format!("::bpf::{}", selected.event),
            selected.prog_type,
            registry,
        )
        .map_err(|e| e.offset(source_base))?;
    let program = lower_prepared_function(&cfg, selected.prog_type, registry)
        .map_err(|e| e.offset(source_base))?;
    Ok(BpfProgramDecl {
        event: selected.event,
        event_id: selected.event_id,
        priority: selected.priority,
        program,
        attach: None,
        source_base,
    })
}

/// Resolve a `when` event name to a codegen-ready IR program type, or a precise
/// diagnostic: a registry-described-but-not-yet-compilable event (TC, cgroup) is
/// distinguished from a genuinely unknown one.
fn resolve_event(event: &str, span: Span) -> Result<(BpfEventId, ProgType), BpfError> {
    let selected = event_id(event);
    if let Some(id) = selected
        && id.spec().is_codegen_ready()
        && let Some(prog_type) = prog_type_of(id.spec().prog_type)
    {
        return Ok((id, prog_type));
    }
    if selected.is_some() {
        // A real event — say so precisely rather than claiming it is unknown —
        // but the compiler cannot lower it yet.
        return Err(BpfError::new(
            BpfDiag::BadEvent,
            span,
            format!(
                "BPF event `{event}` is registry-described but its codegen is not \
                 yet implemented; compilable events: {}",
                crate::event::codegen_ready_event_names().join(", ")
            ),
        ));
    }
    Err(BpfError::new(
        BpfDiag::BadEvent,
        span,
        format!(
            "unknown BPF event `{event}` (known: {})",
            known_event_names().join(", ")
        ),
    ))
}

/// Remove top-level `profile`/`template`/`allow`/`deny`/`attach` declarations
/// (metadata, macro definitions, or policy — not executable code). A stray
/// `field` outside a `profile` body is deliberately *not* stripped: it flows
/// into lowering, which rejects it with a pointer to where fields belong.
/// A display name and span for a stray top-level statement, for the
/// `StrayTopLevel` diagnostic.
fn stray_stmt_info(stmt: &Statement) -> (String, Span) {
    match stmt {
        Statement::Call {
            command,
            canonical_command,
            span,
            ..
        } => (
            canonical_command
                .as_deref()
                .unwrap_or(command.as_str())
                .to_owned(),
            *span,
        ),
        _ => ("statement".to_owned(), stmt.span()),
    }
}

/// Whether a top-level statement is a consumed framework declaration.
/// Deliberately excluded: `field` (only meaningful inside a `profile` body,
/// so a top-level one is a stray that lowering rejects), `use` (an expansion
/// site, spliced in place by `expand_uses`, not a stripped declaration), and
/// `when` (handled separately).
fn is_decl(
    stmt: &Statement,
    registry: &CommandRegistry,
    source: &OriginalBpfSource,
) -> Result<bool, BpfError> {
    let kind = source.declaration_kind(stmt, registry, BpfDiag::OutOfSubset)?;
    Ok(matches!(stmt, Statement::Call { .. })
        && matches!(
            kind,
            Some(
                BpfDeclKind::Profile
                    | BpfDeclKind::Template
                    | BpfDeclKind::Allow
                    | BpfDeclKind::Deny
                    | BpfDeclKind::Attach
            )
        ))
}
