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

//! Reads of the measured member tuple before a queued selection takes effect.

use tcl_expr::ast::fixed_string_operand;
use tcl_expr::ast::{BinOp, ExprNode};
use tcl_expr::expr::parser::parse_expr_for_profile;
use tcl_lexer::{Span, TokenType, word_span_at};
use tcl_registry::CommandSpec;
use tcl_registry::events::IrulesPoolSelection;
use tcl_registry::hooks::{InlineCodegenHookId, LoweringHookId};
use tcl_source::segment::SegmentedCommand;

use crate::retry_reentry::{is_exact_zero_guard, simple_var_name};

use super::{Failure, Pin, Proof, bare_word, canonical_integer};

#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberRead {
    Tuple,
    Pool,
    Address,
    Port,
}

#[derive(Clone, Copy)]
struct LocatedRead {
    kind: MemberRead,
    source: Span,
}

#[derive(Clone, Copy)]
struct SavedRead<'a> {
    name: &'a str,
    read: LocatedRead,
}

impl<'a> Proof<'a, '_> {
    pub(super) fn queued_read(
        &self,
        failure: &[SegmentedCommand],
        active: &Pin<'_>,
    ) -> Option<Failure<'a>> {
        let (first, rest) = failure.split_first()?;
        if let Some(target) = self.queue_target(first) {
            let read = self.read_after_queue(rest, active, &target)?;
            return Some(Failure::Queued { target, read });
        }
        let [guard] = rest else {
            return None;
        };
        let (status, catch) = self.assigned_command(first)?;
        let target = self.queue_target(&self.caught_command(&catch)?)?;
        let (condition, base, body) = self.parsed_if(guard)?;
        let commands = self.commands(body)?;
        // A successful catch status refers to this exact reselection. In an
        // AND condition the status check must execute before the member read.
        let read = match &condition {
            ExprNode::Binary {
                op: BinOp::And,
                left,
                right,
            } if is_exact_zero_guard(left, status) => {
                self.target_comparison(right, base, active, &target, None)
            }
            _ if is_exact_zero_guard(&condition, status) => {
                self.read_after_queue(&commands, active, &target)
            }
            _ => None,
        }?;
        Some(Failure::Queued { target, read })
    }

    fn read_after_queue(
        &self,
        commands: &[SegmentedCommand],
        active: &Pin<'_>,
        target: &Pin<'_>,
    ) -> Option<Span> {
        let (guard, saved) = match commands {
            [guard] => (guard, None),
            [capture, guard] => (guard, Some(self.saved_read(capture)?)),
            _ => return None,
        };
        let (condition, base, body) = self.parsed_if(guard)?;
        self.commands(body)?;
        self.target_comparison(&condition, base, active, target, saved)
    }

    fn parsed_if(&self, command: &SegmentedCommand) -> Option<(ExprNode, u32, Span)> {
        let (spec, _) = self.direct_spec(command)?;
        if spec.lowering_hook != Some(LoweringHookId::If) {
            return None;
        }
        let (condition, body) = self.braced_if(command)?;
        let source = self.source.get(condition.as_range())?;
        Some((
            parse_expr_for_profile(source, self.registry.profile()),
            condition.start(),
            body,
        ))
    }

    fn target_comparison(
        &self,
        condition: &ExprNode,
        base: u32,
        active: &Pin<'_>,
        target: &Pin<'_>,
        saved: Option<SavedRead<'_>>,
    ) -> Option<Span> {
        let ExprNode::Binary { op, left, right } = condition else {
            return None;
        };
        [(left, right), (right, left)]
            .into_iter()
            .find_map(|(getter, value)| {
                let read = self.expression_read(getter, base, saved)?;
                (field_differs(read.kind, active, target)
                    && comparison_matches(read.kind, *op, value, target))
                .then_some(read.source)
            })
    }

    fn queue_target(&self, command: &SegmentedCommand) -> Option<Pin<'a>> {
        let (spec, _) = self.direct_spec(command)?;
        let IrulesPoolSelection::Reselect {
            pool_selector,
            member_selector,
        } = spec.irules_pool_selection?
        else {
            return None;
        };
        if command.args().len() != 5 || bare_word(self.source, command, 1)? != pool_selector {
            return None;
        }
        self.member(command, 2, member_selector)
    }

    fn expression_read(
        &self,
        getter: &ExprNode,
        base: u32,
        saved: Option<SavedRead<'_>>,
    ) -> Option<LocatedRead> {
        match getter {
            ExprNode::Var { text, .. } => {
                let saved = saved?;
                (simple_var_name(text, self.config) == Some(saved.name)).then_some(saved.read)
            }
            ExprNode::Command { text, start, end } => {
                let span = Span::new(
                    base.checked_add(*start)?,
                    base.checked_add(*end)?.checked_add(1)?,
                );
                if self.source.get(span.as_range())? != text {
                    return None;
                }
                self.member_read(&self.substitution(span)?, saved)
            }
            _ => None,
        }
    }

    fn assigned_command(&self, command: &SegmentedCommand) -> Option<(&'a str, SegmentedCommand)> {
        let (spec, _) = self.direct_spec(command)?;
        let [_, value] = command.arg_tokens() else {
            return None;
        };
        if spec.lowering_hook != Some(LoweringHookId::Set)
            || command.arg_single_token() != [true, true]
            || value.kind != TokenType::Cmd
            || value.in_quote
        {
            return None;
        }
        let name = self.scalar_name(command, 1)?;
        let nested = self.substitution(word_span_at(self.source, value.span))?;
        Some((name, nested))
    }

    fn saved_read(&self, command: &SegmentedCommand) -> Option<SavedRead<'a>> {
        let (name, getter) = self.assigned_command(command)?;
        Some(SavedRead {
            name,
            read: self.member_read(&getter, None)?,
        })
    }

    fn member_read(
        &self,
        command: &SegmentedCommand,
        saved: Option<SavedRead<'_>>,
    ) -> Option<LocatedRead> {
        let (spec, head) = self.direct_spec(command)?;
        if matches!(
            spec.irules_pool_selection,
            Some(IrulesPoolSelection::ReadSelected { .. })
        ) {
            return self.selected_value(command, spec, head);
        }
        if spec.inline_codegen_hook != Some(InlineCodegenHookId::Lindex) {
            return None;
        }
        let [member, _] = command.arg_tokens() else {
            return None;
        };
        // A no-argument read returns the original tuple. Preserve its source
        // when projecting the port, including through a saved tuple.
        if command.arg_single_token() != [true, true]
            || member.in_quote
            || bare_word(self.source, command, 2)? != "2"
        {
            return None;
        }
        let span = word_span_at(self.source, member.span);
        let tuple = match (member.kind, saved) {
            (TokenType::Cmd, None) => {
                let nested = self.substitution(span)?;
                let (spec, head) = self.direct_spec(&nested)?;
                self.selected_value(&nested, spec, head)?
            }
            (TokenType::Var, Some(saved))
                if simple_var_name(self.source.get(span.as_range())?, self.config)
                    == Some(saved.name) =>
            {
                saved.read
            }
            _ => return None,
        };
        (tuple.kind == MemberRead::Tuple).then_some(LocatedRead {
            kind: MemberRead::Port,
            source: tuple.source,
        })
    }

    fn selected_value(
        &self,
        command: &SegmentedCommand,
        spec: &CommandSpec,
        head: Span,
    ) -> Option<LocatedRead> {
        let IrulesPoolSelection::ReadSelected {
            pool_field,
            address_field,
            port_field,
        } = spec.irules_pool_selection?
        else {
            return None;
        };
        let field = match command.arg_tokens() {
            [] => {
                return Some(LocatedRead {
                    kind: MemberRead::Tuple,
                    source: head,
                });
            }
            [field] => field,
            _ => return None,
        };
        let selector = bare_word(self.source, command, 1)?;
        let resolved =
            spec.resolve_subcommand_for_dialect(selector, self.registry.own_surface_query())?;
        if resolved.name != selector
            || !resolved.is_pure_at(spec, self.registry.own_surface_query().as_ref())
            || resolved.mutator
        {
            return None;
        }
        let kind = match resolved.name {
            name if name == pool_field => MemberRead::Pool,
            name if name == address_field => MemberRead::Address,
            name if name == port_field => MemberRead::Port,
            _ => return None,
        };
        Some(LocatedRead {
            kind,
            source: Span::new(head.start(), field.span.end()),
        })
    }
}

fn field_differs(kind: MemberRead, active: &Pin<'_>, target: &Pin<'_>) -> bool {
    match kind {
        MemberRead::Tuple => {
            (active.pool, active.address, active.port) != (target.pool, target.address, target.port)
        }
        MemberRead::Pool => active.pool != target.pool,
        MemberRead::Address => active.address != target.address,
        MemberRead::Port => active.port != target.port,
    }
}

fn comparison_matches(kind: MemberRead, op: BinOp, value: &ExprNode, target: &Pin<'_>) -> bool {
    match (kind, op, value) {
        (MemberRead::Tuple, BinOp::StrEq, ExprNode::String { text, .. }) => {
            fixed_string_operand(text).is_some_and(|value| {
                value == format!("{} {} {}", target.pool, target.address, target.port)
            })
        }
        (MemberRead::Pool, BinOp::StrEq, ExprNode::String { text, .. }) => {
            fixed_string_operand(text) == Some(target.pool)
        }
        (MemberRead::Address, BinOp::StrEq, ExprNode::String { text, .. }) => {
            fixed_string_operand(text).is_some_and(|value| value == target.address.to_string())
        }
        (MemberRead::Port, BinOp::Eq, ExprNode::Literal { text, .. }) => {
            canonical_integer(text) == Some(i32::from(target.port))
        }
        _ => false,
    }
}
