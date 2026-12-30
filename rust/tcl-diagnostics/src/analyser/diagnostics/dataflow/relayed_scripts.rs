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

//! Scripts that a procedure of the document only runs in its caller.
//!
//! `proc w s {uplevel 1 $s}` makes `w {puts $x}` read `x` where `w` is called.
//! The SSA form follows no such script.

use std::collections::HashSet;

use tcl_binding::signature_scan::arity::is_variadic;
use tcl_binding::var_refs::command_subst_texts_with_config;
use tcl_lexer::TokenType;
use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};
use tcl_registry::registry::ControlArmSemantics;
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::naming::var_reference_for_style;

use super::super::helpers::body_slice;
use super::handed_scripts::{mentions, words_of};
use super::spelled_reads::commands;
use crate::analyser::Analyser;

/// What a procedure does with one of its arguments.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Relayed {
    /// Nothing.
    Ignored,
    /// Runs it in the frame of the caller.
    AsScript,
    /// Something else.
    Used,
}

impl Relayed {
    fn also(&mut self, use_: Self) {
        if *self == Self::Ignored {
            *self = use_;
        } else if use_ != Self::Ignored {
            *self = Self::Used;
        }
    }
}

/// Where the document's procedures hold a command that never runs.
pub(super) struct NeverRun(HashSet<u32>);

impl NeverRun {
    pub(super) fn of(cu: &tcl_unit::api::CompilationUnit) -> Self {
        let starts = cu.procedures.values().flat_map(|fu| {
            let runs = fu.diagnostic_value_facts().executable_blocks();
            fu.cfg
                .blocks
                .iter()
                .filter(move |(id, _)| !runs.is_empty() && !runs.contains(id))
                .flat_map(|(_, block)| &block.statements)
                .map(|statement| fu.abs_span(statement.span()).start())
        });
        Self(starts.collect())
    }
}

/// A script of a procedure's body.
#[derive(Clone, Copy)]
struct Part<'a> {
    text: &'a str,
    /// Where the document holds it, if as it is written.
    at: Option<u32>,
    depth: u32,
}

/// The procedure a call reaches.
struct Callee<'a> {
    formals: Vec<&'a str>,
    never_run: &'a NeverRun,
}

impl Analyser {
    /// What a call of `head` does with each of its `count` arguments, where the
    /// one procedure it may reach shows all that it does to its caller.
    pub(super) fn relayed_arguments(
        &self,
        head: &str,
        count: usize,
        never_run: &NeverRun,
    ) -> Option<Vec<Relayed>> {
        self.relayed(head, count, never_run, 0)
    }

    fn relayed(
        &self,
        head: &str,
        count: usize,
        never_run: &NeverRun,
        depth: u32,
    ) -> Option<Vec<Relayed>> {
        let mut answers = self.procedures_called(head);
        let (procedure, None) = (answers.next()?, answers.next()) else {
            return None;
        };
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
            || procedure.params.len() != count
            || is_variadic(&procedure.params)
        {
            return None;
        }
        let callee = Callee {
            formals: procedure.params.iter().map(|it| it.name.as_str()).collect(),
            never_run,
        };
        let mut uses = vec![Relayed::Ignored; count];
        let body = body_slice(&self.source, procedure.body_span)?;
        let start = procedure.body_span.start();
        let braced = self.source.as_bytes().get(start as usize) == Some(&b'{');
        let body = Part {
            text: &body,
            at: Some(start + u32::from(braced)),
            depth: depth + 1,
        };
        self.follow(body, &callee, &mut uses).then_some(uses)
    }

    /// Notes what `part` does with the formals; `false` where it may do more to
    /// the caller than it shows.
    fn follow(&self, part: Part<'_>, callee: &Callee<'_>, uses: &mut [Relayed]) -> bool {
        let Part { text, at, depth } = part;
        !MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
            && commands(text, self.lexer_config()).iter().all(|command| {
                if at.is_some_and(|at| callee.never_run.0.contains(&(at + command.span.start()))) {
                    return true;
                }
                let nested = command
                    .argv
                    .iter()
                    .zip(&command.texts)
                    .filter(|(token, _)| token.kind != TokenType::Str)
                    .flat_map(|(_, text)| {
                        command_subst_texts_with_config(text, self.lexer_config())
                    });
                nested.into_iter().all(|inner| {
                    let inner = Part {
                        text: &inner,
                        at: None,
                        depth: depth + 1,
                    };
                    self.follow(inner, callee, uses)
                }) && self.follow_command(command, callee, uses, (at, depth))
            })
    }

    fn follow_command(
        &self,
        command: &SegmentedCommand,
        callee: &Callee<'_>,
        uses: &mut [Relayed],
        (at, depth): (Option<u32>, u32),
    ) -> bool {
        let formals = &callee.formals;
        let Some((head, args)) = words_of(command) else {
            return true;
        };
        let registry = self.profile_registry();
        let registry = registry.facts();
        let is_literal = |index: usize| command.argv[index + 1].kind == TokenType::Str;
        // The formal that word `index` hands on whole.
        let handed = |index: usize| {
            let word = args[index];
            (word.starts_with('$') && !is_literal(index))
                .then(|| var_reference_for_style(word, self.lexer_config().braced_var))
                .and_then(|name| formals.iter().position(|formal| *formal == name))
        };
        let mut touch = |index: usize, how: Relayed| {
            if let (Some(formal), true) = (handed(index), how != Relayed::Used) {
                uses[formal].also(how);
                return;
            }
            for (formal, used) in formals.iter().zip(uses.iter_mut()) {
                if mentions(args[index], formal) > 0 {
                    used.also(Relayed::Used);
                }
            }
        };

        if self.procedures_called(head).next().is_some() {
            let Some(inner) = self.relayed(head, args.len(), callee.never_run, depth + 1) else {
                return false;
            };
            for (index, how) in inner.into_iter().enumerate() {
                touch(index, how);
            }
            return true;
        }
        if let Some(frame) = registry.frame_effect(head) {
            let (level, operands) = frame.resolve(&args);
            let first = args.len() - operands.len();
            let runs_one = frame.layout == FrameArgLayout::ScriptInSelectedFrame
                && operands.len() == 1
                && handed(first).is_some();
            if level != FrameLevel::Relative(1)
                || !(runs_one || frame.layout == FrameArgLayout::AliasPairs)
            {
                return false;
            }
            let how = if runs_one {
                Relayed::AsScript
            } else {
                Relayed::Used
            };
            (first..args.len()).for_each(|index| touch(index, how));
            return true;
        }
        let traits = registry.call_traits(head, &args);
        if registry
            .get_for_surface(head, registry.own_surface_query())
            .is_none()
            || traits.intersects(Traits::REPLACES_FRAME | Traits::SOURCES_FILE)
        {
            return false;
        }
        let bodies = registry.arg_indices_for_role(head, &args, ArgRole::Body);
        for index in (0..args.len()).filter(|index| !bodies.contains(index)) {
            touch(index, Relayed::Used);
        }
        bodies.into_iter().all(|index| {
            let token = &command.argv[index + 1];
            let inner = Part {
                text: args[index],
                at: at.map(|at| at + token.span.start() + u32::from(token.content_offset)),
                depth: depth + 1,
            };
            // A failure that the procedure catches is no failure of the caller.
            registry.control_arm_semantics(head, &args, index)
                != Some(ControlArmSemantics::CompletionBoundary)
                && is_literal(index)
                && self.follow(inner, callee, uses)
        })
    }
}
