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

//! The class of a widget that a parameter holds (#3812): known where every call
//! in the file passes an instance of one class
//! (`proc go {w} {set v [$w get]}; go [entry .e]`).

use std::collections::{HashMap, HashSet};

use tcl_registry::CommandRegistry;

use crate::ir::{Module, Procedure};
use crate::segmenter::segment_commands_local;
use crate::signature_scan::arity::is_variadic_formal_name;
use crate::taint::{InstanceClassState, factory_class};
use crate::taint_interproc::calls_outside;
use crate::value_shapes::parse_command_substitution_with_config;

/// Add to `classes` those of the parameters, for each procedure.
pub(super) fn add_parameters(
    classes: &mut HashMap<String, InstanceClassState>,
    module: &Module,
    registry: &CommandRegistry,
) {
    for (qname, procedure) in &module.procedures {
        let receivers = receivers(procedure);
        if receivers.is_empty() {
            continue;
        }
        let span = procedure.span.start()..procedure.span.end();
        let name = procedure.name.rsplit("::").next().unwrap_or_default();
        let calls = calls_outside(&module.source, name, |at| span.contains(&at));
        let known = classes.entry(qname.clone()).or_default();
        for index in receivers {
            let passed = calls
                .iter()
                .map(|call| class_of_argument(call, index, known, registry));
            let passed: Option<HashSet<String>> = passed.collect();
            if let Some(passed) = passed.filter(|passed| passed.len() == 1) {
                known.insert(procedure.params[index].clone(), passed);
            }
        }
    }
}

/// The parameters that the body runs as a command (`$w get`).
fn receivers(procedure: &Procedure) -> Vec<usize> {
    let body = procedure.body_source.as_deref().unwrap_or_default();
    let is_receiver = |name: &String| {
        !is_variadic_formal_name(name) && !name.is_empty() && {
            let head = format!("${name} ");
            body.match_indices(&head).any(|(at, _)| {
                let before = body[..at].trim_end_matches([' ', '\t']);
                before.is_empty() || before.ends_with(['[', ';', '\n', '{'])
            })
        }
    };
    let params = procedure.params.iter().enumerate();
    params
        .filter(|(_, name)| is_receiver(name))
        .map(|(index, _)| index)
        .collect()
}

/// What may follow a call that ends a script (`if 1 {go .e}`).
const ENDS: [char; 4] = [']', '}', '"', ';'];

/// The class of what a call passes at `index`, where `call` is the text after
/// the name of the procedure.
fn class_of_argument(
    call: &str,
    index: usize,
    known: &InstanceClassState,
    registry: &CommandRegistry,
) -> Option<String> {
    let config = crate::dynamic_names::lexer_config_for(registry);
    let command = segment_commands_local(call, config).into_iter().next()?;
    let word = command.texts.get(index)?;
    if word.starts_with('[') {
        let least = word.trim_end_matches(ENDS).len();
        let mut ends = (least..=word.len()).rev();
        let (head, args) =
            ends.find_map(|end| parse_command_substitution_with_config(&word[..end], config))?;
        return factory_class(registry, &head, &args).map(str::to_owned);
    }
    let name = word.trim_end_matches(ENDS);
    let classes = known.get(name)?;
    let mut classes = classes.iter();
    classes.next().filter(|_| classes.next().is_none()).cloned()
}
