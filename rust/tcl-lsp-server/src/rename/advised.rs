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

use tcl_binding::signature_scan::types::{
    EnsembleSubcommandProvenance, SignatureCommandInvocation,
};
use tcl_diagnostics::analyser::ensemble_exports::exports_in_force_at;
use tcl_diagnostics::analyser::innermost_scope_is_oo_method_frame;
use tcl_ide_workspace::workspace_index::displaced_procedure_at;
use tcl_syntax::glob;
use tcl_syntax::naming::{
    ends_with_separator, key_holder_and_tail, key_tail, qualify, unroot_rooted_key,
};

use super::{
    AnalysisResult, Backend, CommandRegistry, DocumentSourceResult, DocumentState, HashMap,
    OriginalDocumentSnapshot, Position, PrepareRenameResponse, TextEdit, Uri, WorkspaceEdit,
    WorkspaceSourcePlanToken, core_rename, core_rename_safety, jsonrpc, lift_lsp_range,
    line_col_to_byte_offset, rename_refusal_error,
};

/// Codes with which the proved plan says it could not see enough of the
/// program, as opposed to having found the edit wrong.
const COVERAGE_REFUSALS: [&str; 3] = [
    "incomplete-original-command-coverage",
    "unknown-completed-command-world",
    // A later `proc`, `rename` or deletion took the name.
    "changed-original-publication",
];

pub(super) fn refusal_code(refusal: &jsonrpc::Error) -> Option<&str> {
    refusal.data.as_ref()?.get("code")?.as_str()
}

pub(super) fn refused_for_coverage(refusal: &jsonrpc::Error) -> bool {
    refusal_code(refusal).is_some_and(|code| COVERAGE_REFUSALS.contains(&code))
}

/// What a rename by name can say.
pub(super) enum CommandAdvice {
    /// Nothing is listed; the proved plan's refusal stands.
    None,
    /// One written word stops the rename: why, for the reader.
    Blocked(String),
    Answer(jsonrpc::Result<WorkspaceEdit>),
}

/// The words a rename by name edits, or the word that stops it.
enum Listing {
    Words(CommandWords),
    Blocked(String),
}

/// The words of one command, per document, each as its simple-name span.
struct CommandWords {
    qualified: String,
    simple: String,
    documents: Vec<OriginalDocumentSnapshot>,
    tails: BTreeMap<String, BTreeSet<(u32, u32)>>,
    /// Calls that reach a later procedure or an alias of the same name.
    apart: BTreeSet<(String, u32)>,
    /// The name words of aliases that end in the same simple name.
    alias_names: BTreeSet<(String, (u32, u32))>,
}

/// The offset from which `name` is an alias in `analysis`, unless a later
/// procedure takes the name back.
fn alias_since(analysis: &AnalysisResult, name: &str) -> Option<u32> {
    let (alias, _) = analysis
        .command_aliases
        .iter()
        .find(|(alias, _)| same_name(alias, name))?;
    let since = *analysis.alias_offsets.get(alias)?;
    let retaken = analysis
        .proc_declaration_sites
        .iter()
        .any(|(procedure, span)| same_name(procedure, name) && since < span.start());
    (!retaken).then_some(since)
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

/// A listed name word without the braces or quotes around it. The listed span
/// may leave out the closing one.
fn unquoted(text: &str) -> &str {
    for (open, close) in [('{', '}'), ('"', '"')] {
        if let Some(inner) = text.strip_prefix(open) {
            return inner.strip_suffix(close).unwrap_or(inner);
        }
    }
    text
}

/// What a listed command head that is computed asks of a rename.
enum ComputedHead {
    /// It runs what a listed literal says, as `$cmd` after `set cmd target`.
    Follows,
    /// It ends in the name itself, as `${ns}::target`.
    WritesName,
    Unknown,
}

fn computed_head(
    analysis: &AnalysisResult,
    span: (u32, u32),
    text: &str,
    simple: &str,
) -> ComputedHead {
    let at_word = || {
        analysis
            .command_invocations
            .iter()
            .filter(move |call| (call.range.start(), call.range.end()) == span)
    };
    // The unread word keeps a record of its own beside those of its values.
    let unread = |call: &&SignatureCommandInvocation| call.name.starts_with('$');
    let valued = at_word().any(|call| !unread(&call));
    let mut calls = at_word()
        .filter(|call| !(valued && unread(call)))
        .peekable();
    if calls.peek().is_none() || text.contains('[') {
        ComputedHead::Unknown
    } else if key_tail(text) == simple
        && ends_with_separator(&text.as_bytes()[..text.len() - simple.len()])
    {
        let mut targets = calls.map(|call| &call.resolved_qualified_name);
        let first = targets.next();
        if targets.all(|target| Some(target) == first) {
            ComputedHead::WritesName
        } else {
            ComputedHead::Unknown
        }
    } else if calls.all(|call| call.indirect && call.rename_safe) {
        ComputedHead::Follows
    } else {
        ComputedHead::Unknown
    }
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
    /// A word that may name this command and is not in the list, as the
    /// document and offset of it. Calls
    /// that reach another definition, or whose lookup never tries this name,
    /// are not such words.
    fn missed_word(&self) -> Option<(usize, usize)> {
        self.documents
            .iter()
            .enumerate()
            .find_map(|(document, (uri, source, analysis))| {
                let tails = self.tails.get(uri);
                analysis
                    .command_invocations
                    .iter()
                    .find(|invocation| {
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
                            && !self.apart.contains(&(uri.clone(), word.start()))
                            && !tails.is_some_and(|tails| {
                                tails
                                    .iter()
                                    .any(|&(start, end)| word.start() <= start && end <= word.end())
                            })
                            && (invocation.resolved_definition.is_none()
                                || escaped
                                    && invocation
                                        .resolved_qualified_name
                                        .as_deref()
                                        .is_some_and(|name| same_name(name, &self.qualified)))
                            && invocation.ensemble_dispatch
                                != Some(EnsembleSubcommandProvenance::Map)
                    })
                    .map(|invocation| (document, invocation.range.start() as usize))
            })
    }

    /// Where the name is written and the analysis has no record for it.
    ///
    /// Roles are lost after a call that cannot be followed, so an ensemble
    /// dispatch or `info class methods Name` there leaves no invocation. The
    /// text is the only evidence left. It counts every whole word outside
    /// comments and `$name`, unless a record says the word is something else.
    fn unexplained_word(&self) -> Option<(usize, usize)> {
        self.documents
            .iter()
            .enumerate()
            .find_map(|(document, (uri, source, analysis))| {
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
                        || self.alias_names.iter().any(|(owner, (from, to))| {
                            owner == uri && (*from as usize, *to as usize) == (start, end)
                        })
                        || self.names_another(source, (start, end))
                };
                whole_words(source, &self.simple)
                    .find(|&(start, end)| !explained(start, end))
                    .map(|(start, _)| (document, start))
            })
    }

    /// Whether the word whose tail is at `start..end` is an absolute name of
    /// another command. An import may give this command such a name, so none
    /// counts while anything is imported from its namespace.
    fn names_another(&self, source: &str, (start, end): (usize, usize)) -> bool {
        let begins = source[..start]
            .rfind(|c: char| c.is_whitespace() || "\"{}[]();,=\\$".contains(c))
            .map_or(0, |at| at + 1);
        let word = &source[begins..end];
        let (namespace, _) = key_holder_and_tail(&self.qualified);
        tcl_syntax::naming::is_absolute(word)
            && !same_name(word, &self.qualified)
            && !self.documents.iter().any(|(_, _, analysis)| {
                analysis.namespace_imports.iter().any(|import| {
                    import
                        .source
                        .as_ref()
                        .is_none_or(|source| same_name(&source.namespace, namespace))
                })
            })
    }

    /// Takes out the calls that an alias answers. An alias keeps its own name,
    /// so a call through it keeps its spelling even when the names match.
    fn set_alias_calls_apart(&mut self) {
        let mut apart = Vec::new();
        for (uri, source, analysis) in &self.documents {
            for alias in analysis.command_aliases.keys() {
                let since = alias_since(analysis, alias).filter(|_| key_tail(alias) == self.simple);
                if let Some(since) = since
                    && let Some((start, end)) =
                        whole_words(&source[since as usize..], &self.simple).next()
                    && let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end))
                {
                    self.alias_names
                        .insert((uri.clone(), (since + start, since + end)));
                }
            }
            for call in &analysis.command_invocations {
                let answers = |name: &String| {
                    let own =
                        alias_since(analysis, name).is_some_and(|since| since < call.range.start());
                    own || !same_name(name, &self.qualified)
                        && self.documents.iter().any(|(other, _, analysis)| {
                            other != uri && alias_since(analysis, name).is_some()
                        })
                };
                let reached = call
                    .resolution_candidates
                    .iter()
                    .find(|name| answers(name) || same_name(name, &self.qualified));
                if key_tail(&call.name) == self.simple && reached.is_some_and(answers) {
                    apart.push((uri.clone(), call.range));
                }
            }
        }
        for (uri, word) in apart {
            if let Some(tails) = self.tails.get_mut(&uri) {
                tails.retain(|&(start, end)| start < word.start() || word.end() < end);
            }
            self.apart.insert((uri, word.start()));
        }
    }

    /// Leave the calls in other files that reach the procedure that took the
    /// place of the displaced one `key` names.
    fn set_displaced_calls_apart(
        &mut self,
        index: &tcl_ide_workspace::workspace_index::WorkspaceIndex,
        uri: &str,
        key: &str,
    ) {
        for (owner, _, other) in self.documents.iter().filter(|(owner, _, _)| owner != uri) {
            self.apart.extend(
                other
                    .command_invocations
                    .iter()
                    .filter(|call| key_tail(&call.name) == self.simple)
                    .filter(|call| index.call_misses_displaced(owner, call.range, key))
                    .map(|call| (owner.clone(), call.range.start())),
            );
        }
    }

    /// A second `proc` of the name in a file replaces the first at run time, so
    /// both take the new name.
    fn add_later_declarations(&mut self) {
        for (owner, source, analysis) in &self.documents {
            let Some(tails) = self.tails.get_mut(owner) else {
                continue;
            };
            let again = analysis
                .proc_declaration_sites
                .iter()
                .filter(|(name, span)| {
                    same_name(name, &self.qualified)
                        && displaced_procedure_at(analysis, owner, span.start()).is_none()
                });
            for (_, span) in again {
                let word = source.get(span.as_range()).unwrap_or_default();
                if let Some(at) = word
                    .rfind(&self.simple)
                    .and_then(|at| u32::try_from(at).ok())
                    && let Ok(width) = u32::try_from(self.simple.len())
                {
                    let start = span.start() + at;
                    tails.insert((start, start + width));
                }
            }
        }
    }

    /// Add the name in the exports and imports that spell it out: a rename
    /// that left them would break every call through the import.
    fn add_export_words(&mut self) {
        let (namespace, _) = key_holder_and_tail(&self.qualified);
        let mut words = Vec::new();
        for (uri, source, analysis) in &self.documents {
            let exports = analysis
                .namespace_exports
                .iter()
                .filter(|export| {
                    !export.clears
                        && export.pattern == self.simple
                        && same_name(&export.ns, namespace)
                })
                .map(|export| export.range);
            let imports = analysis
                .namespace_imports
                .iter()
                .filter(|import| {
                    import.source.as_ref().is_some_and(|source| {
                        source.tail_pattern == self.simple
                            && same_name(&source.namespace, namespace)
                    })
                })
                .map(|import| import.range);
            for span in exports.chain(imports) {
                let text = source.get(span.as_range()).unwrap_or_default();
                if let Some(at) = text.rfind(&self.simple)
                    && let Ok(at) = u32::try_from(at)
                    && let Ok(width) = u32::try_from(self.simple.len())
                {
                    let start = span.start() + at;
                    words.push((uri.clone(), (start, start + width)));
                }
            }
        }
        for (uri, word) in words {
            self.tails.entry(uri).or_default().insert(word);
        }
    }

    /// Why the word at `offset` of `document` stops the rename.
    fn blocked_by(&self, (document, offset): (usize, usize)) -> String {
        let (uri, source, _) = &self.documents[document];
        let line = source[..offset].matches('\n').count() + 1;
        let file = uri.rsplit('/').next().unwrap_or(uri);
        format!(
            "cannot rename `{0}`: line {line} of {file} also writes `{0}`, and which command it \
             names there cannot be established",
            self.simple
        )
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
        let (holder, _) = key_holder_and_tail(&self.qualified);
        let mut taken = vec![destination];
        for (_, _, analysis) in &self.documents {
            let imports = analysis.namespace_imports.iter().filter(|import| {
                import.source.as_ref().is_some_and(|source| {
                    same_name(&source.namespace, holder)
                        && glob::string_match(&source.tail_pattern, &self.simple)
                })
            });
            taken.extend(imports.map(|import| qualify(&import.ns, new_name)));
        }
        // `next` and its like are commands in method bodies alone.
        let only_in_methods = registry.resolves_only_in_method_context(new_name)
            && !(self.documents.iter()).any(|(uri, _, analysis)| {
                (self.tails.get(uri).into_iter().flatten()).any(|&(start, _)| {
                    innermost_scope_is_oo_method_frame(&analysis.global_scope, start)
                })
            });
        core_rename::is_builtin_command_name(new_name, registry.facts()) && !only_in_methods
            || self.documents.iter().any(|(_, _, analysis)| {
                analysis
                    .all_procs
                    .keys()
                    .chain(analysis.all_classes.keys())
                    .any(|name| taken.iter().any(|taken| same_name(name, taken)))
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
    ) -> DocumentSourceResult<Option<Listing>> {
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
        let Some(qualified) = documents
            .iter()
            .find_map(|(owner, _, analysis)| declared_name(analysis, spans.get(owner)?))
        else {
            return Ok(None);
        };
        let simple = key_tail(&qualified).to_owned();
        let mut tails: BTreeMap<String, BTreeSet<(u32, u32)>> = BTreeMap::new();
        for (owner, source, analysis) in &documents {
            for &(start, end) in spans.get(owner).into_iter().flatten() {
                let text = &source[start as usize..end as usize];
                if text.contains(['$', '[']) {
                    match computed_head(analysis, (start, end), text, &simple) {
                        ComputedHead::Follows => continue,
                        ComputedHead::WritesName => {}
                        ComputedHead::Unknown => return Ok(None),
                    }
                }
                // A word reaching the command under another name (an alias)
                // keeps its spelling.
                let word = unquoted(text);
                if key_tail(word) == simple {
                    let quote = usize::from(word.len() < text.len());
                    let width = u32::try_from(simple.len());
                    let (Ok(size), Ok(width)) = (u32::try_from(quote + word.len()), width) else {
                        return Ok(None);
                    };
                    let end = start + size;
                    tails
                        .entry(owner.clone())
                        .or_default()
                        .insert((end - width, end));
                }
            }
        }
        let mut words = CommandWords {
            qualified,
            simple,
            documents,
            tails,
            apart: BTreeSet::new(),
            alias_names: BTreeSet::new(),
        };
        if words.simple.is_empty() {
            return Ok(None);
        }
        let displaced = line_col_to_byte_offset(&doc.text, pos.line, pos.character)
            .and_then(|at| u32::try_from(at).ok())
            .and_then(|at| displaced_procedure_at(analysis, uri.as_str(), at));
        if displaced.is_none() {
            words.add_later_declarations();
        }
        words.set_alias_calls_apart();
        words.add_export_words();
        if let Some(key) = displaced {
            let index = self.session.workspace.workspace_index.read().await;
            words.set_displaced_calls_apart(&index, uri.as_str(), &key);
        }
        Ok(Some(
            match words.missed_word().or_else(|| words.unexplained_word()) {
                Some(word) => Listing::Blocked(words.blocked_by(word)),
                None => Listing::Words(words),
            },
        ))
    }

    /// The rename the reference listing supports.
    pub(super) async fn advised_command_rename(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        (pos, new_name): (Position, &str),
        registry: &CommandRegistry,
    ) -> DocumentSourceResult<CommandAdvice> {
        if !core_rename::is_safe_symbol_name(new_name) {
            return Ok(CommandAdvice::None);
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
                return Ok(match words {
                    Some(Listing::Words(words)) => {
                        CommandAdvice::Answer(Err(rename_refusal_error(&unread_files(&words))))
                    }
                    Some(Listing::Blocked(reason)) => CommandAdvice::Blocked(reason),
                    None => CommandAdvice::None,
                });
            }
            let _ = crate::rt::timeout(
                crate::readonly_reference_reports::source_views::SOURCE_VIEW_CONTENTION_BACKOFF,
                self.session.live_publication.subscribe_progress(),
            )
            .await;
        }
        let words = match settled {
            Some(Listing::Words(words)) => words,
            Some(Listing::Blocked(reason)) => return Ok(CommandAdvice::Blocked(reason)),
            None => return Ok(CommandAdvice::None),
        };
        let spells_function = |name: &str| {
            name.starts_with(|c: char| c.is_ascii_alphabetic())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if words.collides(new_name, registry)
            || tcl_registry::mathfunc::is_in_mathfunc_namespace(&words.qualified)
                && !spells_function(new_name)
        {
            return Ok(CommandAdvice::None);
        }
        if let Some(refusal) = words.export_refusal(new_name) {
            return Ok(CommandAdvice::Answer(Err(rename_refusal_error(&refusal))));
        }
        let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
        for (owner, source, _) in &words.documents {
            let Some(tails) = words.tails.get(owner) else {
                continue;
            };
            let Ok(owner) = owner.parse::<Uri>() else {
                return Ok(CommandAdvice::None);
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
        Ok(CommandAdvice::Answer(Ok(WorkspaceEdit {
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
        let Some(Listing::Words(words)) =
            Box::pin(self.listed_command_words(uri, doc, analysis, pos)).await?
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
