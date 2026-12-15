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

//! Interpreter existence (W140): `interp eval` into a child that nothing
//! has created raises `could not find interpreter`.
//!
//! The walk queues each eval whose child it had not seen created
//! ([`crate::analyser::state::DeferredDiagnostics::pending_w140`]); this pass
//! decides them once the whole document is known.
//!
//! - An eval inside a procedure or method body runs at call time, so a
//!   creation anywhere in the document may precede it.
//! - A load-time eval has already seen every load-time creation before it.
//!   A creation inside a procedure body counts only when the procedure may
//!   run before the eval: when the load may run it there, by name or through
//!   a call no name shows ([`EagerInvocations::may_run_from`], structural
//!   component S19), or when a reference the walk recorded to it, or to a
//!   procedure that calls it, sits before the eval ([`StoredRuns`]).
//!
//! Tcl 8.6.18 and 9.0.5 both fail `proc New {} {interp create c}` followed
//! by a load-time `interp eval c {}`: a creator nobody calls creates nothing.
//! Every interp operation with an unresolvable path makes existence
//! unknowable, and the pass then abstains for the whole document.

use std::collections::{HashMap, HashSet};

use tcl_core_types::DiagCode;

use crate::analyser::Analyser;
use crate::analyser::state::PendingInterpEval;
use crate::analyser::types::{Diagnostic, Severity};
use crate::interprocedural::EagerInvocations;

impl Analyser {
    /// Decide the queued W140 sites. `invocations` is the module's load-order
    /// fact; without it (the CFG unit could not be built) a creation in a
    /// procedure body counts as possibly earlier than every eval.
    pub(in crate::analyser) fn flush_w140_diagnostics(
        &mut self,
        invocations: Option<&EagerInvocations>,
    ) {
        let pending = std::mem::take(&mut self.deferred_diagnostics.pending_w140);
        if self.dynamic_interp_ops || pending.is_empty() {
            return;
        }
        let missing: Vec<PendingInterpEval> = {
            let stored = StoredRuns::of(&self.result);
            pending
                .into_iter()
                .filter(|site| !self.child_may_exist_at(site, invocations, &stored))
                .collect()
        };
        for site in missing {
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W140,
                site.span,
                format!(
                    "interpreter '{}' is never created in this file — \
                     `interp eval` will raise `could not find interpreter`",
                    site.path
                ),
                Severity::Warning,
            ));
        }
    }

    fn child_may_exist_at(
        &self,
        site: &PendingInterpEval,
        invocations: Option<&EagerInvocations>,
        stored: &StoredRuns<'_>,
    ) -> bool {
        if site.in_body {
            return self.created_interp_keys.contains(&site.key);
        }
        self.possible_interp_creates
            .get(&site.key)
            .is_some_and(|offsets| {
                offsets.iter().any(|&off| {
                    self.creator_may_run_before(off, site.span.start(), invocations, stored)
                })
            })
    }

    /// Whether the body holding the creation at `create_off` may have run
    /// before the load-time offset `site`.
    fn creator_may_run_before(
        &self,
        create_off: u32,
        site: u32,
        invocations: Option<&EagerInvocations>,
        stored: &StoredRuns<'_>,
    ) -> bool {
        let Some(definition) = self.result.enclosing_definition_qualified_name(create_off) else {
            return true;
        };
        // Only a procedure has a load order here; a method body stays possible.
        if !self.result.all_procs.contains_key(definition) {
            return true;
        }
        let Some(invocations) = invocations else {
            return true;
        };
        invocations
            .may_run_from(definition)
            .is_some_and(|from| from < site)
            || stored.may_start_before(definition, site)
    }
}

/// The runs of each procedure that the walk's recorded command-name
/// references show and the load-order fact does not count: a callback a
/// command stores ([`EagerInvocations`] places it after the load, but `after
/// 0 New; update` runs it at `update` — tclsh 8.4.20 to 9.1.0 then find the
/// child), or a reference from a body other than a procedure's. Each counts
/// from the reference's own offset, or from the start for one in a method
/// body, which may run whenever the method does; a procedure counts from the
/// earliest such start of any procedure that calls it, directly or through
/// others.
struct StoredRuns<'r> {
    /// Each procedure's earliest load-time reference.
    referenced_from: HashMap<&'r str, u32>,
    /// The procedures whose bodies call each procedure.
    callers: HashMap<&'r str, Vec<&'r str>>,
}

impl<'r> StoredRuns<'r> {
    fn of(result: &'r crate::analyser::types::AnalysisResult) -> Self {
        let mut referenced_from: HashMap<&str, u32> = HashMap::new();
        let mut callers: HashMap<&str, Vec<&str>> = HashMap::new();
        for inv in &result.command_invocations {
            let Some(target) = inv.resolved_qualified_name.as_deref() else {
                continue;
            };
            let at = inv.range.start();
            let from = match result.enclosing_definition_qualified_name(at) {
                Some(caller) if result.all_procs.contains_key(caller) => {
                    callers.entry(target).or_default().push(caller);
                    continue;
                }
                Some(_) => 0,
                None => at,
            };
            referenced_from
                .entry(target)
                .and_modify(|old| *old = (*old).min(from))
                .or_insert(from);
        }
        Self {
            referenced_from,
            callers,
        }
    }

    /// Whether a recorded reference may start `qualified`, or a procedure
    /// that calls it, before `site`.
    fn may_start_before(&self, qualified: &str, site: u32) -> bool {
        let mut seen = HashSet::new();
        let mut stack = vec![qualified];
        while let Some(name) = stack.pop() {
            if !seen.insert(name) {
                continue;
            }
            if self.referenced_from.get(name).is_some_and(|&at| at < site) {
                return true;
            }
            if let Some(callers) = self.callers.get(name) {
                stack.extend(callers.iter().copied());
            }
        }
        false
    }
}
