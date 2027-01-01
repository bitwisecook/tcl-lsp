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

//! The scripts and lambdas that reach a procedure's caller through a frame
//! between them: a script handed to a helper that runs it in the procedure's
//! frame (`run {upvar 1 $nm v}` with `proc run s {uplevel 1 $s}`), and a
//! lambda that looks past the procedure (`apply {n {upvar 2 $n v}} $nm`).
//!
//! A lambda is summarised as a procedure that only its applier calls. A
//! handed script is read as part of the body of the frame it runs in.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, VecDeque};

use tcl_registry::CommandRegistry;
use tcl_registry::frame_effect::FrameLevel;

use super::called_bodies::{FrameScripts, LoweredScripts, ProcedureBody, with_handed_scripts};
use super::global_write_info::BodySubstitutions;
use super::upvar_info::{
    ComputedCommand, UpvarInfo, collect_upvar_targets_with_bindings, lower_frame_body,
    widen_beyond_caller,
};
use super::{collect_procedure_upvars, qualified_lookup_keys};
use crate::command_binding::ModuleCommandBindings;
use crate::ir::Script;

/// A module with more distinct lambdas than this has the rest counted as
/// reaching any frame.
const MAX_LAMBDAS: usize = 4096;

/// A lambda that a frame applies.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Lambda {
    pub(super) params: Vec<String>,
    pub(super) body: String,
    pub(super) namespace: String,
}

impl Lambda {
    /// The name it is summarised under, which no command can have and which
    /// has no namespace to drop ([`qualified_lookup_keys`]).
    pub(super) fn key(&self) -> String {
        format!(
            "\0{}\0{}\0{}",
            self.namespace,
            self.params.join(" "),
            self.body
        )
        .replace("::", "\0:")
    }
}

/// A procedure or lambda that runs scripts it is handed.
#[derive(Clone, Default)]
pub(super) struct ScriptTaker {
    pub(super) params: Vec<String>,
    pub(super) namespace: String,
    /// The parameters it builds scripts from, each with the frame, counted
    /// from its own, that the script runs in.
    pub(super) scripts: BTreeSet<(FrameLevel, String)>,
}

impl ScriptTaker {
    /// A script built from another variable may hold any parameter.
    fn learn(&mut self, script_variables: &BTreeSet<String>, scripts: &FrameScripts) -> bool {
        let before = self.scripts.len();
        let own = FrameLevel::Relative(0);
        let known = script_variables
            .iter()
            .filter(|name| self.params.contains(name))
            .map(|name| (own, name.clone()));
        self.scripts.extend(known);
        for (level, name) in &scripts.outer_variables {
            if self.params.contains(name) {
                self.scripts.insert((*level, name.clone()));
            } else {
                self.scripts
                    .extend(self.params.iter().map(|param| (*level, param.clone())));
            }
        }
        self.scripts.len() > before
    }
}

/// The takers of a module by each name a call may resolve to.
#[derive(Default)]
pub(super) struct ScriptTakers(HashMap<String, ScriptTaker>);

impl ScriptTakers {
    pub(super) fn get(&self, command: &str) -> Option<&ScriptTaker> {
        self.0.get(command)
    }
}

/// What the summary walk of one module reads.
#[derive(Clone, Copy)]
pub(super) struct SummaryContext<'m> {
    pub(super) registry: &'m CommandRegistry,
    pub(super) bindings: &'m ModuleCommandBindings,
    pub(super) rules: tcl_syntax::word_rules::WordValueRules,
    pub(super) alias_trace: bool,
}

/// A procedure or lambda with its own summary.
pub(super) struct SummarisedBody<'m> {
    pub(super) name: Cow<'m, str>,
    pub(super) params: Cow<'m, [String]>,
    pub(super) info: UpvarInfo,
    /// `None` for a lambda.
    procedure: Option<&'m ProcedureBody<'m>>,
    /// The body of a lambda.
    script: Script,
    namespace: Cow<'m, str>,
}

impl SummarisedBody<'_> {
    pub(super) const fn is_lambda(&self) -> bool {
        self.procedure.is_none()
    }

    fn calls_any(&self, names: &BTreeSet<String>) -> bool {
        !self.info.plain_calls.is_disjoint(names)
            || !self.info.selected_frame_calls.is_disjoint(names)
    }
}

/// `summaries`, one for each of `bodies`, completed with what each body hands
/// to others and the lambdas it applies.
pub(super) fn with_handed_effects<'m>(
    bodies: &'m [ProcedureBody<'m>],
    summaries: Vec<UpvarInfo>,
    context: SummaryContext<'m>,
) -> Vec<SummarisedBody<'m>> {
    let units: Vec<_> = bodies
        .iter()
        .zip(summaries)
        .map(|(body, info)| SummarisedBody {
            name: Cow::Borrowed(body.name.as_str()),
            params: Cow::Borrowed(body.procedure.params.as_slice()),
            info,
            procedure: Some(body),
            script: Script::default(),
            namespace: Cow::Borrowed(body.procedure.execution_namespace.as_str()),
        })
        .collect();
    let mut pass = HandingPass {
        context,
        units,
        takers: ScriptTakers::default(),
        lambdas: BTreeSet::new(),
        queue: VecDeque::new(),
        lowered: LoweredScripts::default(),
    };
    pass.run(bodies);
    pass.units
}

struct HandingPass<'m> {
    context: SummaryContext<'m>,
    units: Vec<SummarisedBody<'m>>,
    takers: ScriptTakers,
    /// The key of each lambda that has a unit.
    lambdas: BTreeSet<String>,
    /// The units still to be read again.
    queue: VecDeque<usize>,
    lowered: LoweredScripts,
}

impl HandingPass<'_> {
    fn run(&mut self, bodies: &[ProcedureBody<'_>]) {
        let mut takers = BTreeSet::new();
        for (index, body) in bodies.iter().enumerate() {
            takers.extend(self.learn(index, &body.script_params, &body.scripts));
            if !body.scripts.lambdas.is_empty() || !body.scripts.selected_lambdas.is_empty() {
                self.queue.push_back(index);
            }
        }
        self.queue_callers(&takers);
        while let Some(index) = self.queue.pop_front() {
            let grown = self.read_again(index);
            self.queue_callers(&grown);
        }
    }

    fn queue_callers(&mut self, takers: &BTreeSet<String>) {
        if takers.is_empty() {
            return;
        }
        for (index, unit) in self.units.iter().enumerate() {
            if unit.calls_any(takers) && !self.queue.contains(&index) {
                self.queue.push_back(index);
            }
        }
    }

    /// Record the scripts unit `index` takes. Its names, where it is found to
    /// take more than before.
    fn learn(
        &mut self,
        index: usize,
        script_variables: &BTreeSet<String>,
        scripts: &FrameScripts,
    ) -> Vec<String> {
        if script_variables.is_empty() && scripts.outer_variables.is_empty() {
            return Vec::new();
        }
        let unit = &self.units[index];
        let mut taker = self
            .takers
            .get(&unit.name)
            .cloned()
            .unwrap_or_else(|| ScriptTaker {
                params: unit.params.to_vec(),
                namespace: unit.namespace.to_string(),
                scripts: BTreeSet::new(),
            });
        if !taker.learn(script_variables, scripts) {
            return Vec::new();
        }
        let names = qualified_lookup_keys(&unit.name);
        for name in &names {
            self.takers.0.insert(name.clone(), taker.clone());
        }
        names
    }

    /// Summarise unit `index` with the scripts it hands to the takers known so
    /// far. The names of the takers this finds.
    fn read_again(&mut self, index: usize) -> BTreeSet<String> {
        let SummaryContext {
            registry,
            bindings,
            rules,
            alias_trace,
        } = self.context;
        let unit = &self.units[index];
        let base = unit
            .procedure
            .map_or(&unit.script, |body| &body.procedure.body);
        let (body, script_variables, scripts) = with_handed_scripts(
            base,
            registry,
            bindings,
            &unit.namespace,
            &self.takers,
            &self.lowered,
        );
        let mut substitutions = BodySubstitutions::new(registry);
        let mut info = if let Some(procedure) = unit.procedure {
            let mut script_params = script_variables.clone();
            script_params.retain(|name| unit.params.contains(name));
            let read = ProcedureBody {
                name: procedure.name,
                procedure: procedure.procedure,
                body,
                script_params,
                scripts: FrameScripts::default(),
            };
            collect_procedure_upvars(
                &read,
                registry,
                bindings,
                rules,
                &mut substitutions,
                alias_trace,
            )
        } else {
            collect_upvar_targets_with_bindings(
                &body,
                &unit.params,
                registry,
                bindings,
                &unit.namespace,
                &mut substitutions,
                alias_trace,
            )
        };
        if info.runs_computed_command() && unit.info.computed_command != ComputedCommand::Runs {
            info.computed_command = ComputedCommand::Handed;
        }
        if scripts.applies_an_unread_lambda(&unit.params) {
            info.note_called_command(ComputedCommand::InText);
        }
        for (lambdas, selected) in [(&scripts.lambdas, false), (&scripts.selected_lambdas, true)] {
            for lambda in lambdas {
                let Some(key) = self.lambda(lambda) else {
                    widen_beyond_caller(&mut info, FrameLevel::Dynamic);
                    info.caller_frame_opaque_reads = true;
                    continue;
                };
                if selected {
                    info.selected_frame_calls.insert(key);
                } else {
                    info.plain_calls.insert(key);
                }
            }
        }
        self.units[index].info = info;
        self.learn(index, &script_variables, &scripts)
            .into_iter()
            .collect()
    }

    /// The key of `lambda`, which becomes a unit the first time it is met.
    fn lambda(&mut self, lambda: &Lambda) -> Option<String> {
        let key = lambda.key();
        if self.lambdas.contains(&key) {
            return Some(key);
        }
        if self.lambdas.len() == MAX_LAMBDAS {
            return None;
        }
        let index = self.units.len();
        self.lambdas.insert(key.clone());
        self.units.push(SummarisedBody {
            name: Cow::Owned(key.clone()),
            params: Cow::Owned(lambda.params.clone()),
            info: UpvarInfo::default(),
            procedure: None,
            script: lower_frame_body(&lambda.body, self.context.registry).top_level,
            namespace: Cow::Owned(lambda.namespace.clone()),
        });
        self.queue.push_back(index);
        Some(key)
    }
}
