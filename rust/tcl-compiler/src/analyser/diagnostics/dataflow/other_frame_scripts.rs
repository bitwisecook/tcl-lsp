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

//! W210 in a script that a command runs later or in another frame.
//!
//! `after 0 {puts $x}`, or `uplevel #0 {…}` and `namespace eval q {…}` in a
//! `catch`: the text reads the global frame or a namespace, so no function of
//! the module holds the read. At the top level, a script that runs at once
//! reads what the statement would. Any other may run at any time, so there a
//! name is reported only where nothing in the module sets it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use tcl_lexer::Span;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use super::read_verdict::{Read, ReadFrame, ReadState, Verdict};
use crate::analyser::Analyser;
use crate::analyser::script_argument_reads::ScriptArgumentReads;
use crate::analyser::types::{DiagCode, Diagnostic, Severity};
use crate::cfg::BlockId;
use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::ir::Statement;
use crate::ssa::{UseClass, Version};
use crate::unseen_effects::UnseenKind;
use crate::var_refs::{VarReferenceScanner, VarScanOptions};

/// The variables that each `namespace eval` body sets, with where the body
/// starts, by the last part of the namespace's name.
pub(crate) type NamespaceVariables = HashMap<String, Vec<(u32, HashSet<String>)>>;

/// A script found in the words of the statement at `span`.
struct Found {
    script: Script,
    block: BlockId,
    index: usize,
    span: Span,
}

struct Script {
    text: String,
    /// The last part of the namespace it runs in, or `None` for the global one.
    namespace: Option<String>,
    runs: Runs,
}

/// What the `namespace eval` bodies of `cu` set.
pub(in crate::analyser::diagnostics) fn namespace_variables(
    cu: &CompilationUnit,
) -> NamespaceVariables {
    let mut found = NamespaceVariables::new();
    for (name, unit) in &cu.body_units {
        if let Some(namespace) = name.rsplit("::").nth(1) {
            let set = super::super::helpers::collect_defined_vars(&unit.cfg);
            let statements = unit.cfg.blocks.values().flat_map(|block| &block.statements);
            let start = statements
                .map(|statement| unit.abs_span(statement.span()).start())
                .min()
                .unwrap_or_default();
            found
                .entry(namespace.to_owned())
                .or_default()
                .push((start, set));
        }
    }
    found
}

impl Analyser {
    /// Report the reads of names that nothing sets, in the scripts that may run
    /// at any time. `known` holds the globals that are set in ways a unit's own
    /// code does not show; `resolves` says whether the module or the registry
    /// knows a command.
    pub(in crate::analyser::diagnostics) fn emit_other_frame_reads(
        &mut self,
        cu: &CompilationUnit,
        registry: &CommandRegistry,
        known: &HashSet<String>,
        resolves: &dyn Fn(&str) -> bool,
    ) {
        let config = self.lexer_config();
        let top = scripts_of(&cu.top_level, registry);
        let units = cu.procedures.values();
        let mut found: Vec<(bool, Found)> = top.into_iter().map(|found| (true, found)).collect();
        found.extend(
            units
                .flat_map(|unit| scripts_of(unit, registry))
                .map(|found| (false, found)),
        );
        if found.is_empty() || unseen_code_may_set(&cu.top_level) {
            return;
        }
        let mut globals = super::super::helpers::collect_defined_vars(&cu.top_level.cfg);
        globals.extend(known.iter().cloned());
        let context = self.analysis_context();
        let dialect = Some(context.context().authoring_query());
        let mut first: BTreeMap<String, Span> = BTreeMap::new();
        for (at, (top_level, here)) in found.iter().enumerate() {
            let text = &here.script.text;
            if here.script.runs == Runs::InItsOwn
                || *top_level && here.script.runs == Runs::AtOnce
                || !heads(text, config).iter().all(|head| resolves(head))
            {
                continue;
            }
            for name in reads(text, config, registry) {
                let others = found.iter().enumerate().filter(|(other, _)| *other != at);
                let bound = others
                    .map(|(_, (_, other))| other)
                    .any(|other| mentions(other, &name))
                    || globals.iter().any(|written| same_variable(written, &name))
                    || self.namespace_has(here, &name)
                    || registry.is_readable_at_startup(&name, dialect)
                    || registry.is_initially_bound(&name, dialect);
                if !bound {
                    let at = self.read_in(here, &name);
                    first.entry(name).or_insert(at);
                }
            }
        }
        for (name, span) in first {
            let message = format!("Variable '{name}' is read before it is set");
            let warning = Diagnostic::new(DiagCode::W210, span, message, Severity::Warning);
            self.result.diagnostics.push(warning);
        }
    }

    /// The reads that a script at the top level makes at once, as reads of the
    /// statement that runs it.
    pub(super) fn first_other_frame_reads(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        state: &mut ReadState<'_>,
        first: &mut HashMap<String, Span>,
    ) {
        let Some(registry) = self.registry.as_deref().filter(|_| frame.initial_global) else {
            return;
        };
        let found = scripts_of(fu, registry);
        for (at, here) in found
            .iter()
            .enumerate()
            .filter(|(_, found)| found.script.runs == Runs::AtOnce)
        {
            for name in reads(&here.script.text, self.lexer_config(), registry) {
                let mut others = found.iter().enumerate().filter(|(other, _)| *other != at);
                let statement = &fu.cfg.blocks[&here.block].statements[here.index];
                let read = Read {
                    name: &name,
                    version: version_before(fu, (here.block, here.index), &name),
                    block: here.block,
                    block_name: fu.cfg.block_name(here.block),
                    index: i32::try_from(here.index).unwrap_or(i32::MAX),
                    statement: Some(statement),
                    terminator: None,
                    span: here.span,
                    class: UseClass::Substituted,
                    chain: None,
                };
                let elsewhere = others.any(|(_, other)| mentions(other, &name))
                    || self.namespace_has(here, &name);
                let mut unset = || match read.version {
                    0 => {
                        let at = (read.block, read.index);
                        self.entry_leaves_unset(fu, frame, &read)
                            && !frame.unseen.may_write_by_name_before(at.0, at.1)
                    }
                    _ => self.read_verdict(fu, frame, state, &read) != Verdict::Silent,
                };
                if first.contains_key(&name) || elsewhere || !unset() {
                    continue;
                }
                let at = self.read_in(here, &name);
                first.insert(name, at);
            }
        }
    }

    /// Report the reads of scripts that the procedure `fu` runs in its own frame
    /// of names only the caller has.
    pub(super) fn emit_script_argument_reads(&mut self, fu: &FunctionUnit, frame: &ReadFrame<'_>) {
        if !frame.in_procedure {
            return;
        }
        let mut first: BTreeMap<u32, (String, Span)> = BTreeMap::new();
        for script in &self.script_argument_reads {
            if script.procedure != fu.cfg.name {
                continue;
            }
            for (name, span) in &script.reads {
                let absent = |&run: &Span| self.absent_at_run(fu, frame, script, (run, name));
                if script.runs.iter().all(absent) {
                    first.insert(span.start(), (name.clone(), *span));
                }
            }
        }
        for (name, span) in first.into_values() {
            let message = format!("Variable '{name}' is read before it is set");
            let warning = Diagnostic::new(DiagCode::W210, span, message, Severity::Warning);
            self.result.diagnostics.push(warning);
        }
    }

    /// Whether `fu` has no variable `name` when its command at `run` runs
    /// `script`.
    fn absent_at_run(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        script: &ScriptArgumentReads,
        (run, name): (Span, &str),
    ) -> bool {
        // A statement that may set any name does so by the script alone.
        let runs_only_it = |span: Span| {
            script.runs.iter().any(|&run| encloses(span, run))
                && !script.unspelled.iter().any(|&other| encloses(span, other))
        };
        let Some((block, index, span)) = statement_around(fu, run) else {
            return false;
        };
        let code = &fu.cfg.blocks[&block];
        let read = Read {
            name,
            version: version_before(fu, (block, index), name),
            block,
            block_name: fu.cfg.block_name(block),
            index: i32::try_from(index).unwrap_or(-1),
            statement: code.statements.get(index),
            terminator: None,
            span,
            class: UseClass::Substituted,
            chain: None,
        };
        let known = |site| span_at(fu, site).is_some_and(runs_only_it);
        read.version == 0
            && !frame.params.contains(name)
            && runs_only_it(span)
            && self.entry_leaves_unset(fu, frame, &read)
            && !(frame.unseen).may_write_by_name_beside(&fu.cfg, known, (block, read.index))
    }

    /// Whether nothing before `read`, which no store of the function reaches,
    /// may have set its variable, apart from writes of a name nothing spells.
    fn entry_leaves_unset(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        read: &Read<'_>,
    ) -> bool {
        let (name, at) = (read.name, (read.block, read.index));
        !frame.extra_known_defined.contains(name)
            && !frame.scope_aliases.contains(name)
            && !frame.supp.suppresses(name)
            && !self.startup_read_facts(frame, name, 0, false).readable
            && !frame.unseen.ran_before_must(&fu.ssa, at.0, at.1)
            && !frame.unseen.callee_may_write_before(&fu.ssa, at.0, at.1)
    }

    /// Whether a `namespace eval` of another statement sets `name`. A script
    /// that sets it after it reads it fails the first time.
    fn namespace_has(&self, here: &Found, name: &str) -> bool {
        let namespace = here.script.namespace.as_ref();
        let bodies = namespace.and_then(|namespace| self.namespace_variables.get(namespace));
        bodies
            .into_iter()
            .flatten()
            .filter(|(start, _)| !(here.span.start()..here.span.end()).contains(start))
            .any(|(_, set)| set.iter().any(|written| same_variable(written, name)))
    }

    /// Where the script's text in the source first reads `name`, or else its
    /// statement.
    fn read_in(&self, found: &Found, name: &str) -> Span {
        let text = &found.script.text;
        let start = found.span.start() as usize;
        let place = || {
            let written = self.source.get(start..found.span.end() as usize)?;
            let base = start + written.find(text.as_str())?;
            let mut places = occurrences(text, name);
            let (at, length) = places.find_map(|(at, read)| read.map(|read| (at, read)))?;
            let start = u32::try_from(base + at).ok()?;
            Some(Span::new(start, start + u32::try_from(length).ok()?))
        };
        place().unwrap_or(found.span)
    }
}

/// The source of the statement `index` of `block`, or of its terminator
/// (`usize::MAX`).
fn span_at(fu: &FunctionUnit, (block, index): (BlockId, usize)) -> Option<Span> {
    let code = fu.cfg.blocks.get(&block)?;
    let statement = code.statements.get(index).map(Statement::span);
    let span = statement.or_else(|| code.terminator.as_ref()?.span())?;
    Some(fu.abs_span(span))
}

fn encloses(outer: Span, inner: Span) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end()
}

/// The innermost statement around the command at `run`, or terminator
/// (`usize::MAX`), with its source.
fn statement_around(fu: &FunctionUnit, run: Span) -> Option<(BlockId, usize, Span)> {
    let blocks = super::super::considered_blocks(fu).into_iter();
    let places = blocks.flat_map(|block| {
        let count = fu
            .cfg
            .blocks
            .get(&block)
            .map_or(0, |code| code.statements.len());
        (0..count)
            .chain([usize::MAX])
            .map(move |index| (block, index))
    });
    places
        .filter_map(|(block, index)| Some((block, index, span_at(fu, (block, index))?)))
        .filter(|&(_, _, span)| encloses(span, run))
        .min_by_key(|&(block, index, span)| (span.end() - span.start(), block, index))
}

/// The version of `name` that reaches statement `index` of `block`.
fn version_before(fu: &FunctionUnit, (block, index): (BlockId, usize), name: &str) -> Version {
    let (Some(symbol), Some(block)) = (fu.ssa.var_symbol(name), fu.ssa.blocks.get(&block)) else {
        return 0;
    };
    let mut before = block.statements.iter().take(index).rev();
    before
        .find_map(|statement| statement.defs.get(&symbol))
        .or_else(|| block.entry_versions.get(&symbol))
        .copied()
        .unwrap_or(0)
}

/// Whether code the module cannot see runs in the global frame. A file that is
/// sourced does not silence a read, as elsewhere in W210.
fn unseen_code_may_set(top: &FunctionUnit) -> bool {
    let considered = super::super::considered_blocks(top);
    let unseen = super::super::helpers::w210_unseen(top, &considered, true);
    unseen.may_write_by_name()
        || unseen
            .sites()
            .any(|site| site.kind != UnseenKind::SourcedFile)
}

/// The scripts in the calls of `unit` that run in the global frame or in a
/// namespace, in order.
fn scripts_of(unit: &FunctionUnit, registry: &CommandRegistry) -> Vec<Found> {
    let mut blocks: Vec<BlockId> = super::super::considered_blocks(unit).into_iter().collect();
    blocks.sort_unstable();
    let mut found = Vec::new();
    for block in blocks {
        let statements = unit.cfg.blocks.get(&block).map(|block| &block.statements);
        for (index, statement) in statements.into_iter().flatten().enumerate() {
            let Statement::Call {
                args,
                tokens: Some(tokens),
                ..
            } = statement
            else {
                continue;
            };
            let mut scripts = Vec::new();
            let command = statement.canonical_command_or_source();
            let braced = |index: usize| tokens.arg_is_braced_literal(index);
            collect_scripts(command, args, &braced, registry, 0, &mut scripts);
            let span = unit.abs_span(statement.span());
            found.extend(scripts.into_iter().map(|script| Found {
                script,
                block,
                index,
                span,
            }));
        }
    }
    found
}

/// The commands that `script` calls by name.
fn heads(script: &str, config: tcl_lexer::LexerConfig) -> Vec<String> {
    crate::segmenter::segment_commands_with_offset_and_config(script, 0, config)
        .into_iter()
        .filter_map(|command| command.texts.into_iter().next())
        .collect()
}

fn collect_scripts(
    command: &str,
    args: &[String],
    braced: &dyn Fn(usize) -> bool,
    registry: &CommandRegistry,
    depth: u32,
    found: &mut Vec<Script>,
) {
    if crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return;
    }
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let bodies = registry.arg_indices_for_role(command, &words, ArgRole::Body);
    let elsewhere = crate::ssa::structural_word_indices(command, args, braced, registry);
    for index in bodies
        .into_iter()
        .filter(|&index| index < args.len() && braced(index))
    {
        if !elsewhere.contains(&index) {
            let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
            let commands =
                crate::segmenter::segment_commands_with_offset_and_config(&args[index], 0, config);
            for inner in commands {
                if let Some((head, args)) = inner.texts.split_first() {
                    let braced = |index: usize| crate::ssa::is_braced_text(&inner, index);
                    collect_scripts(head, args, &braced, registry, depth + 1, found);
                }
            }
        } else if let Some(runs) = runs_elsewhere(command, &words, registry) {
            let named = registry.arg_indices_for_role(command, &words, ArgRole::NamespaceName);
            let namespace = named.first().and_then(|&index| words.get(index));
            found.push(Script {
                text: args[index].clone(),
                namespace: namespace
                    .and_then(|name| name.rsplit("::").next())
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
                runs,
            });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Runs {
    AtOnce,
    Later,
    /// Later, with variables of its own (`snit::method`), or those of a
    /// connection (`when`): it may set one of another script here, and what it
    /// reads isn't judged here.
    InItsOwn,
}

/// When a body that the command keeps from the enclosing frame runs, unless it
/// is the body of a procedure.
fn runs_elsewhere(command: &str, words: &[&str], registry: &CommandRegistry) -> Option<Runs> {
    let traits = registry.invocation_traits(command, words, registry.own_surface_query());
    if traits.contains(Traits::DEFERS_BODY) {
        let runs = if traits.contains(Traits::BODY_RUNS_IN_OWN_FRAME) {
            Runs::InItsOwn
        } else {
            Runs::Later
        };
        return (!traits.contains(Traits::DEFINES_PROCEDURE)).then_some(runs);
    }
    let shared = traits.contains(Traits::EVALUATES_CODE | Traits::SCRIPT_CONCATENATES_ARGS)
        && registry
            .frame_effect(command)
            .is_none_or(|effect| effect.resolve_in(words, registry).0.is_global_frame());
    shared.then_some(Runs::AtOnce)
}

/// The variables that `script` itself reads as `$name`, and does not name
/// before in another way.
pub(in crate::analyser) fn reads(
    script: &str,
    config: tcl_lexer::LexerConfig,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let own = crate::ssa::in_frame_script(script, config, registry, 0);
    let mut scanner = VarReferenceScanner::with_config(
        VarScanOptions {
            include_var_read_roles: false,
            recurse_cmd_substitutions: true,
            include_reads_before_write: false,
            element_qualified: false,
        },
        config,
    );
    let unset = |name: &String| {
        let read = occurrences(script, name).next().and_then(|(_, read)| read);
        !name.contains(':') && read.is_some()
    };
    let names = scanner.scan_word(&own, registry);
    names.into_iter().filter(unset).collect()
}

/// Whether `written` may name the variable `name` of a namespace.
fn same_variable(written: &str, name: &str) -> bool {
    let array = written.split_once('(').map_or(written, |(array, _)| array);
    array.rsplit("::").next() == Some(name)
}

/// Whether a script spells `name` other than to read it (`info exists x`).
fn mentions(found: &Found, name: &str) -> bool {
    occurrences(&found.script.text, name).any(|(_, read)| read.is_none())
}

/// Where `script` spells `name` as a word of its own, with the length of the
/// read where it is `$name` or `${name}`.
pub(in crate::analyser) fn occurrences<'s>(
    script: &'s str,
    name: &'s str,
) -> impl Iterator<Item = (usize, Option<usize>)> + 's {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    script.match_indices(name).filter_map(move |(at, _)| {
        let (before, after) = (&script[..at], &script[at + name.len()..]);
        if before.ends_with(part) || after.starts_with(part) {
            None
        } else if before.ends_with('$') {
            Some((at - 1, Some(name.len() + 1)))
        } else if before.ends_with("${") && after.starts_with('}') {
            Some((at - 2, Some(name.len() + 3)))
        } else {
            Some((at, None))
        }
    })
}
