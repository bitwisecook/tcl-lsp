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

//! W210 on reads the text makes after an `unset`, where the SSA form does not
//! tell what the variable holds.

use tcl_binding::dynamic_names::AuthoredNameWrites;

use super::super::helpers::ExistenceGuard;
use super::ReadBeforeSetCtx;
use super::declared_reads::is_killed;
use super::read_before_set::is_opaque_loop;
use super::spelled_reads::{self, SpelledReads};
use crate::analyser::Analyser;

impl Analyser {
    /// The text of `procedure`'s body. An iRules event keeps none of its own.
    pub(super) fn text_of<'a>(
        &'a self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: &'a tcl_binding::command_binding::ir::Procedure,
    ) -> Option<std::borrow::Cow<'a, str>> {
        if let Some(body) = &procedure.body_source {
            return Some(std::borrow::Cow::Borrowed(body));
        }
        let span = tcl_lexer::Span::new(procedure.body_offset, procedure.span.end());
        let text = super::super::helpers::source_slice(&self.source, fu.abs_span(span))?;
        Some(std::borrow::Cow::Owned(text.strip_suffix('}')?.to_owned()))
    }

    /// Where the text at `span` first reads the value of `var` while it is not
    /// set, given whether it is `bound` where the text starts.
    pub(super) fn spelled_value_read(
        &self,
        span: tcl_lexer::Span,
        var: &str,
        bound: bool,
    ) -> Option<tcl_lexer::Span> {
        let Some(text) = super::super::helpers::source_slice(&self.source, span) else {
            return (!bound).then_some(span);
        };
        let registry = self.profile_registry();
        SpelledReads::new(var, registry.facts(), self.lexer_config().nested(), bound)
            .first_unset(&text, span.start())
    }

    /// Reads after an `unset` inside a loop the CFG keeps as one statement.
    pub(super) fn collect_opaque_loop_unset_reads(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        reads: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        let registry = self.profile_registry();
        for (id, block) in &fu.cfg.blocks {
            if !fu.sccp.executable_blocks.contains(id) {
                continue;
            }
            for statement in &block.statements {
                if !is_opaque_loop(statement, registry.facts()) {
                    continue;
                }
                let span = fu.abs_span(statement.span());
                let Some(text) = super::super::helpers::source_slice(&self.source, span) else {
                    continue;
                };
                for name in spelled_reads::unset_names(
                    &text,
                    registry.facts(),
                    self.lexer_config().nested(),
                ) {
                    if let Some(read) = self.spelled_value_read(span, &name, true) {
                        reads.entry(name).or_insert(read);
                    }
                }
            }
        }
    }

    /// Reads the top level makes ahead of every write to a computed name.
    pub(super) fn collect_reads_before_writes(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        ctx: &ReadBeforeSetCtx<'_>,
        (writes, exists_guards): (&AuthoredNameWrites, &[ExistenceGuard]),
        reads: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        if !ctx.initial_global {
            return;
        }
        let mut early = std::collections::HashMap::new();
        let reported = self.result.diagnostics.len();
        self.collect_declared_chain_read_spans(fu, None, ctx, exists_guards, None, &mut early);
        self.result.diagnostics.truncate(reported);
        early.retain(|name, read| {
            self.value_read_at(fu, *read)
                .is_some_and(|(_, block)| !writes.may_precede(&fu.cfg, block, read.start()))
                && self.text_leaves_unset(fu, None, ctx, name, *read)
        });
        for (name, read) in early {
            reads.entry(name).or_insert(read);
        }
    }

    /// A declared alias or a defined original diagnostic path can suppress a
    /// local-absence warning. Known physical unset versions still report; runtime
    /// zero-trip/callback alternatives and all variable/SSA state remain unchanged.
    pub(super) fn suppress_declared_read_warnings(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        ctx: &ReadBeforeSetCtx<'_>,
        report: Option<&tcl_binding::command_binding::DeclarationFlowReport>,
        reads: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        let Some(report) = report else {
            return;
        };
        reads.retain(|name, span| {
            !(report.has_declared_alias(name) || report.declared_read_is_defined(name, *span))
                || super::super::helpers::original_read_occurrence_at_span(fu, *span)
                    .is_some_and(|value| ctx.supp.killed.contains(&value))
                || self
                    .value_read_at(fu, *span)
                    .is_some_and(|((symbol, version), _)| is_killed(fu, ctx, symbol, version))
        });
    }

    /// Keeps the reads the def-use chains alone found, but for those of a static
    /// or of a name the text sets.
    pub(super) fn retain_chain_reads(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: Option<&tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
        physical: &std::collections::HashSet<String>,
        reads: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        // The walk places no static after a statement it knows to fail.
        let is_static = |name: &str| {
            procedure.is_some_and(|it| self.declares_static(fu.abs_span(it.span), name))
        };
        let by_text = fu.dynamic_names.writes || ctx.initial_global;
        reads.retain(|name, read| {
            physical.contains(name)
                || !is_static(name)
                    && (!by_text || self.text_leaves_unset(fu, procedure, ctx, name, *read))
        });
    }

    /// Keeps, of the reads of a name the procedure's text destroys, those that
    /// no script known only when it runs may have set again.
    pub(super) fn retain_reads_still_unset(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        ctx: &ReadBeforeSetCtx<'_>,
        reads: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        let Some(body) = &procedure.body_source else {
            return;
        };
        let registry = self.profile_registry();
        let unset = spelled_reads::unset_names(body, registry.facts(), self.lexer_config());
        reads.retain(|name, read| {
            !unset.contains(name) || self.text_leaves_unset(fu, Some(procedure), ctx, name, *read)
        });
    }

    /// Reads the text makes after an `unset`, in a procedure that runs scripts
    /// known only when it runs. What such a script set ahead of the `unset`,
    /// as in the pass of a loop before, no longer matters (#3574).
    pub(super) fn collect_reads_after_unset(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        reads: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        let Some(body) = &procedure.body_source else {
            return;
        };
        let registry = self.profile_registry();
        let config = self.lexer_config();
        let at = tcl_lexer::Span::new(procedure.body_offset, procedure.body_offset);
        for name in spelled_reads::unset_names(body, registry.facts(), config) {
            let sets_by_name = |head: &str, naming| self.setting_in_caller(head, naming, &name);
            let read = SpelledReads::new(&name, registry.facts(), config, true)
                .with_procedures(&sets_by_name)
                .first_unset(body, fu.abs_span(at).start());
            if let Some(read) = read {
                reads.entry(name).or_insert(read);
            }
        }
    }
}
