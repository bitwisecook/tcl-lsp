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

//! What the workspace's `namespace import`s and `namespace export`s make a
//! rename of the imported command change.

use std::collections::HashSet;

use tcl_compiler::analyser::indirection::MAX_COMMAND_NAME_HOPS;
use tcl_compiler::analyser::namespace_exports::{admits, names_one_command};
use tcl_lexer::Span;
use tcl_syntax::naming::{key_holder_and_tail, key_tail, normalise_qualified_name, qualify};

use super::{CallSite, WildcardImportIndex, WorkspaceIndex, WorkspaceInvocation};
use crate::source_graph::RunPoint;

/// One `namespace import` that takes a command, exact or by pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenImport {
    /// Document of the import.
    pub uri: String,
    /// Offset of the pattern word.
    pub at: u32,
    /// The body the import runs in.
    pub enclosing_body: Option<Span>,
    /// The importing namespace.
    pub ns: String,
    /// The namespace named by the pattern.
    pub source_ns: String,
    /// The last part of the pattern.
    pub tail: String,
    /// The pattern word, when it names one command.
    pub word: Option<Span>,
}

impl TakenImport {
    /// Where the import runs.
    #[must_use]
    pub fn point(&self) -> RunPoint<'_> {
        RunPoint {
            uri: &self.uri,
            at: self.at,
            enclosing_body: self.enclosing_body,
        }
    }
}

impl WorkspaceIndex {
    /// Every import that takes the command `qualified`, those that import it
    /// again from an importing namespace included.
    #[must_use]
    pub fn imports_taking(&self, qualified: &str) -> Vec<TakenImport> {
        let (own, name) = key_holder_and_tail(qualified);
        let mut holders = HashSet::from([normalise_qualified_name(own)]);
        let links = self.live_command_links();
        let exact = links.iter().filter_map(|link| {
            let gate = link.import_gate.as_ref()?;
            Some(TakenImport {
                uri: link.uri.clone(),
                at: gate.at,
                enclosing_body: gate.enclosing_body,
                ns: super::importing_namespace_of(&link.linked_qname).to_owned(),
                source_ns: gate.source_ns.clone(),
                tail: gate.name.clone(),
                word: link.target_span,
            })
        });
        let globs = self.glob_imports().map(|import| TakenImport {
            uri: import.uri.clone(),
            at: import.at,
            enclosing_body: import.enclosing_body,
            ns: import.ns.clone(),
            source_ns: import.source_ns.clone(),
            tail: import.tail_pattern.clone(),
            word: None,
        });
        let candidates: Vec<TakenImport> = exact
            .chain(globs)
            .filter(|import| admits(&import.tail, name))
            .collect();
        loop {
            let known = holders.len();
            let taking = |holders: &HashSet<String>, import: &TakenImport| {
                holders.contains(&normalise_qualified_name(&import.source_ns))
            };
            let found: Vec<String> = candidates
                .iter()
                .filter(|import| taking(&holders, import))
                .map(|import| normalise_qualified_name(&import.ns))
                .collect();
            holders.extend(found);
            if holders.len() == known {
                return candidates
                    .into_iter()
                    .filter(|import| taking(&holders, import))
                    .collect();
            }
        }
    }

    /// The calls that spell the name of `qualified` and reach it only through
    /// an import.
    #[must_use]
    pub fn calls_through_imports(&self, qualified: &str) -> Vec<&WorkspaceInvocation> {
        let name = key_tail(qualified);
        let imports = WildcardImportIndex::build(self);
        self.invocations()
            .filter(|call| {
                call.dispatch_heads.is_empty()
                    && key_tail(&call.name) == name
                    && self.reaches_by_import(call, qualified, &imports)
            })
            .collect()
    }

    fn reaches_by_import(
        &self,
        call: &WorkspaceInvocation,
        qualified: &str,
        imports: &WildcardImportIndex<'_>,
    ) -> bool {
        let site = CallSite {
            uri: &call.uri,
            at: call.range.start(),
            enclosing_body: call.enclosing_body,
        };
        for candidate in &call.resolution_candidates {
            let mut current = normalise_qualified_name(candidate);
            for _ in 0..MAX_COMMAND_NAME_HOPS {
                let Some(next) = self.imported_from(&current, site, imports) else {
                    break;
                };
                current = next;
                if self.defines_command(&current) {
                    return current.trim_start_matches("::") == qualified.trim_start_matches("::");
                }
            }
            if self.workspace_command_exists(candidate) {
                return false;
            }
        }
        false
    }

    /// The command that the import of `name` alive at `call` was made from.
    fn imported_from(
        &self,
        name: &str,
        call: CallSite<'_>,
        imports: &WildcardImportIndex<'_>,
    ) -> Option<String> {
        let (ns, tail) = key_holder_and_tail(name);
        if let Some(source_ns) = self.import_hop(ns, tail, call, imports) {
            return Some(qualify(&source_ns, tail));
        }
        if self.defines_command(name) {
            return None;
        }
        self.live_command_links()
            .into_iter()
            .filter(|link| normalise_qualified_name(&link.linked_qname) == name)
            .find_map(|link| {
                let gate = link.import_gate.as_ref()?;
                imports
                    .alias_live_at(ns, &gate.source_ns, tail, gate.site(&link.uri), call)
                    .then(|| qualify(&gate.source_ns, tail))
            })
    }

    /// The `namespace export` words that spell `name` in one of `namespaces`,
    /// or the pattern through which one of them exports `name` and not
    /// `new_name`.
    ///
    /// # Errors
    ///
    /// The namespace and the pattern, when no other pattern of the namespace
    /// exports `new_name`. `provides` takes a namespace and a document.
    pub fn export_words_after_rename<'a>(
        &'a self,
        namespaces: &HashSet<String>,
        (name, new_name): (&str, &str),
        provides: impl Fn(&str, &str) -> bool,
    ) -> Result<Vec<(&'a str, Span)>, (String, String)> {
        let mut words = Vec::new();
        for ns in namespaces {
            let mut lost = None;
            let mut kept = false;
            for export in self.namespace_exports().filter(|export| {
                normalise_qualified_name(&export.ns) == *ns
                    && !export.clears
                    && provides(ns, &export.uri)
            }) {
                let literal = names_one_command(&export.pattern);
                if literal && export.pattern == name {
                    words.push((export.uri.as_str(), export.range));
                    kept = true;
                } else if export.matches(new_name) {
                    kept = true;
                } else if export.matches(name) {
                    lost = Some(export.pattern.clone());
                }
            }
            if let Some(pattern) = lost
                && !kept
            {
                return Err((ns.clone(), pattern));
            }
        }
        Ok(words)
    }

    /// A document that forgets the import of `name` by its name.
    #[must_use]
    pub fn forgets_by_name(&self, namespaces: &HashSet<String>, name: &str) -> Option<&str> {
        self.namespace_forgets()
            .find(|forget| {
                let ns = forget.source_ns.as_deref().unwrap_or(&forget.ns);
                forget.pattern == name && namespaces.contains(&normalise_qualified_name(ns))
            })
            .map(|forget| forget.uri.as_str())
    }

    /// Whether `ns` already has a command `name`, built-in ones included.
    #[must_use]
    pub fn name_taken_in(&self, uri: &str, ns: &str, name: &str) -> bool {
        let destination = qualify(ns, name);
        self.workspace_command_exists(&destination)
            || self
                .registry_for(uri)
                .is_some_and(|registry| registry.declares_command_at(&destination))
    }
}
