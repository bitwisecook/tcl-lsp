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

//! Procedures that lost their name to a later one (#3569).
//!
//! ```text
//! proc p {} {return old}
//! rename p oldp
//! proc p {} {return new}
//! ```
//!
//! Another file runs after the whole of this one, so there `p` is the second
//! procedure and `oldp` the first. The index keys commands by name: the first
//! one gets a key of its own, which no written name can equal.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::Span;
use tcl_syntax::naming::unroot_rooted_key;

fn same_name(left: &str, right: &str) -> bool {
    unroot_rooted_key(left).unwrap_or(left) == unroot_rooted_key(right).unwrap_or(right)
}

/// The key of the procedure that `rename name …` at `at` moved away, where a
/// later `proc name` of the same document took the name.
pub(super) fn displaced_key(analysis: &AnalysisResult, name: &str, at: u32) -> Option<String> {
    let loaded = |offset: u32| !analysis.offset_is_inside_any_definition_body(offset);
    let declared = |later: bool| {
        analysis.proc_declaration_sites.iter().any(|(site, span)| {
            same_name(site, name) && (span.start() > at) == later && loaded(span.start())
        })
    };
    (loaded(at) && declared(true) && declared(false)).then(|| format!("{name}\0{at}"))
}

/// The former name in a displaced procedure's key, and the offset of the
/// `rename` that took it away.
pub(super) fn key_parts(key: &str) -> Option<(&str, u32)> {
    let (name, at) = key.split_once('\0')?;
    Some((name, at.parse().ok()?))
}

/// Whether `name` is the key of a displaced procedure.
#[must_use]
pub fn is_displaced_procedure(name: &str) -> bool {
    key_parts(name).is_some()
}

/// The key of the displaced procedure that the declaration or call at `offset`
/// names, if it names one.
#[must_use]
pub fn displaced_procedure_at(analysis: &AnalysisResult, offset: u32) -> Option<String> {
    let covers = |span: Span| (span.start()..=span.end()).contains(&offset);
    displaced_keys(analysis).find_map(|(new, name, key)| {
        sites(analysis, new, name)
            .any(|(span, _)| covers(span))
            .then_some(key)
    })
}

/// The key of the displaced procedure whose new name `word` is in its own
/// `rename`, where `offset` is.
#[must_use]
pub fn displaced_procedure_at_new_name(
    analysis: &AnalysisResult,
    word: &str,
    offset: u32,
) -> Option<String> {
    displaced_keys(analysis).find_map(|(new, name, key)| {
        let (_, at) = key_parts(&key)?;
        let same_command = analysis
            .command_invocations
            .iter()
            .filter(|call| (at + 1..offset).contains(&call.range.start()))
            .all(|call| same_name(&call.name, name));
        (at < offset && same_command && same_name(new, word)).then_some(key)
    })
}

/// Each place of the document that names the displaced procedure `key`, and
/// whether it is the declaration.
#[must_use]
pub fn displaced_procedure_sites(analysis: &AnalysisResult, key: &str) -> Vec<(Span, bool)> {
    displaced_keys(analysis)
        .filter(|(_, _, candidate)| candidate == key)
        .flat_map(|(new, name, _)| sites(analysis, new, name))
        .collect()
}

/// `(new name, former name, key)` of each displaced procedure.
fn displaced_keys(analysis: &AnalysisResult) -> impl Iterator<Item = (&String, &String, String)> {
    analysis.renamed_commands.iter().filter_map(|(new, name)| {
        let at = *analysis.rename_offsets.get(new)?;
        Some((new, name, displaced_key(analysis, name, at)?))
    })
}

/// The former name until the later declaration takes it, and the new name.
fn sites<'a>(
    analysis: &'a AnalysisResult,
    new: &'a str,
    name: &'a str,
) -> impl Iterator<Item = (Span, bool)> + 'a {
    let renamed = analysis.rename_offsets.get(new).copied().unwrap_or(0);
    let declarations = analysis
        .proc_declaration_sites
        .iter()
        .filter(move |(site, _)| same_name(site, name))
        .map(|(_, span)| *span);
    let taken = declarations
        .clone()
        .map(Span::start)
        .filter(|start| *start > renamed)
        .min()
        .unwrap_or(u32::MAX);
    let calls = analysis.command_invocations.iter().filter(move |call| {
        let names = |command: &str| {
            same_name(&call.name, command)
                || call
                    .resolved_qualified_name
                    .as_deref()
                    .is_some_and(|resolved| same_name(resolved, command))
        };
        let at = call.range.start();
        names(new)
            || at < taken && names(name) && !analysis.offset_is_inside_any_definition_body(at)
    });
    declarations
        .filter(move |span| span.start() < renamed)
        .map(|span| (span, true))
        .chain(calls.map(|call| (call.range, false)))
}
