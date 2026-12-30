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

//! Whether a waiting event handler may be code the module does not show.
//!
//! `update` and `vwait` run the handlers that `after`, `fileevent` or `bind`
//! stored. [`crate::deferred_writes`] reads the ones the module spells. Code
//! the module cannot see (`if 1 $cb`, `{*}$x`, a command of another file) may
//! have stored others, so where such code stands anywhere, a command that runs
//! handlers counts as unseen code itself.

use std::rc::Rc;

use tcl_registry::{CommandRegistry, Traits};

use super::{CalledProcedures, CfgBuilder, CfgCommandClasses, CfgContext};
use crate::ir::{Module, Script, Statement};
use crate::ir_helpers::{
    CommandWord, EvaluatedCommandSubstitutions, evaluated_command_substitutions_reading,
    statement_command_words,
};
use crate::read_scripts::ReadScripts;

/// Whether `stmt`, or one of the commands its words substitute, runs event
/// handlers.
pub(super) fn runs_event_handlers(
    stmt: &Statement,
    substituted: &EvaluatedCommandSubstitutions,
    registry: &CommandRegistry,
) -> bool {
    let runs = |words: &[CommandWord]| {
        words
            .first()
            .and_then(CommandWord::literal)
            .and_then(|head| registry.get(head))
            .is_some_and(|spec| spec.traits.contains(Traits::RUNS_EVENT_HANDLERS))
    };
    statement_command_words(stmt).is_some_and(|words| runs(&words))
        || substituted.all_commands().any(|words| runs(words))
}

fn any_statement(script: &Script, mut test: impl FnMut(&Statement) -> bool) -> bool {
    let mut found = false;
    crate::ir::for_each_statement(script, &mut |stmt| found = found || test(stmt));
    found
}

/// Note in `context` whether handlers of code the module does not show may be
/// waiting, and widen the summaries of the procedures that run them.
pub(super) fn settle_event_handlers(
    context: CfgContext,
    module: &Module,
    registry: &CommandRegistry,
    command_classes: &CfgCommandClasses,
    read: &ReadScripts,
) -> CfgContext {
    let roots = module.executable_script_roots();
    if !roots.iter().any(|(script, _)| {
        any_statement(script, |stmt| {
            let substituted = evaluated_command_substitutions_reading(stmt, registry, Some(read));
            runs_event_handlers(stmt, &substituted, registry)
        })
    }) {
        return context;
    }
    let (upvar_procs, proc_params, global_write_procs, mut command_bindings) = context;
    // A handler runs once the module has defined its procedures. The bindings
    // of the whole module also hold each of them as still missing.
    let namespace = crate::ir::ExecutionNamespace::exact(module.top_level_command_namespace());
    let entries = command_bindings
        .source_binding_timeline(
            &module.top_level,
            registry,
            &namespace,
            true,
            &module.procedures,
            read,
        )
        .body_entries(&command_bindings);
    let loaded = entries.as_ref().map_or_else(
        || command_bindings.clone(),
        |entries| entries.after(u32::MAX).clone(),
    );
    let mut builder = CfgBuilder::new_with_upvars_and_classes(
        true,
        CalledProcedures::new(upvar_procs, proc_params, global_write_procs),
        loaded,
        registry,
        command_classes.clone(),
    )
    .with_lexer_config(tcl_lexer::LexerConfig::for_profile(registry.profile()));
    let unseen = roots.into_iter().any(|(script, namespace)| {
        builder.invocation_namespace = namespace;
        any_statement(script, |stmt| builder.statement_reaches_unseen(stmt))
    });
    let CalledProcedures {
        upvar_procs,
        proc_params,
        mut global_write_procs,
        ..
    } = Rc::unwrap_or_clone(builder.called);
    if unseen {
        command_bindings.set_unseen_event_handlers();
        for info in global_write_procs.values_mut() {
            info.opaque_global_frame |= info.runs_event_handlers;
            info.observes_computed |= info.runs_event_handlers;
        }
    }
    (
        upvar_procs,
        proc_params,
        global_write_procs,
        command_bindings,
    )
}

impl CfgBuilder<'_> {
    fn statement_reaches_unseen(&self, stmt: &Statement) -> bool {
        let reaches = |words: &[CommandWord]| {
            self.command_reaches_unseen(
                &self.command_bindings,
                words,
                super::upvar_info::ComputedCommand::InText,
                0,
            )
        };
        statement_command_words(stmt).is_some_and(|words| reaches(&words))
            || self.commands_of(stmt).iter().any(|words| reaches(words))
    }
}
