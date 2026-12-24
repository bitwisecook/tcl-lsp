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

//! Subcommands of an ensemble created without `-map` or `-subcommands`.
//!
//! Such an ensemble dispatches to its namespace's exported commands, computed
//! when it is called (`tclEnsemble.c`, `BuildEnsembleConfig`). tclsh 8.6.18
//! and 9.0.4 agree:
//!
//! ```tcl
//! namespace eval tool { namespace export *; namespace ensemble create }
//! proc ::tool::work {args} { return w }
//! tool work            ;# w: the proc was defined after the ensemble
//! proc ::tool::hidden {} {}; namespace eval tool { namespace export -clear work }
//! tool hidden          ;# unknown or ambiguous subcommand "hidden": must be work
//! ```
//!
//! The table is derived again whenever the ensemble is created, or its
//! namespace gains an export pattern or a proc, so a call sees what was
//! written before it.
//!
//! A pattern without glob characters names one command, so it is recorded as a
//! reference: leaving `namespace export work` behind when `work` is renamed
//! breaks `tool work`. A glob names no command.

use tcl_binding::signature_scan::types::EnsembleSubcommandProvenance;
use tcl_lexer::Span;
use tcl_model::declaration_records::SignatureNamespaceExport;
use tcl_syntax::glob;

use super::indirection::{in_effect_within, surely_in_effect_within};
use super::state::Analyser;
use super::types::{AnalysisResult, EnsembleSubcommandTarget};

/// The patterns left after every recorded `namespace export` of `ns` ran.
fn recorded_exports<'r>(
    records: &'r [SignatureNamespaceExport],
    ns: &str,
) -> Vec<&'r SignatureNamespaceExport> {
    let mut patterns = Vec::new();
    for record in records.iter().filter(|record| record.ns == ns) {
        if record.clears {
            patterns.clear();
        } else {
            patterns.push(record);
        }
    }
    patterns
}

/// Every export pattern of `ns` that may be in force at `at`, with whether it
/// surely is.
///
/// The whole file loads before a proc body runs, and an export or `-clear` in
/// another body may never run. So it can make a pattern possible, but not sure.
#[must_use]
pub fn exports_in_force_at<'r>(
    result: &'r AnalysisResult,
    ns: &str,
    at: u32,
) -> Vec<(&'r str, bool)> {
    let body = |at| result.innermost_definition_body_span(at);
    let surely = |event, query| surely_in_effect_within(event, body(event), query, body(query));
    let visible: Vec<_> = result
        .namespace_exports
        .iter()
        .filter(|record| record.ns == ns && in_effect_within(record.range.start(), at, body(at)))
        .collect();
    let clears: Vec<u32> = visible
        .iter()
        .filter(|record| record.clears)
        .map(|record| record.range.start())
        .collect();
    visible
        .into_iter()
        .filter(|record| !record.clears)
        .map(|record| (record, record.range.start()))
        .filter(|&(_, pattern)| {
            !clears
                .iter()
                .any(|&clear| surely(clear, at) && surely(pattern, clear))
        })
        .map(|(record, pattern)| {
            let sure = surely(pattern, at) && clears.iter().all(|&clear| surely(clear, pattern));
            (record.pattern.as_str(), sure)
        })
        .collect()
}

impl Analyser {
    /// Once a `namespace ensemble create|configure` has been read: an explicit
    /// `-map` or `-subcommands` replaces the export table of `key`, and
    /// otherwise a `create` at `created_at` starts one.
    pub(super) fn settle_export_ensemble(
        &mut self,
        ns: &str,
        key: &str,
        explicit_table: bool,
        created_at: Option<u32>,
    ) {
        if explicit_table {
            self.export_ensembles.retain(|(_, known)| known != key);
            if let Some(subs) = self.result.ensemble_subcommand_targets.get_mut(key) {
                subs.retain(|_, sub| sub.provenance != EnsembleSubcommandProvenance::Exports);
            }
        } else if let Some(offset) = created_at {
            let entry = (ns.to_owned(), key.to_owned());
            if !self.export_ensembles.contains(&entry) {
                self.export_ensembles.push(entry);
            }
            self.ensemble_record_offsets
                .entry(key.to_owned())
                .or_insert(offset);
            self.refresh_export_ensembles(ns);
        }
    }

    /// Derive the table of every export ensemble of `ns` again.
    pub(super) fn refresh_export_ensembles(&mut self, ns: &str) {
        let keys: Vec<String> = self
            .export_ensembles
            .iter()
            .filter(|(known, _)| known == ns)
            .map(|(_, key)| key.clone())
            .collect();
        if keys.is_empty() {
            return;
        }
        let in_force = recorded_exports(&self.result.namespace_exports, ns);
        let mut exported: Vec<(String, String)> = self
            .result
            .all_procs
            .keys()
            .filter_map(|name| {
                let (holder, tail) = name
                    .starts_with(ns)
                    .then(|| tcl_syntax::naming::key_holder_and_tail(name))?;
                (holder == ns
                    && !tail.is_empty()
                    && in_force
                        .iter()
                        .any(|export| glob::string_match(&export.pattern, tail)))
                .then(|| (tail.to_owned(), name.clone()))
            })
            .collect();
        exported.sort();
        let named: Vec<(String, Span, String)> = in_force
            .iter()
            .filter(|export| glob::is_literal(&export.pattern))
            .filter_map(|export| {
                let (_, target) = exported.iter().find(|(tail, _)| *tail == export.pattern)?;
                Some((export.pattern.clone(), export.range, target.clone()))
            })
            .collect();
        for (word, span, target) in named {
            if self.export_word_references.insert(span.start()) {
                self.push_command_reference(word, span, target, None);
            }
        }
        for key in keys {
            let subs = self
                .result
                .ensemble_subcommand_targets
                .entry(key)
                .or_default();
            subs.retain(|_, sub| sub.provenance != EnsembleSubcommandProvenance::Exports);
            for (tail, target) in &exported {
                subs.entry(tail.clone())
                    .or_insert_with(|| EnsembleSubcommandTarget {
                        target: target.clone(),
                        provenance: EnsembleSubcommandProvenance::Exports,
                    });
            }
        }
    }
}
