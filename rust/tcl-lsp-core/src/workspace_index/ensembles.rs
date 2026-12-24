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

//! Ensemble calls that another document's ensemble dispatches.
//!
//! The analyser settles every call whose ensemble is in the same document.
//! What is left is asked here, against the ensembles, exports and procs of
//! the whole workspace and by the same [`DispatchTable`]:
//!
//! ```tcl
//! # a.tcl
//! namespace eval tool {
//!     proc work {} { return w }
//!     namespace export wo*
//!     namespace ensemble create
//! }
//! # b.tcl
//! puts [tool work]    ;# runs ::tool::work once a.tcl is loaded
//! ```

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::analyser::ensemble_dispatch::{DispatchTable, ObjectCommands};
use tcl_compiler::analyser::namespace_exports::{self, ExportSet, ExportTimeline};
use tcl_compiler::analyser::types::{EnsembleSubcommandTarget, EnsembleTable};
use tcl_compiler::signature_scan::types::EnsembleSubcommandProvenance;
use tcl_lexer::Span;

use super::{
    CallSite, DocumentRecords, WorkspaceIndex, WorkspaceInvocation, WorkspaceNamespaceExport,
    export_events,
};
use crate::source_graph::{RunOrder, RunPoint};

/// One `namespace ensemble create|configure` recorded in the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceEnsemble {
    /// Document the command is in.
    pub uri: String,
    /// The ensemble's qualified command name.
    pub ensemble: String,
    /// Byte offset of the command within [`Self::uri`].
    pub at: u32,
    /// Span of the innermost proc or class body containing it.
    pub enclosing_body: Option<Span>,
    /// Where its subcommands come from.
    pub table: EnsembleTable,
    /// Its document sets `-prefixes 0` on it.
    pub prefixless: bool,
    /// How many words it takes before its subcommand, when that is known.
    pub parameters: Option<u32>,
}

/// One object command a document creates, spelled as [`ObjectCommands`] keeps
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceObjectCommand {
    /// Document that creates it.
    pub uri: String,
    /// Its name.
    pub name: String,
}

/// An ensemble call that a rename would break: see
/// [`WorkspaceIndex::export_rename_break`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportRenameBreak {
    /// Document the call is in.
    pub uri: String,
    /// The `namespace export` pattern that stops matching.
    pub pattern: String,
}

/// The workspace load order as one call sees it.
///
/// Where no `source` or `package require` orders two documents, the call can
/// only work once the other document has loaded, so what that document does at
/// load level counts as done. The same goes for a call in a body whose document
/// is sourced before the statement: the body may run at any time after that.
struct AtCall<'a> {
    order: &'a RunOrder,
    call: RunPoint<'a>,
}

impl<'a> ExportTimeline<RunPoint<'a>> for AtCall<'a> {
    fn has_run(&self, event: RunPoint<'a>, query: RunPoint<'a>) -> Option<bool> {
        let runs_later = event.uri != query.uri
            && event.enclosing_body.is_none()
            && query.enclosing_body.is_some();
        self.order
            .has_run(event, query)
            .filter(|&ran| ran || !runs_later)
    }

    fn surely_ran(&self, event: RunPoint<'a>, query: RunPoint<'a>) -> bool {
        self.order.surely_ran(event, query)
            || (query == self.call
                && event.enclosing_body.is_none()
                && self.has_run(event, query).is_none())
    }
}

/// The workspace's ensembles and what their namespaces export, grouped once
/// for many calls.
pub(super) struct EnsembleIndex<'a> {
    ensembles: HashMap<&'a str, Vec<&'a WorkspaceEnsemble>>,
    exports: HashMap<&'a str, Vec<&'a WorkspaceNamespaceExport>>,
    /// `(tail, qualified name)` of each proc and ensemble, by namespace.
    procs: HashMap<&'a str, Vec<(&'a str, &'a str)>>,
    order: Arc<RunOrder>,
    named: Arc<HashSet<String>>,
    objects: ObjectCommands<'a>,
    /// By document, the first argument of each call of a command nothing in
    /// the workspace defines: `sqlite3 db x` makes a command `db`.
    handles: HashSet<(&'a str, &'a str)>,
}

impl<'a> EnsembleIndex<'a> {
    pub(super) fn build(index: &'a WorkspaceIndex) -> Self {
        let mut out = Self {
            ensembles: HashMap::new(),
            exports: HashMap::new(),
            procs: HashMap::new(),
            order: index.run_order(),
            named: index.defined_command_names(true),
            objects: index
                .docs
                .iter()
                .flat_map(|doc| &doc.object_commands)
                .map(|object| object.name.as_str())
                .collect(),
            handles: HashSet::new(),
        };
        for row in index.ensembles() {
            out.ensembles
                .entry(key(&row.ensemble))
                .or_default()
                .push(row);
            if let EnsembleTable::Exports(ns) = &row.table {
                out.exports.entry(key(ns)).or_default();
            }
        }
        if out.ensembles.is_empty() {
            return out;
        }
        out.handles =
            index
                .invocations()
                .filter(|inv| {
                    !inv.dispatch_heads.is_empty()
                        && !inv.dispatch_heads.iter().map(|head| key(head)).any(|head| {
                            out.named.contains(head) || out.ensembles.contains_key(head)
                        })
                })
                .map(|inv| (inv.uri.as_str(), inv.name.as_str()))
                .collect();
        if out.exports.is_empty() {
            return out;
        }
        for row in index.namespace_exports() {
            if let Some(rows) = out.exports.get_mut(key(&row.ns)) {
                rows.push(row);
            }
        }
        let commands = index
            .live_procs()
            .map(|p| p.qualified_name.as_str())
            .chain(index.ensembles().map(|row| row.ensemble.as_str()));
        for qualified in commands {
            let name = key(qualified);
            let (ns, tail) = name.rsplit_once("::").unwrap_or(("", name));
            if out.exports.contains_key(ns) {
                out.procs.entry(ns).or_default().push((tail, qualified));
            }
        }
        out
    }

    /// The patterns `ns` may export at `call`, each with whether it surely
    /// does.
    fn patterns_at(&self, ns: &str, call: RunPoint<'_>) -> Vec<(&'a str, bool)> {
        let rows = self.exports.get(key(ns)).map_or(&[][..], Vec::as_slice);
        let timeline = AtCall {
            order: &self.order,
            call,
        };
        namespace_exports::in_force_surely(export_events(rows.iter().copied()), &timeline, call)
    }

    /// The command the call `sub` runs, given every name its head could mean.
    pub(super) fn dispatch(
        &self,
        heads: &[String],
        sub: &str,
        call: CallSite<'_>,
    ) -> Option<EnsembleSubcommandTarget> {
        let records = heads
            .iter()
            .find_map(|head| {
                if self.objects.may_include(head) || self.handles.contains(&(call.uri, key(head))) {
                    return Some(None);
                }
                let head = key(head);
                self.ensembles
                    .get(head)
                    .map(Some)
                    .or_else(|| self.named.contains(head).then_some(None))
            })
            .flatten()?;
        // The subcommand is then not the word this call was recorded with.
        if records.iter().any(|r| r.parameters != Some(0)) {
            return None;
        }
        let call = call.point();
        let timeline = AtCall {
            order: &self.order,
            call,
        };
        let table = DispatchTable::at(
            records.iter().map(|r| {
                let at = RunPoint {
                    uri: &r.uri,
                    at: r.at,
                    enclosing_body: r.enclosing_body,
                };
                (&r.table, at)
            }),
            &timeline,
            call,
        );
        let exported: Vec<(&str, &str)> = table.exports_of.map_or_else(Vec::new, |ns| {
            let patterns: ExportSet<'_> = self
                .patterns_at(ns, call)
                .into_iter()
                .map(|(pattern, _)| pattern)
                .collect();
            self.procs
                .get(key(ns))
                .into_iter()
                .flatten()
                .copied()
                .filter(|&(tail, _)| patterns.admits(tail))
                .collect()
        });
        table.resolve(sub, !records.iter().any(|r| r.prefixless), &exported)
    }

    /// The command `inv` runs when it is a call another document's ensemble
    /// may dispatch.
    pub(super) fn settle(&self, inv: &WorkspaceInvocation) -> Option<EnsembleSubcommandTarget> {
        self.dispatch(
            &inv.dispatch_heads,
            &inv.name,
            CallSite {
                uri: &inv.uri,
                at: inv.range.start(),
                enclosing_body: inv.enclosing_body,
            },
        )
    }
}

fn key(name: &str) -> &str {
    name.trim_start_matches("::")
}

impl DocumentRecords {
    pub(super) fn index_ensembles(&mut self, uri: &str, analysis: &AnalysisResult) {
        for record in &analysis.ensembles {
            self.ensembles.push(WorkspaceEnsemble {
                uri: uri.to_owned(),
                ensemble: record.ensemble.clone(),
                at: record.at,
                enclosing_body: analysis.innermost_definition_body_span(record.at),
                table: record.table.clone(),
                prefixless: analysis.ensemble_refuses_prefixes(&record.ensemble),
                parameters: analysis.parameters_of_ensemble(&record.ensemble),
            });
        }
        let mut objects: Vec<&str> = ObjectCommands::of(analysis).iter().collect();
        objects.sort_unstable();
        self.object_commands
            .extend(objects.into_iter().map(|name| WorkspaceObjectCommand {
                uri: uri.to_owned(),
                name: name.to_owned(),
            }));
        let sites: Vec<u32> = analysis
            .open_ensemble_dispatches
            .iter()
            .map(|open| open.range.start())
            .collect();
        let bodies = WorkspaceIndex::enclosing_body_spans(analysis, &sites);
        for (open, enclosing_body) in analysis.open_ensemble_dispatches.iter().zip(bodies) {
            self.invocations.push(WorkspaceInvocation {
                uri: uri.to_owned(),
                name: open.subcommand.clone(),
                resolution_candidates: Vec::new(),
                resolved_user_definition: None,
                range: open.range,
                indirect: false,
                rename_safe: true,
                ensemble_dispatch: None,
                dispatch_heads: open.heads.clone(),
                enclosing_body,
            });
        }
    }
}

impl WorkspaceIndex {
    fn ensembles(&self) -> impl Iterator<Item = &WorkspaceEnsemble> {
        self.docs.iter().flat_map(|doc| doc.ensembles.iter())
    }

    /// The qualified command a workspace ensemble runs for the subcommand
    /// `sub` at `call`, given every name the call's head could mean in Tcl's
    /// order.
    #[must_use]
    pub fn resolve_ensemble_dispatch(
        &self,
        heads: &[String],
        sub: &str,
        call: CallSite<'_>,
    ) -> Option<String> {
        EnsembleIndex::build(self)
            .dispatch(heads, sub, call)
            .map(|entry| entry.target)
    }

    /// The calls that `analysis`, the current text of `uri`, makes through an
    /// ensemble of another document, each with the command the ensemble names.
    /// The provider of one document cannot settle these.
    #[must_use]
    pub fn own_ensemble_calls(
        &self,
        uri: &str,
        analysis: &AnalysisResult,
    ) -> Vec<(Span, EnsembleSubcommandTarget)> {
        if analysis.open_ensemble_dispatches.is_empty() || self.ensembles().next().is_none() {
            return Vec::new();
        }
        let index = EnsembleIndex::build(self);
        analysis
            .open_ensemble_dispatches
            .iter()
            .filter_map(|open| {
                let at = open.range.start();
                let call = CallSite {
                    uri,
                    at,
                    enclosing_body: analysis.innermost_definition_body_span(at),
                };
                let mut entry = index.dispatch(&open.heads, &open.subcommand, call)?;
                entry.target = format!("::{}", key(&entry.target));
                Some((open.range, entry))
            })
            .collect()
    }

    /// The first ensemble call of the command `qualified` that no export
    /// pattern would still reach once it is renamed to `new_name`: the
    /// workspace twin of the rule a rename applies to its own document.
    #[must_use]
    pub fn export_rename_break(
        &self,
        qualified: &str,
        new_name: &str,
    ) -> Option<ExportRenameBreak> {
        let index = EnsembleIndex::build(self);
        let (ns, old_tail) = key(qualified)
            .rsplit_once("::")
            .unwrap_or(("", key(qualified)));
        if !index.exports.contains_key(ns) {
            return None;
        }
        let new_tail = new_name.rsplit("::").next().unwrap_or(new_name);
        self.invocations_of(qualified, "")
            .into_iter()
            .filter(|inv| {
                let provenance = if inv.dispatch_heads.is_empty() {
                    inv.ensemble_dispatch
                } else {
                    index.settle(inv).map(|entry| entry.provenance)
                };
                provenance == Some(EnsembleSubcommandProvenance::Exports)
            })
            .find_map(|inv| {
                let call = RunPoint {
                    uri: &inv.uri,
                    at: inv.range.start(),
                    enclosing_body: inv.enclosing_body,
                };
                let in_force = index.patterns_at(ns, call);
                namespace_exports::pattern_lost_by_rename(&in_force, old_tail, new_tail).map(
                    |pattern| ExportRenameBreak {
                        uri: inv.uri.clone(),
                        pattern: pattern.to_owned(),
                    },
                )
            })
    }

    /// A document whose calls reach the command `qualified` through an
    /// ensemble in a way only the document that creates the ensemble can
    /// follow: the ensemble takes `-parameters`, or it is itself a subcommand
    /// of another one.
    #[must_use]
    pub fn unfollowed_ensemble_call(&self, qualified: &str) -> Option<&str> {
        let (ns, _) = holder_and_tail(qualified);
        let renamed = key(qualified);
        let mut dispatching = self
            .ensembles()
            .filter(|row| match &row.table {
                EnsembleTable::Exports(from) => key(from) == ns,
                EnsembleTable::Explicit(entries) => entries.iter().any(|(_, entry)| {
                    entry.provenance == EnsembleSubcommandProvenance::Subcommands
                        && key(&entry.target) == renamed
                }),
            })
            .peekable();
        dispatching.peek()?;
        let index = EnsembleIndex::build(self);
        dispatching.find_map(|row| {
            let name = key(&row.ensemble);
            self.invocations()
                .filter(|inv| row.parameters.is_none() || inv.uri != row.uri)
                .find(|inv| {
                    if inv.dispatch_heads.is_empty() {
                        row.parameters != Some(0)
                            && inv.resolution_candidates.iter().any(|c| key(c) == name)
                    } else {
                        index
                            .settle(inv)
                            .is_some_and(|entry| key(&entry.target) == name)
                    }
                })
                .map(|inv| inv.uri.as_str())
        })
    }

    /// Whether some ensemble takes its subcommands from what the namespace of
    /// `qualified` exports.
    #[must_use]
    pub fn is_in_an_exporting_ensemble_namespace(&self, qualified: &str) -> bool {
        let (ns, _) = holder_and_tail(qualified);
        self.ensembles()
            .any(|row| matches!(&row.table, EnsembleTable::Exports(n) if key(n) == ns))
    }

    /// The literal `namespace export` words that put the command `qualified`
    /// in an ensemble. A rename has to rewrite them, or the ensemble loses the
    /// command.
    #[must_use]
    pub fn ensemble_export_words(&self, qualified: &str) -> Vec<(&str, Span)> {
        if !self.is_in_an_exporting_ensemble_namespace(qualified) {
            return Vec::new();
        }
        let (ns, tail) = holder_and_tail(qualified);
        self.namespace_exports()
            .filter(|row| {
                !row.clears
                    && key(&row.ns) == ns
                    && row.pattern == tail
                    && namespace_exports::names_one_command(&row.pattern)
            })
            .map(|row| (row.uri.as_str(), row.range))
            .collect()
    }
}

/// The namespace of `qualified` and its last name, neither with a leading `::`.
fn holder_and_tail(qualified: &str) -> (&str, &str) {
    key(qualified)
        .rsplit_once("::")
        .unwrap_or(("", key(qualified)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    const TOOL: &str = "namespace eval tool {\n    proc work {} { return w }\n    namespace export wo*\n    namespace ensemble create\n}\n";

    fn index(docs: &[(&str, &str)]) -> WorkspaceIndex {
        let mut index = WorkspaceIndex::new();
        for &(uri, source) in docs {
            index.add_document(uri, &Analyser::new().analyse(source, "tcl9.0"));
        }
        index
    }

    /// The documents that call `::tool::work`, for rename and for references.
    fn callers(index: &WorkspaceIndex) -> (Vec<&str>, Vec<&str>) {
        let uris = |calls: Vec<&'_ WorkspaceInvocation>| -> Vec<String> {
            calls.into_iter().map(|i| i.uri.clone()).collect()
        };
        let direct = uris(index.invocations_of("::tool::work", "a"));
        let linked = uris(index.linked_invocations_of("::tool::work", "a"));
        let known = |found: Vec<String>| {
            ["b", "c"]
                .into_iter()
                .filter(|uri| found.iter().any(|f| f == uri))
                .collect()
        };
        (known(direct), known(linked))
    }

    #[test]
    fn a_call_in_another_document_runs_the_exported_proc() {
        let index = index(&[("a", TOOL), ("b", "puts [tool work]\n")]);
        assert_eq!(callers(&index), (vec!["b"], vec!["b"]));
    }

    /// A `-map` key is not the proc's name, so rename must not see the call.
    #[test]
    fn a_mapped_call_is_a_reference_but_not_a_rename_site() {
        let map = "namespace eval tool {\n    proc work {} {}\n    namespace ensemble create -map {work ::tool::work}\n}\n";
        let index = index(&[("a", map), ("b", "tool work\n")]);
        assert_eq!(callers(&index), (vec![], vec!["b"]));
    }

    /// The proc, the export, the ensemble and the call may each be in a
    /// different document.
    #[test]
    fn the_parts_of_an_ensemble_may_be_spread_over_documents() {
        let index = index(&[
            ("a", "namespace eval tool { proc work {} {} }\n"),
            ("b", "proc main {} { tool work }\n"),
            ("c", "namespace eval tool { namespace export work }\n"),
            ("d", "namespace eval tool { namespace ensemble create }\n"),
        ]);
        assert_eq!(callers(&index), (vec!["b"], vec!["b"]));
        let words: Vec<&str> = index
            .ensemble_export_words("::tool::work")
            .into_iter()
            .map(|(uri, _)| uri)
            .collect();
        assert_eq!(words, ["c"]);
        assert_eq!(index.export_rename_break("::tool::work", "job"), None);
    }

    #[test]
    fn a_nearer_command_of_the_same_name_is_not_the_ensemble() {
        let index = index(&[
            ("a", TOOL),
            ("b", "namespace eval app { proc main {} { tool work } }\n"),
            ("c", "proc ::app::tool {x} {}\n"),
        ]);
        assert_eq!(callers(&index), (vec![], vec![]));
    }

    /// What is exported is all an export-derived ensemble has, and
    /// `-prefixes 0` turns abbreviations off.
    #[test]
    fn calls_the_ensemble_refuses_are_not_references() {
        let hidden = "namespace eval tool {\n    proc work {} {}\n    namespace export other\n    namespace ensemble create\n}\n";
        assert_eq!(
            callers(&index(&[("a", hidden), ("b", "tool work\n")])),
            (vec![], vec![])
        );
        let short = ("b", "tool wo\n");
        assert_eq!(
            callers(&index(&[("a", TOOL), short])),
            (vec!["b"], vec!["b"])
        );
        let strict = TOOL.replace("create", "create -prefixes 0");
        assert_eq!(callers(&index(&[("a", &strict), short])), (vec![], vec![]));
    }

    /// An export or `-clear` in a proc nothing calls is only possible, and
    /// one at load level is certain (tclsh 8.5.19 to 9.1.0).
    #[test]
    fn a_clear_in_another_document_revokes_only_at_load_level() {
        let call = ("b", "tool work\n");
        let maybe = "proc reset {} { namespace eval tool { namespace export -clear } }\n";
        assert_eq!(
            callers(&index(&[("a", TOOL), call, ("c", maybe)])),
            (vec!["b"], vec!["b"])
        );
        let cleared = format!("{TOOL}namespace eval tool {{ namespace export -clear }}\n");
        assert_eq!(callers(&index(&[("a", &cleared), call])), (vec![], vec![]));
    }

    #[test]
    fn a_rename_that_leaves_the_export_pattern_is_found() {
        let docs = [("a", TOOL), ("b", "tool work\n")];
        let lost = index(&docs).export_rename_break("::tool::work", "job");
        assert_eq!(
            lost,
            Some(ExportRenameBreak {
                uri: "b".to_owned(),
                pattern: "wo*".to_owned(),
            })
        );
        assert_eq!(
            index(&docs).export_rename_break("::tool::work", "worker"),
            None
        );
        // A widening export in a proc nothing calls proves nothing.
        let widen = "proc widen {} { namespace eval tool { namespace export * } }\n";
        let widened = index(&[docs[0], docs[1], ("c", widen)]);
        assert!(widened.export_rename_break("::tool::work", "job").is_some());
        // Without a call there is nothing to break.
        assert_eq!(
            index(&docs[..1]).export_rename_break("::tool::work", "job"),
            None
        );
    }

    #[test]
    fn a_changed_ensemble_re_settles_the_other_documents() {
        let mut index = index(&[("a", TOOL), ("b", "tool work\n")]);
        assert_eq!(callers(&index).0, ["b"]);
        let plain = TOOL.replace("    namespace ensemble create\n", "");
        index.replace_document("a", &Analyser::new().analyse(&plain, "tcl9.0"));
        assert!(callers(&index).0.is_empty());
        index.replace_document("a", &Analyser::new().analyse(TOOL, "tcl9.0"));
        assert_eq!(callers(&index).0, ["b"]);
    }
}
