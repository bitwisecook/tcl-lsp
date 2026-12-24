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

//! Command rename where the proved plan ran out of coverage.
//!
//! The proved plan (`original_commands`) refuses when one call anywhere in the
//! workspace cannot be followed. This one edits what Find All References lists
//! for the cursor, and refuses instead when a word that could name the same
//! command is missing from that list, or when the new name is already in use.

use std::collections::{BTreeMap, BTreeSet};

use tcl_binding::signature_scan::types::EnsembleSubcommandProvenance;
use tcl_diagnostics::analyser::ensemble_exports::exports_in_force_at;
use tcl_syntax::glob;
use tcl_syntax::naming::{ends_with_separator, key_holder_and_tail, key_tail, unroot_rooted_key};

use super::{
    AnalysisResult, Backend, CommandRegistry, DocumentSourceResult, DocumentState, HashMap,
    OriginalDocumentSnapshot, Position, PrepareRenameResponse, TextEdit, Uri, WorkspaceEdit,
    WorkspaceSourcePlanToken, core_rename, core_rename_safety, jsonrpc, lift_lsp_range,
    line_col_to_byte_offset, rename_refusal_error,
};

/// Codes with which the proved plan says it could not see enough of the
/// program, as opposed to having found the edit wrong.
const COVERAGE_REFUSALS: [&str; 2] = [
    "incomplete-original-command-coverage",
    "unknown-completed-command-world",
];

pub(super) fn refusal_code(refusal: &jsonrpc::Error) -> Option<&str> {
    refusal.data.as_ref()?.get("code")?.as_str()
}

pub(super) fn refused_for_coverage(refusal: &jsonrpc::Error) -> bool {
    refusal_code(refusal).is_some_and(|code| COVERAGE_REFUSALS.contains(&code))
}

/// The words of one command, per document, each as its simple-name span.
struct CommandWords {
    qualified: String,
    simple: String,
    documents: Vec<OriginalDocumentSnapshot>,
    tails: BTreeMap<String, BTreeSet<(u32, u32)>>,
}

/// The qualified name `analysis` declares with a name word inside `spans`.
fn declared_name(analysis: &AnalysisResult, spans: &BTreeSet<(u32, u32)>) -> Option<String> {
    let listed = |span: tcl_lexer::Span| spans.contains(&(span.start(), span.end()));
    analysis
        .proc_declaration_sites
        .iter()
        .filter(|(_, span)| listed(*span))
        .map(|(name, _)| name)
        .chain(
            analysis
                .all_classes
                .iter()
                .filter(|(_, class)| listed(class.name_span))
                .map(|(name, _)| name),
        )
        .next()
        .cloned()
}

fn same_name(left: &str, right: &str) -> bool {
    unroot_rooted_key(left).unwrap_or(left) == unroot_rooted_key(right).unwrap_or(right)
}

/// Each place `source` writes `word` whole, outside comment lines and `$word`.
/// Tcl's own word separators bound it, so `work!` is another name. A `::`
/// before it still counts: that is a qualified spelling.
pub(super) fn whole_words<'a>(
    source: &'a str,
    word: &'a str,
) -> impl Iterator<Item = (usize, usize)> + 'a {
    let bounds = |c: char| c.is_whitespace() || "\"{}[]();,=\\".contains(c);
    source
        .match_indices(word)
        .map(|(start, found)| (start, start + found.len()))
        .filter(move |&(start, end)| {
            let before = &source[..start];
            let line = before.rsplit('\n').next().unwrap_or(before).trim_start();
            (before.is_empty()
                || before.ends_with(bounds)
                || ends_with_separator(before.as_bytes()))
                && !before.ends_with("${")
                && (end == source.len() || source[end..].starts_with(bounds))
                && !line.starts_with('#')
        })
}

impl CommandWords {
    /// Whether some word that may name this command is not in the list. Calls
    /// that reach another definition, or whose lookup never tries this name,
    /// are not such words.
    fn misses_a_word(&self) -> bool {
        self.documents.iter().any(|(uri, source, analysis)| {
            let tails = self.tails.get(uri);
            analysis.command_invocations.iter().any(|invocation| {
                let word = invocation.range;
                let text = source.get(word.as_range()).unwrap_or_default();
                // No edit can be proved for an escaped spelling of this name.
                let escaped = text.contains('\\')
                    && key_tail(&tcl_lexer::backslash_subst(text)) == self.simple;
                // An alias is spelled otherwise and keeps its word.
                let written = key_tail(&invocation.name) == self.simple
                    && text.ends_with(&self.simple)
                    && (invocation.resolution_candidates.is_empty()
                        || invocation
                            .resolution_candidates
                            .iter()
                            .any(|name| same_name(name, &self.qualified)));
                (escaped || written)
                    && !tails.is_some_and(|tails| {
                        tails
                            .iter()
                            .any(|&(start, end)| word.start() <= start && end <= word.end())
                    })
                    && invocation.resolved_definition.is_none()
                    && invocation.ensemble_dispatch != Some(EnsembleSubcommandProvenance::Map)
            })
        })
    }

    /// Whether the name is written somewhere the analysis has no record for.
    ///
    /// Roles are lost after a call that cannot be followed, so an ensemble
    /// dispatch or `info class methods Name` there leaves no invocation. The
    /// text is the only evidence left. It counts every whole word outside
    /// comments and `$name`, unless a record says the word is something else.
    fn has_an_unexplained_word(&self) -> bool {
        self.documents.iter().any(|(uri, source, analysis)| {
            let tails = self.tails.get(uri);
            let explained = |start: usize, end: usize| {
                let covers = |span: tcl_lexer::Span| {
                    span.start() as usize <= start && end <= span.end() as usize
                };
                tails.is_some_and(|tails| {
                    tails
                        .iter()
                        .any(|&(from, to)| from as usize == start && to as usize == end)
                }) || analysis
                    .command_invocations
                    .iter()
                    .any(|invocation| covers(invocation.range))
                    || analysis
                        .proc_declaration_sites
                        .iter()
                        .any(|(_, span)| covers(*span))
                    || analysis
                        .all_classes
                        .values()
                        .any(|class| covers(class.name_span))
            };
            whole_words(source, &self.simple).any(|(start, end)| !explained(start, end))
        })
    }

    /// Why a call would lose this command once `new_name` replaces it: the
    /// export pattern it depends on is a glob, which rename leaves alone, and
    /// no pattern surely in force admits the new name.
    fn export_refusal(&self, new_name: &str) -> Option<core_rename_safety::RenameRefusal> {
        let (namespace, _) = key_holder_and_tail(&self.qualified);
        if namespace.is_empty() {
            return None;
        }
        let admits = |pattern: &str| {
            if glob::is_literal(pattern) {
                pattern == self.simple || pattern == new_name
            } else {
                glob::string_match(pattern, new_name)
            }
        };
        let refusal = |pattern: &str| core_rename_safety::RenameRefusal {
            reason: format!(
                "`{namespace}` exports `{}` through `namespace export {pattern}`, which does not \
                 match `{new_name}`, so a call that relies on the export would fail after the \
                 rename",
                self.simple
            ),
            range: None,
        };
        for (uri, _, analysis) in &self.documents {
            let listed = |at: u32| {
                self.tails
                    .get(uri)
                    .is_some_and(|tails| tails.iter().any(|&(start, _)| start == at))
            };
            for call in analysis.command_invocations.iter().filter(|call| {
                call.ensemble_dispatch == Some(EnsembleSubcommandProvenance::Exports)
                    && listed(call.range.start())
            }) {
                let in_force = exports_in_force_at(analysis, namespace, call.range.start());
                let losing = in_force
                    .iter()
                    .map(|&(pattern, _)| pattern)
                    .find(|pattern| glob::string_match(pattern, &self.simple) && !admits(pattern));
                if let Some(pattern) = losing
                    && !in_force
                        .iter()
                        .any(|&(pattern, sure)| sure && admits(pattern))
                {
                    return Some(refusal(pattern));
                }
            }
        }
        let imported = self.documents.iter().any(|(_, _, analysis)| {
            analysis
                .namespace_imports
                .iter()
                .filter_map(|import| import.source.as_ref())
                .any(|source| same_name(&source.namespace, namespace))
        });
        self.documents
            .iter()
            .filter(|_| imported)
            .flat_map(|(_, _, analysis)| &analysis.namespace_exports)
            .find(|export| {
                export.ns == namespace
                    && !export.clears
                    && glob::string_match(&export.pattern, &self.simple)
                    && !admits(&export.pattern)
            })
            .map(|export| refusal(&export.pattern))
    }

    /// Whether `new_name`, beside this command, is a builtin, a declared
    /// command, or a name something already calls.
    fn collides(&self, new_name: &str, registry: &CommandRegistry) -> bool {
        let prefix = &self.qualified[..self.qualified.len() - self.simple.len()];
        let destination = format!("{prefix}{new_name}");
        core_rename::is_builtin_command_name(new_name, registry.facts())
            || self.documents.iter().any(|(_, _, analysis)| {
                analysis
                    .all_procs
                    .keys()
                    .chain(analysis.all_classes.keys())
                    .any(|name| same_name(name, &destination))
                    || analysis
                        .command_invocations
                        .iter()
                        .any(|invocation| key_tail(&invocation.name) == new_name)
            })
    }
}

fn unread_files(words: &CommandWords) -> core_rename_safety::RenameRefusal {
    core_rename_safety::RenameRefusal {
        reason: format!(
            "cannot rename `{}`: the workspace scan did not read every file, so a file it left \
             out may use this name. Check for unreadable folders and the \
             `tclLsp.workspaceScan.maxFiles` limit",
            words.simple
        ),
        range: None,
    }
}

impl Backend {
    /// Whether a finished scan left files out, so waiting changes nothing.
    async fn workspace_scan_stopped_short(&self, plan: WorkspaceSourcePlanToken) -> bool {
        self.session.workspace.workspace_scan_ready.is_complete()
            && self
                .session
                .workspace
                .workspace_scan_gate
                .try_lock()
                .is_ok()
            && self.capture_workspace_source_plan().await == plan
            && self
                .session
                .workspace
                .workspace_index
                .read()
                .await
                .source_inventory_scan_complete()
                == Some(false)
    }

    async fn listed_command_words(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> DocumentSourceResult<Option<CommandWords>> {
        let locations = self
            .reference_locations(uri, doc, analysis, pos, true)
            .await?;
        let documents = self.original_declaration_documents(uri).await?;
        let mut spans: BTreeMap<String, BTreeSet<(u32, u32)>> = BTreeMap::new();
        for location in &locations {
            let Some((_, source, _)) = documents
                .iter()
                .find(|(owner, _, _)| owner == location.uri.as_str())
            else {
                return Ok(None);
            };
            let offset = |position: Position| {
                line_col_to_byte_offset(source, position.line, position.character)
                    .and_then(|offset| u32::try_from(offset).ok())
            };
            let (Some(start), Some(end)) =
                (offset(location.range.start), offset(location.range.end))
            else {
                return Ok(None);
            };
            spans
                .entry(location.uri.as_str().to_owned())
                .or_default()
                .insert((start, end));
        }
        let Some(qualified) = documents.iter().find_map(|(owner, _, analysis)| {
            spans
                .get(owner)
                .and_then(|spans| declared_name(analysis, spans))
        }) else {
            return Ok(None);
        };
        let simple = key_tail(&qualified).to_owned();
        let mut tails: BTreeMap<String, BTreeSet<(u32, u32)>> = BTreeMap::new();
        for (owner, source, _) in &documents {
            for &(start, end) in spans.get(owner).into_iter().flatten() {
                let text = &source[start as usize..end as usize];
                if text.contains(['$', '[']) {
                    return Ok(None);
                }
                // A word reaching the command under another name (an alias)
                // keeps its spelling.
                if key_tail(text) == simple {
                    let width = u32::try_from(simple.len()).unwrap_or(0);
                    tails
                        .entry(owner.clone())
                        .or_default()
                        .insert((end - width, end));
                }
            }
        }
        let words = CommandWords {
            qualified,
            simple,
            documents,
            tails,
        };
        Ok(
            (!words.simple.is_empty()
                && !words.misses_a_word()
                && !words.has_an_unexplained_word())
            .then_some(words),
        )
    }

    /// The rename the reference listing supports, or `None` to keep the proved
    /// plan's refusal.
    pub(super) async fn advised_command_rename(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        (pos, new_name): (Position, &str),
        registry: &CommandRegistry,
    ) -> DocumentSourceResult<Option<jsonrpc::Result<WorkspaceEdit>>> {
        if !core_rename::is_safe_symbol_name(new_name) {
            return Ok(None);
        }
        let mut settled = None;
        for _ in 0..crate::readonly_reference_reports::source_views::SOURCE_VIEW_CONTENTION_ATTEMPTS
        {
            let plan = self.capture_workspace_source_plan().await;
            let words = Box::pin(self.listed_command_words(uri, doc, analysis, pos)).await?;
            if self.workspace_source_plan_is_current(plan).await {
                settled = words;
                break;
            }
            if self.workspace_scan_stopped_short(plan).await {
                return Ok(words.map(|words| Err(rename_refusal_error(&unread_files(&words)))));
            }
            let _ = crate::rt::timeout(
                crate::readonly_reference_reports::source_views::SOURCE_VIEW_CONTENTION_BACKOFF,
                self.session.live_publication.subscribe_progress(),
            )
            .await;
        }
        let Some(words) = settled else {
            return Ok(None);
        };
        if words.collides(new_name, registry) {
            return Ok(None);
        }
        if let Some(refusal) = words.export_refusal(new_name) {
            return Ok(Some(Err(rename_refusal_error(&refusal))));
        }
        let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
        for (owner, source, _) in &words.documents {
            let Some(tails) = words.tails.get(owner) else {
                continue;
            };
            let Ok(owner) = owner.parse::<Uri>() else {
                return Ok(None);
            };
            let index = tcl_lexer::LineIndex::new(source);
            changes.insert(
                owner,
                tails
                    .iter()
                    .map(|&(start, end)| TextEdit {
                        range: lift_lsp_range(tcl_ide_model::positions::span_to_range(
                            source,
                            &index,
                            tcl_lexer::Span::new(start, end),
                        )),
                        new_text: new_name.to_owned(),
                    })
                    .collect(),
            );
        }
        Ok(Some(Ok(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        })))
    }

    /// The word at `pos` that a rename by name would edit.
    pub(super) async fn advised_prepare(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> DocumentSourceResult<Option<PrepareRenameResponse>> {
        match self
            .advised_command_prepare(uri, doc, analysis, pos)
            .await?
        {
            Some(prepared) => Ok(Some(prepared)),
            None => self.advised_method_prepare(uri, doc, analysis, pos).await,
        }
    }

    /// The word at `pos` that [`Self::advised_command_rename`] would edit.
    async fn advised_command_prepare(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> DocumentSourceResult<Option<PrepareRenameResponse>> {
        let Some(cursor) = line_col_to_byte_offset(&doc.text, pos.line, pos.character)
            .and_then(|offset| u32::try_from(offset).ok())
        else {
            return Ok(None);
        };
        let Some(words) = Box::pin(self.listed_command_words(uri, doc, analysis, pos)).await?
        else {
            return Ok(None);
        };
        let range = words
            .tails
            .get(uri.as_str())
            .into_iter()
            .flatten()
            .find(|&&(start, end)| start <= cursor && cursor <= end)
            .map(|&(start, end)| {
                lift_lsp_range(tcl_ide_model::positions::span_to_range(
                    &doc.text,
                    &doc.line_index,
                    tcl_lexer::Span::new(start, end),
                ))
            });
        Ok(
            range.map(|range| PrepareRenameResponse::RangeWithPlaceholder {
                range,
                placeholder: words.simple,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::whole_words;

    #[test]
    fn whole_words_skip_comments_variables_and_longer_names() {
        let source = "work\n  # work\nset x $work\nset y ${work}\nrework works work! work-in\n::a::work {work}";
        let found: Vec<_> = whole_words(source, "work")
            .map(|(start, _)| start)
            .collect();
        assert_eq!(
            found,
            [
                0,
                source.len() - "work {work}".len(),
                source.len() - "work}".len()
            ]
        );
    }
}
