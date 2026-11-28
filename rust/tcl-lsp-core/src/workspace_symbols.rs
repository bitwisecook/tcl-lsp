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

//! Workspace-symbols provider.
//!
//! Answers `workspace/symbol` from the [`crate::workspace_index::WorkspaceIndex`]:
//! every proc, class, method, `classmethod`, constructor, and registry
//! symbol-definer definition (a `tcltest::test` case, a `testConstraint`, a
//! `customMatch` mode, an iRules `when EVENT` handler) the **whole workspace**
//! holds, filtered by a query string.
//!
//! This module owns the wire contract — what counts as a workspace symbol,
//! what kind it reports, and how a query matches.  The scan itself is
//! [`crate::workspace_index::WorkspaceIndex::symbols_matching`], which walks
//! the index document by document so that a capped answer is a slice of the
//! workspace rather than a slice of one symbol table.

use tcl_lexer::Span;

use crate::workspace_index::WorkspaceDiagnosticSourceContext;

/// The most symbols one `workspace/symbol` answer carries.
///
/// VS Code re-issues the request on every keystroke in its Ctrl+T box, and a
/// short query matches most of a large workspace — on the order of 100 000
/// symbols on tcllib, none of which a picker can usefully show.  The cap is
/// applied *while scanning the index*, so it bounds the work and not merely
/// the payload.
pub const MAX_WORKSPACE_SYMBOL_RESULTS: usize = 1000;

/// Workspace-symbol kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceSymbolKind {
    /// User-defined `proc`.
    Function,
    /// `TclOO` class.
    Class,
    /// `TclOO` instance / class method.
    Method,
    /// A Registry-selected named property declaration.
    Property,
    /// `TclOO` constructor — a member method whose role is
    /// instance construction.
    Constructor,
    /// A named definition from a registry symbol-definer command — a
    /// `tcltest::test` case.
    Test,
    /// A named `tcltest::testConstraint` — a boolean test condition.
    Constant,
    /// A named `tcltest::customMatch` mode — a custom result matcher.
    Operator,
    /// An iRules `when EVENT { … }` event handler.
    Event,
}

impl From<tcl_registry::DefinedSymbolKind> for WorkspaceSymbolKind {
    /// Map a registry outline category to its workspace-symbol kind.
    fn from(kind: tcl_registry::DefinedSymbolKind) -> Self {
        match kind {
            tcl_registry::DefinedSymbolKind::Test => Self::Test,
            tcl_registry::DefinedSymbolKind::Constraint => Self::Constant,
            tcl_registry::DefinedSymbolKind::Matcher => Self::Operator,
            tcl_registry::DefinedSymbolKind::Event => Self::Event,
        }
    }
}

/// Source-owned location for a Logical workspace-symbol report candidate.
///
/// The query label remains presentation only. This receipt retains the exact
/// indexed document image/configuration/Registry context and original span so
/// the server can refuse to map that span through different source bytes. It
/// grants no Native identity, lookup, execution or edit authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalWorkspaceSymbolSource {
    uri: String,
    context: WorkspaceDiagnosticSourceContext,
    span: Span,
    document_revision: u64,
}

impl LogicalWorkspaceSymbolSource {
    /// Capture one report span from the selected Logical document context.
    #[must_use]
    pub(crate) fn capture(
        uri: impl Into<String>,
        context: &WorkspaceDiagnosticSourceContext,
        span: Span,
        document_revision: u64,
    ) -> Option<Self> {
        let uri = uri.into();
        let image = context.image();
        (!uri.is_empty()
            && !context.uses_original_names()
            && span.start() <= span.end()
            && (span.end() as usize) <= image.bytes().len())
        .then_some(Self {
            uri,
            context: context.clone(),
            span,
            document_revision,
        })
    }

    /// Independent URI owner; equal bytes never merge different documents.
    #[must_use]
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// Exact indexed byte span owned by the retained report source.
    #[must_use]
    pub const fn span(&self) -> Span {
        self.span
    }

    /// Index revision captured with this report source.
    #[must_use]
    pub const fn document_revision(&self) -> u64 {
        self.document_revision
    }

    /// Whether the source read still names this exact retained Logical image.
    #[must_use]
    pub fn matches_source(&self, uri: &str, source: &str) -> bool {
        self.uri == uri
            && !self.context.uses_original_names()
            && self.context.image() == &tcl_lexer::SourceImage::document(source)
            && (self.span.end() as usize) <= source.len()
    }
}

/// One entry in a `workspace/symbol` response.
///
/// The location is a byte [`Span`] in `uri`'s source, not an LSP range: a
/// range is computed only at delivery time against the target document's
/// checked current source snapshot. Typed source owners may retain the exact
/// original image for validation, but they do not supply a mutable display
/// buffer or replace the independent URI/provider read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedWorkspaceSymbol {
    /// Document the definition is in.
    pub uri: String,
    /// Display name (unqualified).
    pub name: String,
    /// Container name — the enclosing namespace, or the owning class for a
    /// method or constructor — or `None`.
    pub container_name: Option<String>,
    /// Symbol kind.
    pub kind: WorkspaceSymbolKind,
    /// Byte span of the definition's name token in `uri`'s source.
    pub name_span: Span,
    /// Original source ownership to revalidate before projecting navigation.
    /// None belongs to explicitly logical compatibility records only.
    pub original_location: Option<crate::original_indexed_location::OriginalIndexedSourceLocation>,
    /// Source-owned Logical compatibility location, distinct from Native facts.
    pub logical_source: Option<LogicalWorkspaceSymbolSource>,
}

pub(crate) fn original_symbols(
    uri: &str,
    source: &str,
    analysis: &tcl_compiler::analyser::AnalysisResult,
    context: &crate::workspace_index::WorkspaceDiagnosticSourceContext,
) -> Vec<IndexedWorkspaceSymbol> {
    use crate::original_declaration::{OriginalDeclarationRole, declarations};
    use crate::original_indexed_location::OriginalIndexedSourceLocation;
    let mut symbols = Vec::new();
    if append_vendor_workspace_symbols(uri, source, analysis, context, &mut symbols) {
        return symbols;
    }
    for identity in declarations(uri, source, analysis).unwrap_or_default() {
        let (kind, name, container_name) = match identity.role() {
            OriginalDeclarationRole::Document => continue,
            OriginalDeclarationRole::Procedure => {
                let Some(declaration) = identity.procedure_metadata(analysis) else {
                    continue;
                };
                let (name, container) = command_labels(declaration.name());
                (WorkspaceSymbolKind::Function, name, container)
            }
            OriginalDeclarationRole::Class => {
                let Some(declaration) = identity.class_metadata(analysis) else {
                    continue;
                };
                let (name, container) = command_labels(declaration.name());
                (WorkspaceSymbolKind::Class, name, container)
            }
            OriginalDeclarationRole::Method(_)
            | OriginalDeclarationRole::Property(_)
            | OriginalDeclarationRole::Special(_, _) => {
                let container = identity.class_metadata(analysis).map(|class| {
                    let full =
                        tcl_syntax::naming::native_command_full_name_bytes(class.name().slot());
                    original_label(&full)
                });
                let kind = match identity.role() {
                    OriginalDeclarationRole::Property(_) => WorkspaceSymbolKind::Property,
                    OriginalDeclarationRole::Special(
                        _,
                        tcl_registry::definer::DefinitionSpecialMemberKind::Constructor,
                    ) => WorkspaceSymbolKind::Constructor,
                    _ => WorkspaceSymbolKind::Method,
                };
                let name = identity.input().map_or_else(
                    || identity.label(),
                    |input| tcl_syntax::native_string::resident_name_label(input.bytes()),
                );
                (kind, name, container)
            }
        };
        let Some(location) = OriginalIndexedSourceLocation::from_declaration(context, &identity)
        else {
            continue;
        };
        symbols.push(IndexedWorkspaceSymbol {
            uri: uri.to_owned(),
            name,
            container_name,
            kind,
            name_span: identity.span(),
            original_location: Some(location),
            logical_source: None,
        });
    }
    if let Some(registry) = analysis.resolved_registry() {
        for declaration in analysis.original_symbol_declarations() {
            if !declaration.matches_source(context.image(), context.config())
                || !declaration.matches_registry(registry)
            {
                continue;
            }
            let input = declaration.name_input();
            let name = original_label(input.bytes());
            let Some(location) =
                OriginalIndexedSourceLocation::from_registry_symbol(uri, context, declaration)
            else {
                continue;
            };
            symbols.push(IndexedWorkspaceSymbol {
                uri: uri.to_owned(),
                name,
                container_name: declaration.original_namespace().and_then(|namespace| {
                    (!namespace.is_root()).then(|| namespace.reporting_label())
                }),
                kind: WorkspaceSymbolKind::from(declaration.descriptor().kind),
                name_span: declaration.span(),
                original_location: Some(location),
                logical_source: None,
            });
        }
    }
    symbols
}

fn append_vendor_workspace_symbols(
    uri: &str,
    source: &str,
    analysis: &tcl_compiler::analyser::AnalysisResult,
    context: &crate::workspace_index::WorkspaceDiagnosticSourceContext,
    symbols: &mut Vec<IndexedWorkspaceSymbol>,
) -> bool {
    use crate::original_indexed_location::OriginalIndexedSourceLocation;
    if let Some(cards) = crate::vendor_declaration::declarations(source, analysis) {
        for card in cards {
            let Some(name) = crate::vendor_declaration::source_label(card.input(), card.purpose())
            else {
                continue;
            };
            let kind = if card.procedure_metadata().is_some() {
                WorkspaceSymbolKind::Function
            } else if card.class_metadata().is_some() {
                WorkspaceSymbolKind::Class
            } else if let Some(metadata) = card.symbol_metadata() {
                WorkspaceSymbolKind::from(metadata.kind)
            } else {
                continue;
            };
            let Some(location) =
                OriginalIndexedSourceLocation::from_vendor_declaration(uri, context, &card)
            else {
                continue;
            };
            symbols.push(IndexedWorkspaceSymbol {
                uri: uri.to_owned(),
                name,
                container_name: None,
                kind,
                name_span: card.span(),
                original_location: Some(location),
                logical_source: None,
            });
        }
        return true;
    }
    false
}

fn original_label(bytes: &[u8]) -> String {
    tcl_syntax::native_string::resident_name_label(bytes)
}

fn command_labels(
    command: &tcl_compiler::signature_scan::scope::SignatureSourceCommand,
) -> (String, Option<String>) {
    let name = original_label(command.slot().simple.as_bytes());
    let container = if command.slot().namespace.is_root() {
        None
    } else {
        Some(original_label(
            &tcl_syntax::naming::native_namespace_full_name_bytes(&command.slot().namespace),
        ))
    };
    (name, container)
}

/// Whether `name` satisfies `lower_query`: a case-insensitive substring
/// match, with an empty query matching everything.
pub(crate) fn matches_query(name: &str, lower_query: &str) -> bool {
    if lower_query.is_empty() {
        return true;
    }
    name.to_lowercase().contains(lower_query)
}

/// The enclosing namespace of a qualified name, or `None` when it names a
/// global.
pub(crate) fn namespace_of(qname: &str) -> Option<String> {
    let (holder, _) = tcl_syntax::naming::key_holder_and_tail(qname);
    (!holder.is_empty() && holder != "::").then(|| holder.to_string())
}
