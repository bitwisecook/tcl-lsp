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

//! Source-ordered workspace class records backed by retained analysis.

use crate::workspace_records::WorkspaceMethod;
use tcl_binding::command_binding::ir::MethodKind;
use tcl_binding::declarations::MethodDef;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_diagnostics::analyser::class_hierarchy::class_method_of_instances;
use tcl_lexer::Span;
use tcl_model::class_members::{MemberRetractionRecord, MemberSide};
use tcl_registry::definer::DeclaredMemberVisibility;
use tcl_registry::facts::FactView;

/// One class definition recorded in the workspace index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceClass {
    /// The whole record, for a document that checks an instance of this class.
    pub record: std::sync::Arc<tcl_binding::declarations::ClassDef>,
    /// Genuine original class publication owner; metadata reports supply none.
    pub original_declaration:
        Option<tcl_binding::signature_scan::original_name::SourceOriginalNameOccurrence>,
    /// Exact original own-table member declarations and effects from that owner.
    pub original_members: Option<tcl_binding::declarations::OriginalSourceMemberLedger>,
    /// Completed Logical source membership, independent of original Native ledgers.
    pub logical_declaration: Option<tcl_binding::declarations::LogicalSourceClassDeclaration>,
    /// Original relation operands and receiver-specific effects from that owner.
    pub original_relations: Option<tcl_binding::declarations::OriginalSourceClassRelationLedger>,
    /// Original object-command publication and relation lookup receipts.
    pub source_name: Option<tcl_binding::signature_scan::scope::SignatureSourceCommand>,
    /// Whether declaration reports collide across distinct retained source slots.
    pub source_name_ambiguous: bool,
    /// Original caller contexts for superclass and mixin name lookups.
    pub relation_lookups: std::collections::HashMap<
        String,
        Option<tcl_binding::signature_scan::scope::SignatureSourceLookup>,
    >,
    /// Document the class is defined in.
    pub uri: String,
    /// Simple (tail) name.
    pub name: String,
    /// Fully-qualified name.
    pub qualified_name: String,
    /// Byte span of the class's name token.
    pub name_span: Span,
    /// Declared superclass names (as written), for cross-file type
    /// hierarchy (subtype resolution).
    pub superclasses: Vec<String>,
    /// Declared class-level mixin names (as written).
    pub mixins: Vec<String>,
    /// The methods this record *directly defines* — the typed method table:
    /// each entry carries its receiver kind and its
    /// **effective export state** at the end of this record's body, so
    /// cross-file dispatch can honour `TclOO` visibility instead of treating
    /// every name as callable.  Spans aren't stored — the server
    /// re-analyses each family member's document to collect the precise
    /// decl / call sites.
    pub methods: Vec<WorkspaceMethod>,
    /// Methods this record explicitly `export`s **on the instance side** (an
    /// `oo::define` extension stub can flip visibility on a class defined
    /// elsewhere).
    pub exports: Vec<String>,
    /// Methods this record explicitly `unexport`s on the instance side.
    pub unexports: Vec<String>,
    /// Members this record explicitly `self export`s — the **class-object**
    /// side's counterpart of [`Self::exports`], from
    /// [`tcl_binding::declarations::ClassDef::class_exports`].
    ///
    /// Its own channel because the instance-side pair is the instance-side
    /// record by contract: a `self unexport m` folded into `exports`/`unexports`
    /// would flip an identically-named *instance* method the wrapper never
    /// touched.  Without a channel of its own the flip would not travel at
    /// all, leaving `b.tcl`'s class-command dispatch advertising a member
    /// that `::C m` rejects with `unknown method "m"`.
    ///
    /// Read by `WorkspaceIndex::class_method_dispatch_chain` under the same
    /// union rule, and carrying the same unordered-cross-file caveat, as the
    /// instance-side pair and [`Self::retracted_members`]: true load order is
    /// not knowable from the index, so any exporting record keeps the member
    /// dispatchable.
    pub class_exports: Vec<String>,
    /// Members this record explicitly `self unexport`s — see
    /// [`Self::class_exports`].
    pub class_unexports: Vec<String>,
    /// Members this record **retracts** (`deletemethod` / `renamemethod`)
    /// without declaring them itself — the cross-document tombstones of
    /// [`tcl_binding::declarations::ClassDef::retracted_members`].
    ///
    /// A `via_define` stub in another file has no local method table to remove
    /// from, so without these the workspace keeps advertising a method that
    /// sourcing the extension deletes. Applied as an
    /// unordered fact, the mirror of the way a cross-file `oo::define ::C {
    /// method extra … }` is an unordered addition: cross-file load order is not
    /// knowable from the index, and a retraction of a member the *same*
    /// document declares never becomes a tombstone in the first place.
    pub retracted_members: Vec<MemberRetractionRecord>,
    /// `true` when this record is a cross-file `oo::define` extension stub
    /// rather than the class's own `oo::class create` site (see
    /// [`tcl_binding::declarations::ClassDef::via_define`]).  Go-to-definition
    /// prefers a real creation site over a stub.
    pub via_define: bool,
    /// The definer command as written (`"oo::class"`, `"snit::type"`,
    /// `"itcl::class"`, …) — see
    /// [`tcl_binding::declarations::ClassDef::metaclass`].  Lets a cross-file
    /// consumer tell [incr Tcl]'s class-scoped `proc` (dispatched as a
    /// single `::`-qualified identifier) apart from a `TclOO`
    /// `classmethod` / snit `typemethod` (dispatched as two bare words)
    /// without a local `ClassDef` to ask.
    pub metaclass: String,
    /// Descriptor family selected from this record's actual analysis input and
    /// Registry at publication. This is metadata, not native class identity.
    definer_family: Option<tcl_registry::definer::DefinerFamily>,
    /// Semantic facts selected independently of the family's display identity.
    definer_profile: Option<tcl_registry::definer::ObjectSystemProfile>,
    /// Whether this class's **own command** constructs an instance from a
    /// bare unrecognised word and yields its name — see
    /// [`tcl_binding::declarations::ClassDef::class_command_fallback`] (Tk's
    /// `::tk::IconList .il`).
    ///
    /// Carried across the document boundary because the proof lives on the
    /// class's *metaclass*, which a consuming document need never see.
    pub bare_word_construction: bool,
    /// Byte spans of this record's `constructor` name tokens, in declaration
    /// order (`oo::configurable` admits more than one).  Constructors are not
    /// dispatchable members, so they stay out of [`Self::methods`]; they are
    /// carried only so `workspace/symbol` can offer them from an unopened file
    /// the way the per-document outline does.
    pub constructor_spans: Vec<Span>,
    /// Methods `oo::objdefine CLS method …` installs on the class object.
    pub object_methods: Vec<String>,
    /// The mixins and filters on the class object, which see its dispatch
    /// first.
    pub class_object_interceptors: Vec<String>,
    /// The class's instance-side filters.
    pub filters: Vec<String>,
}

impl WorkspaceClass {
    /// Whether this record's definer dispatches its class-scoped members as
    /// a single `::`-qualified identifier (`Factory::make`) rather than the
    /// two-word `Factory make` shape — true for [incr Tcl] only.  Registry
    /// facts retained from the actual definition grammar.
    #[must_use]
    pub const fn is_itcl(&self, _dialect: &'static tcl_dialect::DialectProfile) -> bool {
        match self.definer_profile {
            Some(profile) => profile.class_procedures_are_qualified(),
            None => false,
        }
    }

    /// Retained semantic profile, independently of callable class identity.
    #[must_use]
    pub const fn definer_profile(&self) -> Option<tcl_registry::definer::ObjectSystemProfile> {
        self.definer_profile
    }

    /// Retained descriptor family, independently of callable class or method
    /// identity. Unknown does not establish a different dispatch family.
    #[must_use]
    pub const fn definer_family(&self) -> Option<tcl_registry::definer::DefinerFamily> {
        self.definer_family
    }

    /// Whether this record directly defines `name` (any receiver kind).
    #[must_use]
    pub fn defines_method(&self, name: &str) -> bool {
        self.methods.iter().any(|m| m.name == name)
    }

    /// Whether a `renamemethod` recorded on this record makes `name` a member
    /// of the class — the **arrival** half of the tombstone channel.
    ///
    /// A cross-file `oo::define ::C { renamemethod old new }` declares no
    /// member of its own (the params / body / visibility stay in the defining
    /// file's record), so `defines_method` is `false` for `new` on every
    /// record of the class.  Without this the member simply disappears at the
    /// workspace tier: `old` is correctly tombstoned and `new` is nowhere.
    #[must_use]
    pub fn arrives_method(&self, name: &str) -> bool {
        self.retracted_members
            .iter()
            .any(|r| r.arrival.as_deref() == Some(name))
    }

    /// The member name that arrives as `name` on `side`, per a `renamemethod`
    /// recorded on this record — the source whose `MethodDef` the workspace
    /// join re-keys.
    #[must_use]
    pub fn arrival_source(&self, name: &str, side: MemberSide) -> Option<&str> {
        self.retracted_members
            .iter()
            .find(|r| r.arrival.as_deref() == Some(name) && r.side == side)
            .map(|r| r.member.as_str())
    }

    /// The typed record for the *instance-receiver* method `name`
    /// (an ordinary `method` or a `forward`), if this record defines one.
    #[must_use]
    pub fn instance_method(&self, name: &str) -> Option<&WorkspaceMethod> {
        self.methods
            .iter()
            .find(|m| m.name == name && m.kind != MethodKind::ClassMethod.as_str())
    }

    /// The typed record for the *class-receiver* member `name` — a
    /// `classmethod` / `self method` / snit `typemethod` — if this record
    /// defines one.  The counterpart of [`Self::instance_method`].
    #[must_use]
    pub fn class_method(&self, name: &str) -> Option<&WorkspaceMethod> {
        self.methods
            .iter()
            .find(|m| m.name == name && m.kind == MethodKind::ClassMethod.as_str())
    }

    /// The class method that this record's instances run for `name`.
    #[must_use]
    pub fn class_method_of_instances(&self, name: &str) -> Option<&WorkspaceMethod> {
        self.class_method(name)
            .filter(|method| method.answers_instances)
    }
}

/// The definition-body grammar of the family that declared `class`, from the
/// analysis's own registry.
#[must_use]
pub fn class_definition_grammar(
    analysis: &AnalysisResult,
    class: &tcl_binding::declarations::ClassDef,
) -> Option<&'static tcl_registry::definer::DefinitionBodyGrammar> {
    class_family_registry(analysis)?
        .get(&class.metaclass)?
        .definition_body
}

/// The retained registry used by a class source query.
#[must_use]
pub fn class_family_registry(analysis: &AnalysisResult) -> Option<FactView<'_>> {
    if analysis.analysis_context_unavailable.is_some() {
        return None;
    }
    let input = analysis.resolved_input.as_ref()?;
    if !analysis
        .retained_command_realm()?
        .matches_resolved_analysis_input(input)
    {
        return None;
    }
    analysis.resolved_registry()
}

/// Collect `items` into source order by the span `key` reports, so a
/// `HashMap`-valued analyser table lands in the index deterministically
/// instead of in the process's random hash order.
#[must_use]
pub fn sorted_by_span<'a, T, I, F>(items: I, key: F) -> Vec<&'a T>
where
    I: IntoIterator<Item = &'a T>,
    F: Fn(&T) -> Span,
{
    let mut out: Vec<&T> = items.into_iter().collect();
    out.sort_by_key(|item| {
        let span = key(item);
        (span.start(), span.end())
    });
    out
}

/// The names of a `HashSet`-valued analyser table, in a stable order.  See
/// [`sorted_by_span`] for why the source order matters.
fn sorted_names(names: &std::collections::HashSet<String>) -> Vec<String> {
    let mut out: Vec<String> = names.iter().cloned().collect();
    out.sort();
    out
}

/// The names of the methods `oo::objdefine` installs on the object of `class`.
fn class_object_methods(analysis: &AnalysisResult, class: &str) -> Vec<String> {
    let mut names: Vec<String> = analysis
        .object_methods
        .iter()
        .flat_map(|(object, records)| records.iter().map(move |record| (object, record)))
        .filter(|(object, record)| {
            let namespace = crate::call_resolution::namespace_context_at(
                &analysis.global_scope,
                record.objdefine_offset,
                &analysis.namespace_overrides,
            );
            tcl_syntax::naming::command_resolution_candidates_from_namespace_keys::<&str>(
                &namespace,
                &[],
                object,
            )
            .iter()
            .find(|name| analysis.all_classes.contains_key(*name))
            .is_some_and(|name| name == class)
        })
        .map(|(_, record)| record.def.name.clone())
        .collect();
    names.sort_unstable();
    names
}

fn workspace_method(method: &MethodDef, kind: &str) -> WorkspaceMethod {
    WorkspaceMethod {
        name: method.name.clone(),
        kind: kind.to_owned(),
        exported: method.visibility == DeclaredMemberVisibility::Public.as_str(),
        private: method.visibility == DeclaredMemberVisibility::Private.as_str(),
        is_self_method: method.is_self_method,
        answers_instances: false,
        name_span: method.name_span,
    }
}

/// Lift one document's class definitions, each with its members flattened
/// into one source-ordered [`WorkspaceMethod`] list (instance methods
/// first, then the class-side ones).
pub fn workspace_classes<'a>(
    uri: &'a str,
    analysis: &'a AnalysisResult,
) -> impl Iterator<Item = WorkspaceClass> + 'a {
    let mut classes: Vec<_> = analysis
        .all_classes
        .values()
        .map(|class_def| {
            let mut originals = analysis.original_class_declarations().filter(|original| {
                !class_def.source_name_ambiguous.is_observed()
                    && class_def.source_name.as_ref() == Some(original.name())
                    && class_def.name_span == original.metadata().name_span
            });
            let original = originals.next().filter(|_| originals.next().is_none());
            (class_def, original)
        })
        .collect();
    for original in analysis.original_class_declarations() {
        if !classes.iter().any(|(_, candidate)| {
            candidate.is_some_and(|candidate| {
                candidate.original_occurrence() == original.original_occurrence()
            })
        }) {
            classes.push((original.metadata(), Some(original)));
        }
    }
    classes.extend(
        analysis
            .external_class_contributions
            .values()
            .map(|contribution| (contribution, None)),
    );
    classes.sort_by_key(|(class_def, _)| (class_def.name_span.start(), class_def.name_span.end()));
    classes.into_iter().map(move |(class_def, original)| {
        let methods: Vec<WorkspaceMethod> =
            sorted_by_span(class_def.methods.values(), |m| m.name_span)
                .into_iter()
                .map(|m| workspace_method(m, m.kind.as_str()))
                .chain(
                    sorted_by_span(class_def.class_methods.values(), |m| m.name_span)
                        .into_iter()
                        .map(|m| WorkspaceMethod {
                            answers_instances: class_method_of_instances(class_def, &m.name)
                                .is_some(),
                            ..workspace_method(m, MethodKind::ClassMethod.as_str())
                        }),
                )
                .collect();
        let grammar = class_definition_grammar(analysis, class_def);
        WorkspaceClass {
            record: std::sync::Arc::new(class_def.clone()),
            logical_declaration: analysis
                .logical_source_class_declaration(class_def)
                .cloned(),
            original_declaration: original.map(|original| original.original_occurrence().clone()),
            original_members: original
                .map(|original| original.metadata().original_members.clone())
                .or_else(|| {
                    analysis
                        .allows_retained_logical_declaration_advice()
                        .then(|| class_def.original_members.clone())
                }),
            original_relations: original
                .map(|original| original.metadata().original_relations.clone()),
            source_name: class_def.source_name.clone(),
            source_name_ambiguous: class_def.source_name_ambiguous.is_observed(),
            relation_lookups: class_def.relation_lookups.clone(),
            uri: uri.to_owned(),
            name: class_def.name.clone(),
            qualified_name: class_def.qualified_name.clone(),
            name_span: class_def.name_span,
            superclasses: class_def.superclasses.clone(),
            mixins: class_def.mixins.clone(),
            methods,
            exports: sorted_names(&class_def.exports),
            unexports: sorted_names(&class_def.unexports),
            class_exports: sorted_names(&class_def.class_exports),
            class_unexports: sorted_names(&class_def.class_unexports),
            retracted_members: class_def.retracted_members.clone(),
            via_define: class_def.via_define,
            metaclass: class_def.metaclass.clone(),
            definer_family: grammar.map(|grammar| grammar.family),
            definer_profile: grammar.map(|grammar| grammar.profile),
            bare_word_construction: class_def.class_command_fallback.constructs_named_instance(),
            constructor_spans: class_def.constructors.iter().map(|c| c.name_span).collect(),
            object_methods: class_object_methods(analysis, &class_def.qualified_name),
            class_object_interceptors: class_def
                .class_filters
                .iter()
                .chain(&class_def.class_object_relations)
                .cloned()
                .collect(),
            filters: class_def.filters.clone(),
        }
    })
}
