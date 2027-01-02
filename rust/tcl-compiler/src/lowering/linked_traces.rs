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

//! The variables whose trace is set under another name (#3824): a procedure
//! links the name it is given, and it, or one it calls, traces the link
//! (`proc watch {n} {upvar 1 $n v; trace add variable v read cb}`).

use std::collections::{BTreeMap, BTreeSet};

use tcl_registry::CommandRegistry;
use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};

use super::{is_literal_trace_target, tracer_words, variable_trace_targets, written_traces};
use crate::ir::{Module, Script, Statement, for_each_statement};

/// For each function, the names it hands to a procedure that traces them so.
pub(super) fn handed_names(
    module: &Module,
    registry: &CommandRegistry,
) -> BTreeMap<String, BTreeSet<String>> {
    let procedures = || module.procedures.iter().map(|(name, p)| (name, &p.body));
    let mut above = BTreeSet::new();
    let own: Vec<_> = procedures()
        .map(|(name, body)| (name, traced_names(body, &mut above, module, registry)))
        .collect();
    let traces_a_link = |(name, traced): &(&String, BTreeSet<String>)| {
        let body = &module.procedures.get(*name)?.body;
        let links = |names| links_one_of(body, names, registry);
        (links(traced) || links(&above)).then(|| (*name).clone())
    };
    let watchers: Vec<String> = own.iter().filter_map(traces_a_link).collect();
    if watchers.is_empty() {
        return BTreeMap::new();
    }
    let units = module.body_units.iter().map(|(name, p)| (name, &p.body));
    let methods = module.methods.iter().map(|(name, m)| (name, &m.body));
    let top = crate::cfg::TOP_LEVEL_NAME.to_owned();
    let functions = procedures()
        .chain(units)
        .chain(methods)
        .chain([(&top, &module.top_level)]);
    functions
        .map(|(name, body)| (name.clone(), names_given_to(&watchers, body)))
        .filter(|(_, names)| !names.is_empty())
        .collect()
}

/// The literal names that `body` traces in its own frame. Those it traces in
/// the frame of its caller (`uplevel 1 {trace …}`) go to `above`.
fn traced_names(
    body: &Script,
    above: &mut BTreeSet<String>,
    module: &Module,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    let add = |stmt: &Statement, names: &mut BTreeSet<String>| {
        if let Statement::Call { args, .. } | Statement::Barrier { args, .. } = stmt {
            let command = stmt.canonical_command_or_source();
            let args = &tracer_words(stmt, args, &module.tracer_aliases)[..];
            let ends = registry
                .get(command)
                .is_some_and(|tracer| written_traces::removes_a_trace(tracer, args, registry));
            if !ends {
                names.extend(
                    variable_trace_targets(command, args, registry)
                        .into_iter()
                        .flatten(),
                );
            }
        }
    };
    for_each_statement(body, &mut |stmt| {
        add(stmt, &mut all);
        if let Statement::UpFrame {
            frame_shift: 1,
            absolute: false,
            body,
            ..
        } = stmt
        {
            for_each_statement(body, &mut |stmt| add(stmt, above));
        }
    });
    all
}

/// Whether `body` links one of `names` to a computed name of its caller.
fn links_one_of(body: &Script, names: &BTreeSet<String>, registry: &CommandRegistry) -> bool {
    let mut links = false;
    for_each_statement(body, &mut |stmt| {
        if let Statement::Call { args, .. } | Statement::Barrier { args, .. } = stmt
            && let Some(effect) = registry.frame_effect(stmt.canonical_command_or_source())
            && effect.layout == FrameArgLayout::AliasPairs
        {
            let (level, pairs) = effect.resolve_in(args, registry);
            links |= level == FrameLevel::DEFAULT
                && pairs
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .any(|pair| pair[0].starts_with('$') && names.contains(&pair[1]));
        }
    });
    links
}

/// The literal arguments of the calls in `body` to one of `procedures`.
fn names_given_to(procedures: &[String], body: &Script) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for_each_statement(body, &mut |stmt| {
        if let Statement::Call { args, .. } | Statement::Barrier { args, .. } = stmt {
            let command = stmt.canonical_command_or_source().trim_start_matches("::");
            let is_called = |name: &String| {
                let rest = name.strip_suffix(command);
                rest.is_some_and(|rest| rest.ends_with("::"))
            };
            if !command.is_empty() && procedures.iter().any(is_called) {
                let literal = args.iter().filter(|arg| is_literal_trace_target(arg));
                names.extend(literal.cloned());
            }
        }
    });
    names
}
