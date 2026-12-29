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
//! - A load-time eval has already seen earlier unconditional creations. A
//!   conditional creation can count when it precedes the eval with no
//!   definite deletion in between. A creation inside a procedure body can
//!   count when it may run before the eval, through an eager invocation
//!   ([`EagerInvocations::may_run_from`]) or a stored procedure name ([`StoredRuns`]).
//! - In a loop that may skip the eval on its first pass, everything in the loop
//!   counts as earlier ([`repetition`]).
//!
//! Tcl 8.6.18 and 9.0.5 both fail `proc New {} {interp create c}` followed
//! by a load-time `interp eval c {}`: a creator nobody calls creates nothing.
//! - A creation can also be data that a computed script runs ([`computed`]).
//! - A deletion in a procedure body can remove a child the walk still holds,
//!   where the module proves the deletion runs first ([`deletion`]).
//!
//! Every interp operation with an unresolvable path makes existence
//! unknowable, and the pass then abstains for the whole document.

mod computed;
mod deletion;
mod repetition;

use std::collections::{HashMap, HashSet};

use tcl_core_types::DiagCode;

use crate::analyser::Analyser;
use crate::analyser::state::{PendingInterpEval, PossibleInterpCreation};
use crate::analyser::types::{Diagnostic, Severity};
use crate::compilation_unit::CompilationUnit;
use crate::interprocedural::EagerInvocations;

use computed::{ComputedScripts, last_name};
use deletion::Deletions;
use repetition::repeated_until;

/// The built unit and the registry it was built under.
type Unit<'u> = (&'u CompilationUnit, &'u tcl_registry::CommandRegistry);

impl Analyser {
    /// Decide the queued W140 sites. `unit` gives the module's load order;
    /// without it (the CFG unit could not be built) a creation in a procedure
    /// body counts as possibly earlier than every eval, and no deletion in
    /// one is proven.
    pub(in crate::analyser) fn flush_w140_diagnostics(&mut self, unit: Option<Unit<'_>>) {
        let pending = std::mem::take(&mut self.deferred_diagnostics.pending_w140);
        if self.dynamic_interp_ops || pending.is_empty() {
            return;
        }
        let missing: Vec<(PendingInterpEval, bool)> = {
            let stored = StoredRuns::of(&self.result);
            let invocations = pending
                .iter()
                .any(|site| !site.live)
                .then(|| unit.map(|(cu, registry)| EagerInvocations::of(&cu.ir_module, registry)))
                .flatten();
            let order = LoadOrder {
                analyser: self,
                invocations: invocations.as_ref(),
                stored: &stored,
            };
            let sites: Vec<_> = pending
                .iter()
                .map(|site| (site.key.clone(), site.span))
                .collect();
            let computed = std::cell::OnceCell::new();
            let deletions = std::cell::OnceCell::new();
            pending
                .into_iter()
                .filter_map(|mut site| {
                    if !site.live && self.tcl_may_have_named(&site) {
                        return None;
                    }
                    if !site.live
                        && !site.in_body
                        && let Some(end) = unit.and_then(|(cu, registry)| {
                            repeated_until(&cu.ir_module, registry, site.span.start())
                        })
                    {
                        site.evaluated_arguments_at = site.evaluated_arguments_at.max(end);
                    }
                    if !site.live && !self.child_may_exist_at(&site, &order) {
                        let created = unit.is_some_and(|(cu, registry)| {
                            computed
                                .get_or_init(|| ComputedScripts::of(self, cu, registry))
                                .may_create(&site, &order)
                        });
                        let deleted = site.load_deletion_epoch > 0;
                        return (!created).then_some((site, deleted));
                    }
                    let (cu, registry) = unit?;
                    (self.deleted_in_a_body(&site)
                        && deletions
                            .get_or_init(|| Deletions::of(self, &cu.ir_module, registry, &sites))
                            .precede(&site))
                    .then_some((site, true))
                })
                .collect()
        };
        for (site, deleted) in missing {
            let state = if deleted {
                "is deleted before this call"
            } else if self.created_interp_keys.contains(&site.key) {
                "is not created before this call"
            } else {
                "is never created in this file"
            };
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W140,
                site.span,
                format!(
                    "interpreter '{}' {state} — \
                     `interp eval` will raise `could not find interpreter`",
                    site.path
                ),
                Severity::Warning,
            ));
        }
    }

    /// Whether the site's child has a name, `interpN`, that an `interp create`
    /// without a path in this file may have taken.
    fn tcl_may_have_named(&self, site: &PendingInterpEval) -> bool {
        let name = site.key.rsplit(' ').next().unwrap_or_default();
        self.unnamed_interp_created
            && site.load_deletion_epoch == 0
            && name
                .strip_prefix("interp")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    }

    /// Whether some procedure body deletes the site's child.
    fn deleted_in_a_body(&self, site: &PendingInterpEval) -> bool {
        self.deferred_diagnostics
            .interp_events
            .iter()
            .any(|event| event.in_body && event.deletes(&site.key))
    }

    fn child_may_exist_at(&self, site: &PendingInterpEval, order: &LoadOrder<'_>) -> bool {
        if site.in_body {
            return self.created_interp_keys.contains(&site.key);
        }
        self.possible_interp_creates
            .get(&site.key)
            .is_some_and(|creations| {
                creations
                    .iter()
                    .any(|&creation| self.creator_may_run_before(creation, site, order))
            })
    }

    /// Whether the creation may reach the load-time eval.
    fn creator_may_run_before(
        &self,
        creation: PossibleInterpCreation,
        site: &PendingInterpEval,
        order: &LoadOrder<'_>,
    ) -> bool {
        let eval_at = site.evaluated_arguments_at;
        match self
            .result
            .enclosing_definition_qualified_name(creation.offset)
        {
            None => {
                creation.offset < eval_at
                    && creation.load_deletion_epoch == site.load_deletion_epoch
            }
            Some(definition) => order.may_run_before(definition, eval_at),
        }
    }
}

/// When the load may run each definition's body.
struct LoadOrder<'a> {
    analyser: &'a Analyser,
    invocations: Option<&'a EagerInvocations>,
    stored: &'a StoredRuns<'a>,
}

impl LoadOrder<'_> {
    fn may_run_before(&self, definition: &str, at: u32) -> bool {
        // Only a procedure has a load order here; a method body stays possible.
        if !self.analyser.result.all_procs.contains_key(definition) {
            return true;
        }
        let Some(invocations) = self.invocations else {
            return true;
        };
        invocations
            .may_run_from(definition)
            .is_some_and(|from| from < at)
            || self.stored.may_start_before(definition, at)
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
