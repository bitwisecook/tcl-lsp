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

//! Renames that follow a command through `namespace export` and `namespace
//! import` (#3539): an import takes the name the command has where it runs.

use std::collections::HashSet;

use tcl_compiler::analyser::namespace_exports::{
    admits, in_force_surely_at, names_one_command, pattern_lost_by_rename,
};
use tcl_compiler::analyser::{AnalysisResult, ProcDef};
use tcl_compiler::signature_scan::types::SignatureCommandInvocation;
use tcl_lexer::{LineIndex, Span};
use tcl_syntax::naming::{key_holder_and_tail, key_tail, normalise_qualified_name, qualify};

use crate::definition::CallResolution;
use crate::rename::{TextEdit, name_in_word, span_to_range};
use crate::rename_safety::RenameRefusal;

/// The command a rename is for.
#[derive(Clone, Copy)]
pub(crate) struct Renamed<'a> {
    pub(crate) qualified: &'a str,
    /// The definition, when it is a procedure.
    pub(crate) proc_def: Option<&'a ProcDef>,
    pub(crate) new_name: &'a str,
}

/// One document's namespaces that hold the command: its own, and each that
/// imports it from another of them.
struct Holders<'a> {
    analysis: &'a AnalysisResult,
    renamed: Renamed<'a>,
    old_name: &'a str,
    namespaces: HashSet<String>,
}

impl<'a> Holders<'a> {
    fn of(analysis: &'a AnalysisResult, renamed: Renamed<'a>) -> Self {
        let (own, old_name) = key_holder_and_tail(renamed.qualified);
        let mut holders = Self {
            analysis,
            renamed,
            old_name,
            namespaces: HashSet::from([normalise_qualified_name(own)]),
        };
        loop {
            let found: Vec<String> = holders.imports().map(|(ns, _, _)| ns.to_owned()).collect();
            let known = holders.namespaces.len();
            holders.namespaces.extend(found);
            if holders.namespaces.len() == known {
                return holders;
            }
        }
    }

    /// Each import that takes the command: the importing namespace, the
    /// pattern and its word.
    fn imports(&self) -> impl Iterator<Item = (&'a str, &'a str, Span)> + '_ {
        self.analysis
            .namespace_imports
            .iter()
            .filter(|import| {
                !import.conjectured
                    && self.takes(&import.pattern)
                    && self.renamed.proc_def.is_none_or(|def| {
                        crate::references::names_at(self.analysis, def, import.range.start())
                    })
            })
            .map(|import| (import.ns.as_str(), import.pattern.as_str(), import.range))
    }

    fn takes(&self, pattern: &str) -> bool {
        let pattern = normalise_qualified_name(pattern);
        let (source, tail) = key_holder_and_tail(&pattern);
        self.namespaces.contains(source) && admits(tail, self.old_name)
    }
}

/// The edits of this document's `namespace export`, `import` and `forget`
/// words and of the calls through its imports, or the first of them that
/// could not follow the rename.
pub(crate) fn edits(
    source: &str,
    analysis: &AnalysisResult,
    ctx: CallResolution<'_>,
    line_index: &LineIndex,
    renamed: Renamed<'_>,
) -> Result<Vec<TextEdit>, RenameRefusal> {
    let holders = Holders::of(analysis, renamed);
    let new_name = renamed.new_name;
    let refuse = |reason: String, at: Span| RenameRefusal::at(reason, source, line_index, Some(at));
    let mut words = Vec::new();
    for (ns, pattern, word) in holders.imports() {
        let (from, tail) = key_holder_and_tail(pattern);
        if !names_one_command(tail) && !admits(tail, new_name) {
            return Err(refuse(
                format!("`namespace import {pattern}` does not match `{new_name}`"),
                word,
            ));
        }
        let taken = qualify(ns, new_name);
        if analysis.all_procs.contains_key(&taken) || analysis.all_classes.contains_key(&taken) {
            return Err(refuse(
                format!("this import would then meet the command `{taken}`"),
                word,
            ));
        }
        let in_force = in_force_surely_at(analysis, &normalise_qualified_name(from), word.start());
        if let Some(lost) = pattern_lost_by_rename(&in_force, holders.old_name, new_name) {
            return Err(refuse(lost_export(from, lost, new_name), word));
        }
        if names_one_command(tail) {
            words.push(word);
        }
    }
    let imported = holders.imports().next().is_some();
    let reused = renamed.proc_def.is_some()
        && crate::references::NameLives::of(analysis, renamed.qualified).is_some();
    for export in &analysis.namespace_exports {
        if !export.clears
            && export.pattern == holders.old_name
            && holders.namespaces.contains(&export.ns)
        {
            if reused && !imported {
                continue;
            }
            if reused {
                return Err(refuse(
                    format!(
                        "this word also exports the other procedure that was `{}`",
                        renamed.qualified
                    ),
                    export.range,
                ));
            }
            words.push(export.range);
        }
    }
    for forget in &analysis.namespace_forgets {
        let named = match &forget.source_ns {
            Some(from) => holders.namespaces.contains(from),
            None => imported && holders.namespaces.contains(&forget.ns),
        };
        if named && forget.pattern == holders.old_name {
            words.push(forget.range);
        }
    }
    if imported {
        words.extend(imported_calls(
            source, analysis, ctx, line_index, renamed, &holders,
        )?);
    }
    Ok(words
        .into_iter()
        .map(|word| TextEdit {
            range: span_to_range(source, line_index, name_in_word(source, word)),
            new_text: renamed_word(source, word, new_name),
        })
        .collect())
}

/// Whether `call`, in a body, may run while an import lives that a `namespace
/// forget` ends later.
fn may_use_a_forgotten_import(
    analysis: &AnalysisResult,
    call: &SignatureCommandInvocation,
    holders: &Holders<'_>,
) -> bool {
    let at = call.range.start();
    let known = |name: &str| {
        analysis.all_procs.contains_key(name) || analysis.all_classes.contains_key(name)
    };
    let forgotten = |name: &str| {
        let (ns, tail) = key_holder_and_tail(name);
        analysis.namespace_forgets.iter().any(|forget| {
            forget.ns == ns && admits(&forget.pattern, tail) && holders.namespaces.contains(ns)
        })
    };
    analysis.offset_is_inside_any_definition_body(at)
        && call
            .resolution_candidates
            .iter()
            .take_while(|name| !known(name))
            .any(|name| forgotten(name))
}

fn imported_calls(
    source: &str,
    analysis: &AnalysisResult,
    ctx: CallResolution<'_>,
    line_index: &LineIndex,
    renamed: Renamed<'_>,
    holders: &Holders<'_>,
) -> Result<Vec<Span>, RenameRefusal> {
    let refuse =
        |reason: &str, at: Span| RenameRefusal::at(reason.to_owned(), source, line_index, Some(at));
    let mut calls = Vec::new();
    for inv in &analysis.command_invocations {
        if key_tail(&inv.name) != holders.old_name {
            continue;
        }
        if !crate::references::calls_through_import(
            analysis,
            ctx,
            inv,
            renamed.qualified,
            renamed.proc_def,
        ) {
            if may_use_a_forgotten_import(analysis, inv, holders) {
                return Err(refuse(
                    "a `namespace forget` ends the import this call may use, so it is not known \
                     whether the call follows the rename",
                    inv.range,
                ));
            }
            continue;
        }
        if inv.indirect && !inv.rename_safe {
            return Err(refuse(
                "the name this call uses is computed, so it could not follow the rename",
                inv.range,
            ));
        }
        if !inv.indirect {
            calls.push(inv.range);
        }
    }
    Ok(calls)
}

/// Why a rename would end the imports of a command that `ns` exports through
/// `pattern`.
#[must_use]
pub fn lost_export(ns: &str, pattern: &str, new_name: &str) -> String {
    format!(
        "`{ns}` exports this command through `namespace export {pattern}`, which does not match \
         `{new_name}`, so an import would no longer find it"
    )
}

/// The text of `word` with the last part of its name replaced.
fn renamed_word(source: &str, word: Span, new_name: &str) -> String {
    let word = name_in_word(source, word);
    let written = &source[word.start() as usize..word.end() as usize];
    match written.rfind("::") {
        Some(at) => format!("{}::{new_name}", &written[..at]),
        None => new_name.to_owned(),
    }
}
