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

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use tcl_lexer::Span;
use tcl_registry::CommandRegistry;

use crate::ir::{Module, Procedure, Statement, for_each_statement};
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
    let bindings = OnceCell::new();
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
            let passed = calls.iter().map(|&(at, call)| {
                let word = argument(call, index, registry)?;
                let bindings = bindings.get_or_init(|| Binding::all(module, registry));
                let bound = bindings.iter().find(|binding| binding.names(&word, at));
                match bound {
                    Some(binding) => class_of_window(&binding.window, known, registry),
                    None => class_of_word(&word, known, registry),
                }
            });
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

/// What a call passes at `index`, where `call` is the text after the name of
/// the procedure.
fn argument(call: &str, index: usize, registry: &CommandRegistry) -> Option<String> {
    let config = crate::dynamic_names::lexer_config_for(registry);
    let command = segment_commands_local(call, config).into_iter().next()?;
    command.texts.into_iter().nth(index)
}

/// The class of the instance that `word` names or makes.
fn class_of_word(
    word: &str,
    known: &InstanceClassState,
    registry: &CommandRegistry,
) -> Option<String> {
    if word.starts_with('[') {
        let config = crate::dynamic_names::lexer_config_for(registry);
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

/// The class of the widgets with the binding tag `window`: one widget, or all
/// those of a window class.
fn class_of_window(
    window: &str,
    known: &InstanceClassState,
    registry: &CommandRegistry,
) -> Option<String> {
    let of_class = || {
        let command = registry.window_class_command(window)?;
        let class = registry.object_class(command)?;
        Some(class.class_name.to_owned())
    };
    class_of_word(window, known, registry).or_else(of_class)
}

/// A script that runs for the events of a window.
struct Binding {
    window: String,
    /// What stands for the window in the script.
    name: &'static str,
    script: Span,
}

impl Binding {
    fn all(module: &Module, registry: &CommandRegistry) -> Vec<Self> {
        let procedures = module.procedures.values().map(|procedure| &procedure.body);
        let mut found = Vec::new();
        for script in procedures.chain([&module.top_level]) {
            for_each_statement(script, &mut |statement| {
                let (Statement::Call { args, tokens, .. }
                | Statement::Barrier { args, tokens, .. }) = statement
                else {
                    return;
                };
                let command = statement.canonical_command_or_source();
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                let Some(last) = words.len().checked_sub(1) else {
                    return;
                };
                let surface = registry.own_surface_query();
                let bound = registry.bound_window(command, &words, last, surface);
                let script = tokens.as_ref().and_then(|tokens| tokens.argv.get(last + 1));
                if let (Some((window, name)), Some(&script)) = (bound, script) {
                    let window = args[window].clone();
                    found.push(Self {
                        window,
                        name,
                        script,
                    });
                }
            });
        }
        found
    }

    /// Whether `word` stands for the window, in a call at `at`.
    fn names(&self, word: &str, at: usize) -> bool {
        let script = self.script.start() as usize..self.script.end() as usize;
        script.contains(&at) && word.trim_end_matches(ENDS) == self.name
    }
}
