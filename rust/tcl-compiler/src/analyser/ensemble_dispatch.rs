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

//! Which command an ensemble call dispatches to.
//!
//! An ensemble reads its table when it is **called** (`tclEnsemble.c`,
//! `NsEnsembleImplementationCmd` and `BuildEnsembleConfig`), so the answer
//! belongs to the point where the call runs and not to the point where the
//! walk meets it. Every call is therefore settled after the walk, over the
//! ordered [`EnsembleRecord`] log. tclsh 8.5.19 to 9.1.0 agree on all of
//! these:
//!
//! ```tcl
//! proc main {} { tool work }   ;# w: the file has loaded when main runs
//! namespace eval tool {
//!     proc work {} { return w }
//!     namespace export wo*
//!     namespace ensemble create
//! }
//! proc tool::sub {} { tool work }   ;# w: ::tool::tool does not exist, ::tool does
//! proc reset {} { namespace eval tool { namespace export -clear } }
//! tool work                    ;# w: nothing called reset
//! ```
//!
//! Without `-map` or `-subcommands` the subcommands are the commands the
//! namespace *exports* at the call, wherever they were defined. The patterns
//! come from [`super::namespace_exports`], so an export or `-clear` in a proc
//! that may never run can add a subcommand but never remove one.
//!
//! A **literal** export pattern (`namespace export work`) is the proc's name
//! written as data, as a `-subcommands {work}` entry is, so it is recorded as
//! a reference and a rename rewrites it. A glob names no proc.

use std::collections::{BTreeMap, HashMap, HashSet};

use tcl_lexer::Span;

use crate::signature_scan::types::{
    EnsembleSubcommandProvenance, OpenEnsembleDispatch, SignatureCommandInvocation,
};

use crate::segmenter::segment_commands_with_offset_and_config;

use super::Analyser;
use super::indirection::in_effect_within;
use super::namespace_exports::{
    self, ExportEvent, ExportSet, ExportTimeline, LoadOrder, PlacedOffset,
};
use super::types::{AnalysisResult, EnsembleRecord, EnsembleSubcommandTarget, EnsembleTable};

/// The end of the document at load level: everything in it has loaded.
const LOADED: PlacedOffset = (u32::MAX, None);

/// Where an ensemble's subcommands come from at one point of a timeline.
#[derive(Debug, Default)]
pub struct DispatchTable<'r> {
    explicit: BTreeMap<&'r str, &'r EnsembleSubcommandTarget>,
    /// The namespace whose exported commands are subcommands too.
    pub exports_of: Option<&'r str>,
}

impl<'r> DispatchTable<'r> {
    /// Fold one ensemble's `records` as they stand at `query`.
    ///
    /// A literal entry counts once its command may have run. The exports count
    /// until an explicit table that surely ran by `query` surely replaced
    /// them.
    pub fn at<P: Copy>(
        records: impl IntoIterator<Item = (&'r EnsembleTable, P)>,
        order: &(impl ExportTimeline<P> + ?Sized),
        query: P,
    ) -> Self {
        let visible: Vec<(&EnsembleTable, P)> = records
            .into_iter()
            .filter(|&(_, at)| order.has_run(at, query).unwrap_or(true))
            .collect();
        let mut table = Self::default();
        for &(entry, at) in &visible {
            match entry {
                EnsembleTable::Explicit(entries) => table
                    .explicit
                    .extend(entries.iter().map(|(sub, target)| (sub.as_str(), target))),
                EnsembleTable::Exports(ns) => {
                    let replaced = visible.iter().any(|&(other, later)| {
                        matches!(other, EnsembleTable::Explicit(_))
                            && order.surely_ran(later, query)
                            && order.surely_ran(at, later)
                    });
                    if !replaced {
                        table.exports_of = Some(ns);
                    }
                }
            }
        }
        table
    }

    /// The command `sub` dispatches to, by the rule the engines share
    /// ([`tcl_cmd_core::ensemble::resolve_subcommand`]): an exact name, then
    /// a unique prefix when `prefixes` allows it. `exported` holds the
    /// `(tail, qualified name)` of each command [`Self::exports_of`] exports.
    #[must_use]
    pub fn resolve(
        &self,
        sub: &str,
        prefixes: bool,
        exported: &[(&str, &str)],
    ) -> Option<EnsembleSubcommandTarget> {
        let mut names: Vec<&str> = self
            .explicit
            .keys()
            .copied()
            .chain(exported.iter().map(|&(tail, _)| tail))
            .collect();
        names.sort_unstable();
        names.dedup();
        let index = tcl_cmd_core::ensemble::resolve_subcommand(&names, sub.as_bytes(), prefixes)?;
        let name = names[index];
        self.explicit.get(name).map(|&t| t.clone()).or_else(|| {
            exported
                .iter()
                .find(|&&(tail, _)| tail == name)
                .map(|&(_, target)| EnsembleSubcommandTarget {
                    target: target.to_owned(),
                    provenance: EnsembleSubcommandProvenance::Exports,
                    baked: false,
                })
        })
    }
}

/// One namespace's procs and export events, placed once for many queries.
struct NamespaceCommands<'r> {
    events: Vec<ExportEvent<'r, PlacedOffset>>,
    /// The tail, qualified name and earliest definition of each proc and of
    /// each ensemble, which another ensemble can export.
    procs: Vec<(&'r str, &'r str, u32)>,
}

impl<'r> NamespaceCommands<'r> {
    fn new(result: &'r AnalysisResult, ns: &str) -> Self {
        let prefix = format!("{}::", ns.trim_end_matches(':'));
        let tail_in = |q: &'r str| {
            q.strip_prefix(&prefix)
                .filter(|tail| !tail.is_empty() && !tail.contains("::"))
        };
        let mut procs: Vec<(&str, &str, u32)> = result
            .all_procs
            .iter()
            .map(|(q, p)| (q, p.name_span))
            .chain(result.proc_declaration_sites.iter().map(|(q, s)| (q, *s)))
            .filter_map(|(q, span)| Some((tail_in(q)?, q.as_str(), span.start())))
            .filter(|(_, q, _)| result.all_procs.contains_key(*q))
            .chain(result.ensembles.iter().filter_map(|r| {
                let name = r.ensemble.as_str();
                Some((tail_in(name)?, name, r.at))
            }))
            .collect();
        procs.sort_unstable();
        procs.dedup_by_key(|&mut (tail, ..)| tail);
        Self {
            events: result
                .namespace_exports
                .iter()
                .filter(|e| e.ns == ns)
                .map(|e| ExportEvent::of(e, placed(result, e.range.start())))
                .collect(),
            procs,
        }
    }

    /// The `(tail, qualified name)` of each command that may be exported at
    /// `query`.
    fn exported_at(&self, query: PlacedOffset) -> Vec<(&'r str, &'r str)> {
        let patterns: ExportSet<'_> =
            namespace_exports::in_force_surely(self.events.iter().copied(), &LoadOrder, query)
                .into_iter()
                .map(|(pattern, _)| pattern)
                .collect();
        self.procs
            .iter()
            .filter(|&&(tail, _, at)| {
                in_effect_within(at, query.0, query.1) && patterns.admits(tail)
            })
            .map(|&(tail, q, _)| (tail, q))
            .collect()
    }
}

fn placed(result: &AnalysisResult, at: u32) -> PlacedOffset {
    (at, result.innermost_definition_body_span(at))
}

/// The ensembles of a document and what their namespaces hold, read once for
/// many calls.
struct DocumentTables<'r> {
    result: &'r AnalysisResult,
    records: HashMap<String, Vec<(&'r EnsembleTable, PlacedOffset)>>,
    namespaces: HashMap<&'r str, NamespaceCommands<'r>>,
}

impl<'r> DocumentTables<'r> {
    /// The command `ensemble` runs for `sub` at `call`.
    fn resolve(
        &mut self,
        ensemble: &str,
        sub: &str,
        call: PlacedOffset,
    ) -> Option<EnsembleSubcommandTarget> {
        let result = self.result;
        if !self.records.contains_key(ensemble) {
            let records = records_of(result, ensemble).collect();
            self.records.insert(ensemble.to_owned(), records);
        }
        let table = DispatchTable::at(self.records[ensemble].iter().copied(), &LoadOrder, call);
        let exported = table.exports_of.map_or_else(Vec::new, |ns| {
            self.namespaces
                .entry(ns)
                .or_insert_with(|| NamespaceCommands::new(result, ns))
                .exported_at(call)
        });
        table.resolve(sub, !result.ensemble_refuses_prefixes(ensemble), &exported)
    }
}

fn records_of<'r>(
    result: &'r AnalysisResult,
    ensemble: &str,
) -> impl Iterator<Item = (&'r EnsembleTable, PlacedOffset)> {
    result
        .ensembles
        .iter()
        .filter(move |r| r.ensemble == ensemble)
        .map(|r| (&r.table, placed(result, r.at)))
}

/// The object commands of a document or a workspace. A `::`-rooted name is
/// exact; any other was created in a namespace no record gives, and could be
/// the command of that name in any.
#[derive(Debug, Default)]
pub struct ObjectCommands<'r>(HashSet<&'r str>);

impl<'r> ObjectCommands<'r> {
    /// Every object command `result` records a creation of.
    #[must_use]
    pub fn of(result: &'r AnalysisResult) -> Self {
        let placed: HashSet<&str> = result
            .instance_command_bindings
            .iter()
            .map(|binding| binding.qualified_name.as_str())
            .collect();
        let tails: HashSet<&str> = placed
            .iter()
            .map(|name| crate::naming::key_tail(name))
            .collect();
        let unplaced = result
            .created_instance_commands
            .iter()
            .map(String::as_str)
            .filter(|name| !tails.contains(crate::naming::key_tail(name)));
        Self(placed.iter().copied().chain(unplaced).collect())
    }

    /// The names, for [`FromIterator`] to read back.
    pub fn iter(&self) -> impl Iterator<Item = &'r str> + '_ {
        self.0.iter().copied()
    }

    /// Whether `command` may be one of them.
    #[must_use]
    pub fn may_include(&self, command: &str) -> bool {
        self.0.contains(command)
            || command
                .match_indices("::")
                .any(|(at, separator)| self.0.contains(&command[at + separator.len()..]))
    }
}

impl<'r> FromIterator<&'r str> for ObjectCommands<'r> {
    fn from_iter<I: IntoIterator<Item = &'r str>>(names: I) -> Self {
        Self(names.into_iter().collect())
    }
}

/// Whether the document defines `command` as something other than an ensemble.
fn defined_here(result: &AnalysisResult, command: &str) -> bool {
    result.all_procs.contains_key(command)
        || result.all_classes.contains_key(command)
        || result.command_aliases.contains_key(command)
        || result.renamed_commands.contains_key(command)
}

/// Every command name `inv`'s head could mean, in Tcl's order.
fn head_candidates(
    inv: &SignatureCommandInvocation,
    paths: &HashMap<String, Vec<String>>,
) -> Vec<String> {
    if !inv.resolution_candidates.is_empty() {
        return inv.resolution_candidates.clone();
    }
    let Some(resolved) = inv.resolved_qualified_name.as_deref() else {
        return Vec::new();
    };
    let ns = resolved
        .strip_suffix(inv.name.as_str())
        .and_then(|ns| ns.strip_suffix("::"));
    match ns {
        Some(ns) if !inv.name.starts_with("::") => {
            let ns = if ns.is_empty() { "::" } else { ns };
            let path = paths.get(ns).map_or(&[][..], Vec::as_slice);
            crate::naming::command_resolution_candidates(ns, path, &inv.name)
        }
        _ => vec![resolved.to_owned()],
    }
}

impl Analyser {
    /// File one `namespace ensemble create|configure`: its literal `-map` or
    /// `-subcommands` entries (`explicit`), or for a `create` without either,
    /// the exports of `ns`. `at` is the offset of its operation word.
    pub(super) fn record_ensemble(
        &mut self,
        ns: &str,
        ensemble: &str,
        explicit: Option<Vec<(String, EnsembleSubcommandTarget)>>,
        is_create: bool,
        at: u32,
    ) {
        let table = match explicit {
            Some(entries) => EnsembleTable::Explicit(entries),
            None if is_create => EnsembleTable::Exports(ns.to_owned()),
            None => return,
        };
        self.result.ensembles.push(EnsembleRecord {
            ensemble: ensemble.to_owned(),
            at,
            table,
        });
    }

    /// Whether `ensemble` dispatches `sub` to a proc its namespace exports,
    /// from what the walk has recorded so far.
    pub(super) fn exports_ensemble_subcommand(&self, ensemble: &str, sub: &str) -> bool {
        let table = DispatchTable::at(records_of(&self.result, ensemble), &LoadOrder, LOADED);
        table.exports_of.is_some_and(|ns| {
            NamespaceCommands::new(&self.result, ns)
                .exported_at(LOADED)
                .iter()
                .any(|&(tail, _)| tail == sub)
        })
    }

    /// File the export-derived subcommands each ensemble has once the document
    /// has loaded in [`AnalysisResult::ensemble_subcommand_targets`].
    pub(super) fn file_export_tables(&mut self) {
        let ensembles: HashSet<&str> = self
            .result
            .ensembles
            .iter()
            .filter(|r| matches!(r.table, EnsembleTable::Exports(_)))
            .map(|r| r.ensemble.as_str())
            .collect();
        let mut tables: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for ensemble in ensembles {
            let table = DispatchTable::at(records_of(&self.result, ensemble), &LoadOrder, LOADED);
            let exported = table.exports_of.map_or_else(Vec::new, |ns| {
                NamespaceCommands::new(&self.result, ns).exported_at(LOADED)
            });
            tables.push((
                ensemble.to_owned(),
                exported
                    .into_iter()
                    .map(|(tail, q)| (tail.to_owned(), q.to_owned()))
                    .collect(),
            ));
        }
        for (ensemble, exported) in tables {
            let subs = self
                .result
                .ensemble_subcommand_targets
                .entry(ensemble)
                .or_default();
            subs.retain(|_, t| t.provenance != EnsembleSubcommandProvenance::Exports);
            for (tail, target) in exported {
                subs.entry(tail).or_insert(EnsembleSubcommandTarget {
                    target,
                    provenance: EnsembleSubcommandProvenance::Exports,
                    baked: false,
                });
            }
        }
    }

    /// Record a reference for every call that dispatches through an ensemble
    /// of this document. Runs once every definition is recorded, and before
    /// [`Self::finalise_invocation_resolutions`] settles what it records.
    pub(super) fn settle_ensemble_dispatches(&mut self) {
        if self.result.ensembles.is_empty() {
            return;
        }
        self.result.ensembles.sort_by_key(|r| r.at);
        self.file_export_tables();
        self.record_export_words();

        let result = &self.result;
        let ensembles: HashSet<&str> = result
            .ensembles
            .iter()
            .map(|r| r.ensemble.as_str())
            .collect();
        let tails: HashSet<&str> = ensembles
            .iter()
            .map(|e| crate::naming::key_tail(e))
            .collect();
        let mut tables = DocumentTables {
            result,
            records: HashMap::new(),
            namespaces: HashMap::new(),
        };
        let objects = ObjectCommands::of(result);
        let mut settled = Vec::new();
        for inv in &result.command_invocations {
            if inv.subcommand_word.is_none() && inv.command_end.is_none() {
                continue;
            }
            let head = inv.resolved_qualified_name.as_deref().unwrap_or_default();
            if !tails.contains(crate::naming::key_tail(head)) {
                continue;
            }
            let candidates = head_candidates(inv, &self.namespace_paths);
            let Some(ensemble) = candidates
                .iter()
                .find_map(|c| {
                    if objects.may_include(c) {
                        return Some(None);
                    }
                    ensembles
                        .get(c.as_str())
                        .map(|e| Some(*e))
                        .or_else(|| defined_here(result, c).then_some(None))
                })
                .flatten()
            else {
                continue;
            };
            let mut ensemble = ensemble.to_owned();
            let mut words = self.call_words(inv);
            let mut argc = inv.argc;
            loop {
                let Some(parameters) = result.parameters_of_ensemble(&ensemble) else {
                    break;
                };
                let at = parameters as usize;
                let Some(word) = words.get(at).copied().flatten() else {
                    break;
                };
                let sub = &self.source[word.start() as usize..word.end() as usize];
                let call = placed(result, inv.range.start());
                let Some(target) = tables.resolve(&ensemble, sub, call) else {
                    break;
                };
                // The target gets the parameters, then what follows.
                words.remove(at);
                argc = argc.map(|argc| argc.saturating_sub(1));
                let nested = (!target.baked
                    && ensembles.contains(target.target.as_str())
                    && !objects.may_include(&target.target)
                    && !defined_here(result, &target.target))
                .then(|| target.target.clone());
                settled.push((sub.to_owned(), word, target, argc));
                let Some(next) = nested else { break };
                ensemble = next;
            }
        }
        for (sub, word, target, argc) in settled {
            self.push_ensemble_dispatch_reference(sub, word, &target, argc);
        }
    }

    /// Publish the calls that nothing in this document explains and that an
    /// ensemble of another document may dispatch. Runs after
    /// [`Self::finalise_invocation_resolutions`] has built the candidates.
    pub(super) fn publish_open_ensemble_dispatches(&mut self) {
        let _ = self.builtin_command_names();
        let Some(builtins) = self.builtin_names.as_ref() else {
            return;
        };
        let result = &self.result;
        let objects = ObjectCommands::of(result);
        let settled: HashSet<u32> = result
            .command_invocations
            .iter()
            .filter(|inv| inv.ensemble_dispatch.is_some())
            .map(|inv| inv.range.start())
            .collect();
        let mut open: Vec<OpenEnsembleDispatch> = result
            .command_invocations
            .iter()
            .filter_map(|inv| {
                let (word, sub) = self.subcommand_text(inv)?;
                let known = settled.contains(&word.start())
                    || inv.resolution_candidates.iter().any(|c| {
                        defined_here(result, c)
                            || objects.may_include(c)
                            || builtins.contains(c.trim_start_matches("::"))
                            || crate::naming::is_dynamic_word(c)
                    });
                (!known).then(|| OpenEnsembleDispatch {
                    subcommand: sub.to_owned(),
                    range: word,
                    heads: inv.resolution_candidates.clone(),
                })
            })
            .collect();
        open.sort_by_key(|o| (o.range.start(), o.range.end()));
        self.result.open_ensemble_dispatches = open;
    }

    /// Where each argument of `inv` is written, `None` for a computed one, up
    /// to the first `{*}` word.
    fn call_words(&self, inv: &SignatureCommandInvocation) -> Vec<Option<Span>> {
        let start = inv.range.start();
        let Some(text) = inv
            .command_end
            .and_then(|end| self.source.get(start as usize..end as usize))
        else {
            return inv.subcommand_word.into_iter().map(Some).collect();
        };
        let commands = segment_commands_with_offset_and_config(text, start, self.lexer_config());
        let Some(command) = commands.first() else {
            return Vec::new();
        };
        let expanded =
            |at: usize| command.expand_word.as_ref().and_then(|e| e.get(at)) == Some(&true);
        (1..command.argv.len())
            .take_while(|&at| !expanded(at))
            .map(|at| {
                let word = command.texts.get(at).filter(|text| !text.is_empty())?;
                let span = super::diagnostics::subcommand_content_span(command.argv[at]);
                let written = self
                    .source
                    .get(span.start() as usize..span.end() as usize)?;
                (written == word && !crate::naming::is_dynamic_word(word)).then_some(span)
            })
            .collect()
    }

    /// The span and text of the word `inv` would hand an ensemble as its
    /// subcommand.
    fn subcommand_text(&self, inv: &SignatureCommandInvocation) -> Option<(Span, &str)> {
        let word = inv.subcommand_word?;
        let text = self
            .source
            .get(word.start() as usize..word.end() as usize)?;
        Some((word, text))
    }

    /// Record each literal `namespace export` word of an export-derived
    /// ensemble as a reference to the proc it names.
    fn record_export_words(&mut self) {
        let result = &self.result;
        let exporting: HashSet<&str> = result
            .ensembles
            .iter()
            .filter_map(|r| match &r.table {
                EnsembleTable::Exports(ns) => Some(ns.as_str()),
                EnsembleTable::Explicit(_) => None,
            })
            .collect();
        let words: Vec<(String, Span, String)> = result
            .namespace_exports
            .iter()
            .filter(|e| {
                !e.clears
                    && exporting.contains(e.ns.as_str())
                    && namespace_exports::names_one_command(&e.pattern)
            })
            .filter_map(|e| {
                let target = format!("{}::{}", e.ns.trim_end_matches(':'), e.pattern);
                result
                    .all_procs
                    .contains_key(&target)
                    .then(|| (e.pattern.clone(), e.range, target))
            })
            .collect();
        for (pattern, span, target) in words {
            self.push_command_reference(pattern, span, target, None);
        }
    }
}
