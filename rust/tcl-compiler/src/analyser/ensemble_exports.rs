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

//! Subcommands of an ensemble created **without** `-map` or `-subcommands`.
//!
//! Such an ensemble dispatches to its namespace's *exported* commands, and
//! the set is computed when the ensemble is called, not when it is created
//! (`tclEnsemble.c`, `BuildEnsembleConfig`).  tclsh 8.6.18 / 9.0.4, identical:
//!
//! ```tcl
//! namespace eval tool { namespace export *; namespace ensemble create }
//! proc ::tool::work {args} { return w }
//! tool work            ;# w — the proc was defined after the ensemble
//! tool wo              ;# w — a unique prefix
//! proc ::tool::hidden {} {}; namespace eval tool { namespace export -clear work }
//! tool hidden          ;# unknown or ambiguous subcommand "hidden": must be work
//! ```
//!
//! The walk follows that rule in source order: the subcommand table filed in
//! [`super::types::AnalysisResult::ensemble_subcommand_targets`] is re-derived
//! whenever the ensemble is created, its namespace exports a pattern, or the
//! namespace gains a proc.  A call site therefore sees exactly the exports
//! and procs written before it — the same visibility every other
//! `<ensemble> <sub>` dispatch already has.  Unexported procs never enter the
//! table, so they are never reached.
//!
//! A **literal** export pattern (`namespace export work`, no glob
//! metacharacters) that admits a proc into such a table is that proc's name
//! written as data — the `-subcommands {work}` entry's counterpart — so it is
//! recorded as a reference too.  Without it, renaming `work` rewrites
//! `tool work` but leaves `namespace export work`, and the renamed call fails
//! with `unknown or ambiguous subcommand`.  A glob pattern (`*`) names no
//! proc and stays untouched.

use tcl_lexer::Span;

use crate::signature_scan::types::EnsembleSubcommandProvenance;

use super::Analyser;
use super::types::EnsembleSubcommandTarget;

/// `(tail, qualified name)` of each exported proc, and `(pattern, span)` of
/// each literal export pattern in force — see [`Analyser::exported_procs`].
type ExportedProcs = (Vec<(String, String)>, Vec<(String, Span)>);

impl Analyser {
    /// Decide, once a `namespace ensemble create|configure` has been read,
    /// whether `key`'s subcommands come from `ns`'s exports: an explicit
    /// `-map` / `-subcommands` replaces them, and otherwise a `create`
    /// (`created_at` is its offset) starts deriving them.
    pub(super) fn settle_export_ensemble(
        &mut self,
        ns: &str,
        key: &str,
        explicit_table: bool,
        created_at: Option<u32>,
    ) {
        if explicit_table {
            self.unregister_export_ensemble(key);
        } else if let Some(offset) = created_at {
            self.register_export_ensemble(ns, key, offset);
        }
    }

    /// Track an ensemble created in `ns` under `key` whose subcommands are
    /// the namespace's exports, and file its current table.
    fn register_export_ensemble(&mut self, ns: &str, key: &str, offset: u32) {
        let entry = (ns.to_owned(), key.to_owned());
        if !self.export_ensembles.contains(&entry) {
            self.export_ensembles.push(entry);
        }
        self.ensemble_record_offsets
            .entry(key.to_owned())
            .or_insert(offset);
        self.refresh_export_ensembles(ns);
    }

    /// Stop deriving `key`'s subcommands from exports: a `-map` or
    /// `-subcommands` configuration replaces the export-derived table.
    fn unregister_export_ensemble(&mut self, key: &str) {
        self.export_ensembles.retain(|(_, k)| k != key);
        if let Some(subs) = self.result.ensemble_subcommand_targets.get_mut(key) {
            subs.retain(|_, t| t.provenance != EnsembleSubcommandProvenance::Exports);
        }
    }

    /// Re-derive the subcommand table of every export-derived ensemble of
    /// `ns` from the procs and export patterns recorded so far.
    pub(super) fn refresh_export_ensembles(&mut self, ns: &str) {
        let keys: Vec<String> = self
            .export_ensembles
            .iter()
            .filter(|(n, _)| n == ns)
            .map(|(_, k)| k.clone())
            .collect();
        if keys.is_empty() {
            return;
        }
        let (exported, literal_exports) = self.exported_procs(ns);
        for (pattern, span) in literal_exports {
            if let Some((_, target)) = exported.iter().find(|(tail, _)| *tail == pattern)
                && self.export_word_references.insert(span.start())
            {
                let target = target.clone();
                self.push_command_reference(pattern, span, target, None);
            }
        }
        for key in keys {
            let subs = self
                .result
                .ensemble_subcommand_targets
                .entry(key)
                .or_default();
            subs.retain(|_, t| t.provenance != EnsembleSubcommandProvenance::Exports);
            for (tail, target) in &exported {
                subs.entry(tail.clone())
                    .or_insert_with(|| EnsembleSubcommandTarget {
                        target: target.clone(),
                        provenance: EnsembleSubcommandProvenance::Exports,
                    });
            }
        }
    }

    /// `(tail, qualified name)` of every proc directly in `ns` that one of
    /// the namespace's export patterns in force matches, and the
    /// `(pattern, span)` of each of those patterns that is a literal name.
    /// A `-clear` revokes every earlier pattern of the namespace.
    fn exported_procs(&self, ns: &str) -> ExportedProcs {
        let mut in_force: Vec<(&str, Span)> = Vec::new();
        for export in self.result.namespace_exports.iter().filter(|e| e.ns == ns) {
            if export.clears {
                in_force.clear();
            } else {
                in_force.push((&export.pattern, export.range));
            }
        }
        if in_force.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let literals: Vec<(String, Span)> = in_force
            .iter()
            .filter(|(p, _)| !p.contains(['*', '?', '[', ']', '\\']))
            .map(|(p, span)| ((*p).to_owned(), *span))
            .collect();
        let patterns: Vec<&str> = in_force.iter().map(|(p, _)| *p).collect();
        let prefix = format!("{}::", ns.trim_end_matches(':'));
        let mut out: Vec<(String, String)> = self
            .result
            .all_procs
            .keys()
            .filter_map(|q| {
                let tail = q.strip_prefix(&prefix)?;
                (!tail.is_empty()
                    && !tail.contains("::")
                    && patterns
                        .iter()
                        .any(|p| tcl_syntax::glob::string_match(p, tail)))
                .then(|| (tail.to_owned(), q.clone()))
            })
            .collect();
        out.sort();
        (out, literals)
    }
}
