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

//! Item tree — offset-stable structural view of a file's declarations.
//!
//! The foundation of per-item incremental analysis
//! (`docs/design/rust/incremental-analysis.md`). Splits a file into *items*
//! (procs, classes, methods, namespaces, aliases, ensembles) whose identity is
//! a **stable name + kind**, never a source position — so inserting blank lines
//! above a proc leaves its [`ItemId`] unchanged and a later memoised
//! `item_analysis` is a cache hit.
//!
//! ## Firewall shape
//!
//! - [`ItemSig`] is an item's *signature* (name, namespace, params, name span):
//!   the cross-item-relevant header. [`ItemTree`] carries one [`Item`] per
//!   declaration with its signature plus its body span.
//! - [`FileDecls`] is the aggregate the cross-item passes read: the set of
//!   declared procs / classes / aliases / ensembles + the namespace tree. A
//!   body-only edit leaves every signature equal, so `FileDecls` is unchanged
//!   and salsa early-cutoff fires on the dependent cross-item queries.
//!
//! ## Correctness anchor
//!
//! Reproducing the analyser's namespace-aware item detection with a *separate*
//! walker is exactly the work the design backs with the differential fuzzer +
//! full-rebuild fallback (see the experiments doc: `signature_scan` already
//! diverges from `analyse` on dynamic `${…}` names and body-nested procs). So
//! the item tree is built from the **authoritative [`AnalysisResult`]** the
//! analyser already produces from the CST — it therefore *cannot* diverge from
//! `analyse`. The [`FileDecls`] corpus gate (`tcl-lsp-db`'s
//! `file_decls_corpus` test) is the permanent guard that would protect a swap
//! to a cheap, independent CST extractor, where it becomes load-bearing
//! alongside the fuzzer.

use std::collections::{BTreeSet, HashSet};

use tcl_lexer::Span;

use tcl_binding::signature_scan::formal_count::SourceFormalCount;
use tcl_model::procedure::ParamDef;
use tcl_model::procedure::SourceFormalCountProjection;

use super::types::{AnalysisResult, Scope};
use tcl_model::scope::ScopeKind;

/// What kind of declaration an [`Item`] is.
///
/// The discriminant participates in [`ItemId`] so a proc and a namespace that
/// happen to share a qualified name (Tcl allows it) stay distinct items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemKind {
    /// A `proc` definition.
    Proc,
    /// A `TclOO` / itcl class definition.
    Class,
    /// A method / constructor / destructor inside a class body.
    Method,
    /// A `namespace eval` scope.
    Namespace,
    /// An `interp alias` recorded for command resolution.
    Alias,
    /// A namespace marked by `namespace ensemble create`.
    Ensemble,
}

/// Offset-stable identity of an [`Item`].
///
/// `key` is the fully-qualified name (procs / classes / namespaces / aliases /
/// ensembles) or, for methods, a `class-qualified-name + kind + name`
/// composite so the identity survives offset shifts and method reordering.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId {
    /// Declaration kind.
    pub kind: ItemKind,
    /// Stable name key (see type docs).
    pub key: String,
}

impl ItemId {
    fn new(kind: ItemKind, key: impl Into<String>) -> Self {
        Self {
            kind,
            key: key.into(),
        }
    }
}

/// Body-free projection of an independently retained source declaration.
/// Exact publication geometry remains distinct from the UI item identifier.
/// This header supplies no command existence or temporal installation proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDeclarationSignature {
    kind: ItemKind,
    name: tcl_binding::signature_scan::scope::SignatureSourceCommand,
    declaration_offset: u32,
    name_span: Span,
    params: Vec<ParamDef>,
    params_computed: bool,
    formal_count: SourceFormalCountProjection,
}

impl SourceDeclarationSignature {
    /// Project the independently retained original procedure declaration.
    /// The header grants neither installed identity nor entered arguments.
    #[must_use]
    pub fn from_original_procedure(
        record: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
            tcl_binding::declarations::ProcDef,
        >,
    ) -> Self {
        let metadata = record.metadata();
        Self {
            kind: ItemKind::Proc,
            name: record.name().clone(),
            declaration_offset: record.declaration_site().offset,
            name_span: metadata.name_span,
            params: metadata.params.clone(),
            params_computed: metadata.params_computed,
            formal_count: metadata.formal_count_projection(),
        }
    }

    fn class(
        record: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
            tcl_binding::declarations::ClassDef,
        >,
    ) -> Self {
        Self {
            kind: ItemKind::Class,
            name: record.name().clone(),
            declaration_offset: record.declaration_site().offset,
            name_span: record.metadata().name_span,
            params: Vec::new(),
            params_computed: false,
            formal_count: SourceFormalCount::Unknown.projection(&[], false),
        }
    }

    /// Source declaration category, independently of a displayed label.
    #[must_use]
    pub fn kind(&self) -> ItemKind {
        self.kind
    }
    /// Retained selected publication bytes and complete policy.
    #[must_use]
    pub fn name(&self) -> &tcl_binding::signature_scan::scope::SignatureSourceCommand {
        &self.name
    }
    /// Original declaration offset, without an identity or edit grant.
    #[must_use]
    pub fn declaration_offset(&self) -> u32 {
        self.declaration_offset
    }
    /// Original reported name extent, without an edit grant.
    #[must_use]
    pub fn name_span(&self) -> Span {
        self.name_span
    }
    /// Parameter advice; native formal binding has its separate typed owner.
    #[must_use]
    pub fn params(&self) -> &[ParamDef] {
        &self.params
    }
    /// Whether the parameter advice is unknown rather than empty.
    #[must_use]
    pub fn params_computed(&self) -> bool {
        self.params_computed
    }
    /// Frozen count metadata from the declaration's actual formal owner.
    /// It carries no source image, activation or argument-binding capability.
    #[must_use]
    pub const fn formal_count_projection(&self) -> SourceFormalCountProjection {
        // naming.database.original-formal-count-header
        // docs/design/analysis/name-resolution-proofs/database-original-formal-count-header.md
        self.formal_count
    }
}

/// An item's signature — the cross-item-relevant header, with no body.
///
/// A body-only edit leaves every `ItemSig` byte-identical, which is what lets
/// the cross-item aggregate queries early-cutoff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSig {
    /// Authentic body-free source header; advisory UI records have none.
    pub original_declaration: Option<SourceDeclarationSignature>,
    /// Retained authored command geometry; report keys supply no native identity.
    pub source_name: Option<tcl_binding::signature_scan::scope::SignatureSourceCommand>,
    /// Independently checked Logical declaration coordinate for conditional
    /// source candidates. This is neither a publication nor an installed target.
    pub logical_source_coordinate: Option<tcl_core_types::ByteCommandSlot>,
    /// Stable identity.
    pub id: ItemId,
    /// Enclosing namespace (`"::"` for the global namespace), or the owning
    /// class qualified name for methods.
    pub namespace: String,
    /// Declared parameters (procs / methods; empty otherwise).
    ///
    /// Empty *and* [`Self::params_computed`] set means "unknown", not "none".
    pub params: Vec<ParamDef>,
    /// The declaration's parameter-list word was **computed**, so its formals
    /// are unmodelled ([`tcl_binding::declarations::ProcDef::params_computed`]).
    ///
    /// Carried on the signature — not just on the analyser record — because
    /// the *cross-file* arity table is built from `ItemSig` alone. Without it,
    /// `proc p [makeargs] {…}` would reach the cross-file check as a proc with
    /// an empty parameter list, i.e. "takes no arguments", and every call to it
    /// from another file would draw a false `E003`.
    pub params_computed: bool,
    /// Body-free count and grammar projected by the genuine formal owner.
    pub formal_count: SourceFormalCountProjection,
    /// Source span of the name token (`Span::new(0, 0)` when the analyser
    /// record carries no name span — e.g. aliases / ensembles).
    pub name_span: Span,
}

/// One declaration: its signature plus the span of its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Signature (header).
    pub sig: ItemSig,
    /// Body span (braces excluded), `None` for bodyless items (aliases /
    /// ensembles).
    pub body_span: Option<Span>,
}

/// The offset-stable item tree for a file: one [`Item`] per declaration,
/// sorted by [`ItemId`] for deterministic equality (the source `HashMap`s the
/// analyser populates have non-deterministic iteration order, which would
/// otherwise defeat salsa value-equality early-cutoff).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemTree {
    /// Items in stable [`ItemId`] order.
    pub items: Vec<Item>,
    /// The user-defined `TclOO` **class factories** this file declares, keyed
    /// by qualified name — what the workspace merges so *another* file's walk
    /// can classify `Meta create Name …`.
    ///
    /// It rides on the item tree because that is already a structure-level,
    /// per-file, memoised product of the same walk: publishing the factories
    /// here costs no extra analysis pass, and a body edit that leaves the
    /// metaclass's `create` override alone leaves this equal, so the
    /// cross-file query early-cutoffs. Behind an `Arc` because the consumer
    /// hands it straight to the analyser.
    pub class_factories: std::sync::Arc<tcl_model::class_factories::ClassFactoryIndex>,
}

/// The aggregate declaration sets the cross-item passes read: the firewall's
/// "signature side". Built from [`ItemSig`]s; deterministic via `BTreeSet`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileDecls {
    /// Every independently retained original procedure/class header. Equal
    /// display names and repeated publications remain distinct records.
    pub original_declarations: Vec<SourceDeclarationSignature>,
    /// Qualified names of every `proc`.
    pub procs: BTreeSet<String>,
    /// Qualified names of every class.
    pub classes: BTreeSet<String>,
    /// Qualified names of every recorded command alias.
    pub aliases: BTreeSet<String>,
    /// Namespaces marked as ensembles.
    pub ensembles: BTreeSet<String>,
    /// Every namespace in the file's namespace tree.
    pub namespaces: BTreeSet<String>,
}

/// Enclosing namespace of a fully-qualified name (`"::ns::foo"` → `"::ns"`,
/// `"::foo"` → `"::"`).
fn enclosing_namespace(qualified: &str) -> String {
    let (holder, _) = tcl_syntax::naming::key_holder_and_tail(qualified);
    if holder.is_empty() {
        "::".to_string()
    } else {
        holder.to_string()
    }
}

/// Join a namespace prefix with a (possibly absolute) child name, mirroring the
/// absolute-reset rule the analyser's `command_resolution_namespace` uses.
fn join_ns(prefix: &str, name: &str) -> String {
    tcl_syntax::naming::qualify(prefix, name)
}

/// Walk the scope tree collecting every namespace's qualified name.
fn collect_namespaces(scope: &Scope, prefix: &str, out: &mut BTreeSet<String>) {
    for child in &scope.children {
        match child.kind {
            ScopeKind::Namespace => {
                let q = join_ns(prefix, &child.name);
                collect_namespaces(child, &q, out);
                out.insert(q);
            }
            // Proc / method / uplevel bodies can still contain `namespace
            // eval`; keep the enclosing prefix and keep descending.
            _ => collect_namespaces(child, prefix, out),
        }
    }
}

impl ItemTree {
    /// Build the item tree from the authoritative [`AnalysisResult`] plus the
    /// analyser's `ensemble_namespaces` set (which lives on the `Analyser`, not
    /// the result). See the module docs for why the tree anchors to `analyse`.
    #[must_use]
    pub fn from_analysis(result: &AnalysisResult, ensembles: &HashSet<String>) -> Self {
        // naming.database.original-formal-count-header
        // docs/design/analysis/name-resolution-proofs/database-original-formal-count-header.md
        let mut items: Vec<Item> = Vec::new();

        let original_procs = result.original_procedure_declarations().map(|record| {
            (
                &record.metadata().qualified_name,
                record.metadata(),
                Some(SourceDeclarationSignature::from_original_procedure(record)),
            )
        });
        // Full metadata equality only suppresses the duplicate UI projection.
        // It does not issue original provenance for an advisory record.
        let advisory_procs = result
            .all_procs
            .iter()
            .filter(|(_, metadata)| {
                !result
                    .original_procedure_declarations()
                    .any(|record| record.metadata() == *metadata)
            })
            .map(|(qualified, metadata)| (qualified, metadata, None));
        for (qualified, proc, original_declaration) in original_procs.chain(advisory_procs) {
            let logical = result.logical_source_procedure_declaration(proc);
            let formal_count = logical.map_or_else(
                || proc.formal_count_projection(),
                |declaration| {
                    declaration
                        .formal_count_projection()
                        .unwrap_or_else(|| SourceFormalCount::Unknown.projection(&[], false))
                },
            );
            items.push(Item {
                sig: ItemSig {
                    logical_source_coordinate: logical.and_then(tcl_binding::declarations::LogicalSourceProcedureDeclaration::source_candidate_coordinate),
                    original_declaration,
                    source_name: proc.source_name.clone(),
                    id: ItemId::new(ItemKind::Proc, qualified.clone()),
                    namespace: enclosing_namespace(qualified),
                    params: proc.params.clone(),
                    params_computed: proc.params_computed,
                    formal_count,
                    name_span: proc.name_span,
                },
                body_span: Some(proc.body_span),
            });
        }

        Self::push_class_items(result, &mut items);

        for qualified in result.command_aliases.keys() {
            items.push(Item {
                sig: ItemSig {
                    logical_source_coordinate: None,
                    original_declaration: None,
                    source_name: None,
                    id: ItemId::new(ItemKind::Alias, qualified.clone()),
                    namespace: enclosing_namespace(qualified),
                    params: Vec::new(),
                    params_computed: false,
                    formal_count: SourceFormalCount::Unknown.projection(&[], false),
                    name_span: Span::new(0, 0),
                },
                body_span: None,
            });
        }

        for ns in ensembles {
            items.push(Item {
                sig: ItemSig {
                    logical_source_coordinate: None,
                    original_declaration: None,
                    source_name: None,
                    id: ItemId::new(ItemKind::Ensemble, ns.clone()),
                    namespace: ns.clone(),
                    params: Vec::new(),
                    params_computed: false,
                    formal_count: SourceFormalCount::Unknown.projection(&[], false),
                    name_span: Span::new(0, 0),
                },
                body_span: None,
            });
        }

        Self::push_namespace_items(result, &mut items);

        // Deterministic order so `ItemTree` value-equality is stable across the
        // analyser's non-deterministic `HashMap` iteration order.
        items.sort_by(|a, b| {
            a.sig
                .id
                .cmp(&b.sig.id)
                .then(a.sig.name_span.start().cmp(&b.sig.name_span.start()))
                .then(a.sig.name_span.end().cmp(&b.sig.name_span.end()))
        });
        Self {
            items,
            class_factories: std::sync::Arc::new(result.class_factories()),
        }
    }

    fn push_class_items(result: &AnalysisResult, items: &mut Vec<Item>) {
        let original_classes = result.original_class_declarations().map(|record| {
            (
                &record.metadata().qualified_name,
                record.metadata(),
                Some(SourceDeclarationSignature::class(record)),
            )
        });
        let advisory_classes = result
            .all_classes
            .iter()
            .filter(|(_, metadata)| {
                !result
                    .original_class_declarations()
                    .any(|record| record.metadata() == *metadata)
            })
            .map(|(qualified, metadata)| (qualified, metadata, None));
        for (qualified, class, original_declaration) in original_classes.chain(advisory_classes) {
            items.push(Item {
                sig: ItemSig {
                    logical_source_coordinate: result.logical_source_class_declaration(class)
                        .and_then(tcl_binding::declarations::LogicalSourceClassDeclaration::source_candidate_coordinate).cloned(),
                    source_name: original_declaration
                        .as_ref()
                        .map(|header| header.name().clone()),
                    original_declaration,
                    id: ItemId::new(ItemKind::Class, qualified.clone()),
                    namespace: enclosing_namespace(qualified),
                    params: Vec::new(),
                    params_computed: false,
                    formal_count: SourceFormalCount::Unknown.projection(&[], false),
                    name_span: class.name_span,
                },
                body_span: Some(class.body_span),
            });
            for method in result_methods(class) {
                items.push(Item {
                    sig: ItemSig {
                        logical_source_coordinate: None,
                        original_declaration: None,
                        source_name: None,
                        id: ItemId::new(ItemKind::Method, method.key),
                        namespace: qualified.clone(),
                        params: method.params,
                        params_computed: method.params_computed,
                        formal_count: method.formal_count,
                        name_span: method.name_span,
                    },
                    body_span: Some(method.body_span),
                });
            }
        }
    }

    fn push_namespace_items(result: &AnalysisResult, items: &mut Vec<Item>) {
        let mut namespaces = BTreeSet::new();
        collect_namespaces(&result.global_scope, "::", &mut namespaces);
        for ns in &namespaces {
            items.push(Item {
                sig: ItemSig {
                    logical_source_coordinate: None,
                    original_declaration: None,
                    source_name: None,
                    id: ItemId::new(ItemKind::Namespace, ns.clone()),
                    namespace: enclosing_namespace(ns),
                    params: Vec::new(),
                    params_computed: false,
                    formal_count: SourceFormalCount::Unknown.projection(&[], false),
                    name_span: Span::new(0, 0),
                },
                body_span: None,
            });
        }
    }

    /// The signatures of every item, in stable [`ItemId`] order. This is the
    /// `item_sig*` projection of the design's query graph — the firewall's
    /// cross-item-relevant input.
    #[must_use]
    pub fn sigs(&self) -> Vec<ItemSig> {
        self.items.iter().map(|it| it.sig.clone()).collect()
    }

    /// Aggregate the declaration sets the cross-item passes read.
    #[must_use]
    pub fn file_decls(&self) -> FileDecls {
        FileDecls::from_sigs(self.items.iter().map(|it| &it.sig))
    }
}

impl FileDecls {
    /// Aggregate declaration sets from item signatures — the design's
    /// `file_decls ← item_sig*` edge. Body-independent: a body-only edit leaves
    /// every `ItemSig` equal, so `FileDecls` is unchanged.
    pub fn from_sigs<'a>(sigs: impl IntoIterator<Item = &'a ItemSig>) -> Self {
        let mut decls = FileDecls::default();
        for sig in sigs {
            if let Some(header) = &sig.original_declaration {
                decls.original_declarations.push(header.clone());
            }
            match sig.id.kind {
                ItemKind::Proc => {
                    decls.procs.insert(sig.id.key.clone());
                }
                ItemKind::Class => {
                    decls.classes.insert(sig.id.key.clone());
                }
                ItemKind::Alias => {
                    decls.aliases.insert(sig.id.key.clone());
                }
                ItemKind::Ensemble => {
                    decls.ensembles.insert(sig.id.key.clone());
                }
                ItemKind::Namespace => {
                    decls.namespaces.insert(sig.id.key.clone());
                }
                ItemKind::Method => {}
            }
        }
        decls
    }
}

/// A flattened method record (one per method / class-method / constructor /
/// destructor) with a stable composite key.
struct FlatMethod {
    key: String,
    name_span: Span,
    body_span: Span,
    params: Vec<ParamDef>,
    params_computed: bool,
    formal_count: SourceFormalCountProjection,
}

/// Flatten a class's methods into stable-keyed [`FlatMethod`]s. Constructors
/// are ordinal-keyed because `oo::configurable` allows several.
fn result_methods(class: &tcl_binding::declarations::ClassDef) -> Vec<FlatMethod> {
    let cq = &class.qualified_name;
    let mut out = Vec::new();
    for (name, m) in &class.methods {
        out.push(FlatMethod {
            key: tcl_model::class_members::class_member_key(cq, name, false),
            name_span: m.name_span,
            body_span: m.body_span,
            params: m.params.clone(),
            params_computed: m.params_computed,
            formal_count: m.formal_count_projection(),
        });
    }
    for (name, m) in &class.class_methods {
        out.push(FlatMethod {
            key: tcl_model::class_members::class_member_key(cq, name, true),
            name_span: m.name_span,
            body_span: m.body_span,
            params: m.params.clone(),
            params_computed: m.params_computed,
            formal_count: m.formal_count_projection(),
        });
    }
    for (i, m) in class.constructors.iter().enumerate() {
        out.push(FlatMethod {
            key: format!("{cq}::constructor::{i}"),
            name_span: m.name_span,
            body_span: m.body_span,
            params: m.params.clone(),
            params_computed: m.params_computed,
            formal_count: m.formal_count_projection(),
        });
    }
    if let Some(m) = &class.destructor {
        out.push(FlatMethod {
            key: format!("{cq}::destructor"),
            name_span: m.name_span,
            body_span: m.body_span,
            params: m.params.clone(),
            params_computed: m.params_computed,
            formal_count: m.formal_count_projection(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enclosing_namespace_cases() {
        assert_eq!(enclosing_namespace("::foo"), "::");
        assert_eq!(enclosing_namespace("::ns::foo"), "::ns");
        assert_eq!(enclosing_namespace("::a::b::foo"), "::a::b");
        assert_eq!(enclosing_namespace("::::::"), ":::");
        assert_eq!(join_ns("::", ":"), ":::");
        assert_eq!(join_ns(":::", ":"), "::::::");
        assert_eq!(join_ns("::", "foo:::"), "::foo::");
    }
}
