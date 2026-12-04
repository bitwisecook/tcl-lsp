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

//! Namespaces as **navigable symbols** — the one entry point every provider
//! resolves a namespace name through.
//!
//! A namespace is also a *container*: a
//! [`ScopeKind::Namespace`](tcl_model::scope::ScopeKind) node holding
//! variables and procs, and a `Namespace` entry in the document outline.
//! Namespace-name operands resolve through retained analyser occurrences.
//! Original inputs keep selected component geometry and name policy separate
//! from optional display names. Cursor selection verifies the complete source
//! image and configuration before returning a namespace symbol.
//!
//! ## What a namespace's definition is
//!
//! Pinned on tclsh 9.0.4 and 8.6.16, byte-identically:
//!
//! ```text
//! namespace eval ::a { variable x 1 }
//! namespace eval ::a { variable y 2 }
//! namespace exists ::a            -> 1
//! info vars ::a::*                -> ::a::x ::a::y
//! ```
//!
//! Both blocks are the same namespace: the first creates it, the second
//! extends it.  So a namespace has a **set** of declaring sites, not one, and
//! go-to-definition answers with all of them in source order — the same shape
//! find-references takes for a proc declared twice, and the reason
//! [`namespace_declaration_spans`] returns a `Vec`.
//!
//! `namespace eval` is also the **only** declaring form.  A qualified `proc`
//! does *not* create the namespace it names:
//!
//! ```text
//! proc ::nope::gone::p {} {}  -> can't create procedure "::nope::gone::p": unknown namespace
//! set ::brandnew::v 1         -> can't set "::brandnew::v": parent namespace doesn't exist
//! ```
//!
//! which is why [`tcl_registry::Traits::DECLARES_NAMESPACE`] sits on
//! `namespace eval` alone — not on `namespace inscope`, whose argument layout
//! and analyser hook are identical but which requires the namespace to exist.
//!
//! ## Relative names
//!
//! A namespace word roots against the command-resolution namespace in force
//! where it is written, exactly as Tcl resolves it (both interpreters: inside
//! `namespace eval ::outer`, `namespace exists inner` is `1` for
//! `::outer::inner`, and the same words at global scope are `0`).  The
//! analyser does that rooting once, when it records the occurrence, so every
//! consumer here compares fully-qualified names and none of them re-derives
//! the rule.
//!
//! ## Bounds
//!
//! * A namespace created only **implicitly**, as a parent (`namespace eval
//!   ::p::q::r {}` creates `::p` and `::p::q` too, both interpreters), has no
//!   declaring site of its own.  It is answered separately, by
//!   [`namespace_implicit_parent_spans`], with the *covering prefix* of the
//!   deepest written name — the sub-range spelling exactly that namespace,
//!   never the whole word, which names a different one — and hover words it
//!   as "implicitly created by" rather than "declared by".  A prefix that is
//!   not written at all (inside `namespace eval
//!   ::p`, the word `q::r` spells no `::p`) still answers nothing.
//! * A **computed** target (`namespace eval $ns { … }`) is recorded only when
//!   its value is constant-dominated — `set ns ::app; namespace eval $ns
//!   { … }` creates `::app` on every run, so the `$ns` word is that
//!   namespace's declaring site.  A branch-conditional
//!   or parameter-fed target proves nothing and is recorded nowhere, so it
//!   neither answers nor pollutes another namespace's reference set.  A
//!   computed word in *reference* position stays unrecorded either way.
//! * Inert text is excluded: a `namespace exists ::x` that is really comment
//!   prose or a braced data word is not code, so it must not resolve.
//!   Here that falls out of the model rather than
//!   needing a textual gate — a `NamespaceRef` exists only because the
//!   analyser walked the command as live code, and the walk descends neither
//!   comments nor braced data words.  See [`namespace_cell_at_offset`] for
//!   why [`tcl_ide_model::inert_text::offset_in_data_brace_in_analysis`] specifically must *not*
//!   be applied: a namespace name may legitimately be a braced word
//!   (`namespace eval {my ns} { … }` creates a real namespace on both
//!   interpreters).

use std::ops::ControlFlow;
use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::Span;

/// One exact namespace geometry selected from an authentic original operand.
/// This is source assistance, without namespace existence or lifetime proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalNamespaceSymbol {
    scope: tcl_names::namespace::SignatureNamespaceScope,
    policy: tcl_syntax::naming::NamePolicyProtocol,
}

impl OriginalNamespaceSymbol {
    #[must_use]
    pub fn from_retained(
        scope: tcl_names::namespace::SignatureNamespaceScope,
        policy: tcl_syntax::naming::NamePolicyProtocol,
    ) -> Self {
        Self { scope, policy }
    }
    /// Propose one final-component replacement through the independently
    /// selected source channel/name recipe. This is collision geometry only;
    /// it establishes no namespace existence, publication or edit permission.
    #[must_use]
    pub fn renamed(
        &self,
        new_tail: &str,
        channel: tcl_lexer::SourceChannel,
        config: tcl_lexer::LexerConfig,
    ) -> Option<Self> {
        if config.escapes != self.policy.string_protocol().escape_syntax() {
            return None;
        }
        let units = tcl_syntax::backslash::native_source_literal_bytes(
            new_tail.as_bytes(),
            channel,
            self.policy.string_protocol(),
        )
        .ok()?;
        let proposed = tcl_syntax::naming::native_namespace_rename_target(
            self.policy.recipe(),
            self.scope.context()?,
            &units,
        )?;
        let scope = match proposed {
            tcl_syntax::naming::NativeNamespaceRenameTarget::C(path) => {
                tcl_names::namespace::SignatureNamespaceScope::C(path)
            }
            tcl_syntax::naming::NativeNamespaceRenameTarget::Jim(value) => {
                tcl_names::namespace::SignatureNamespaceScope::Jim(value)
            }
        };
        Some(Self {
            scope,
            policy: self.policy,
        })
    }

    /// Exact retained namespace components; this grants no namespace existence.
    #[must_use]
    pub fn scope(&self) -> &tcl_names::namespace::SignatureNamespaceScope {
        &self.scope
    }
    /// Independently selected naming recipe and provider policy.
    #[must_use]
    pub const fn policy(&self) -> tcl_syntax::naming::NamePolicyProtocol {
        self.policy
    }
    /// Render a source word only when the actual namespace address round-trips
    /// under this channel and full grammar. This supplies no edit permission.
    #[must_use]
    pub fn source_word(
        &self,
        channel: tcl_lexer::SourceChannel,
        config: tcl_lexer::LexerConfig,
    ) -> Option<String> {
        tcl_syntax::naming::native_namespace_source_word(
            self.policy.recipe(),
            self.scope.context()?,
            channel,
            config,
        )
    }
}

/// Select by the authentic namespace operand at this cursor. Opaque units need
/// no display key; current source and full configuration must still correspond.
#[must_use]
pub fn original_namespace_at_offset(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<OriginalNamespaceSymbol> {
    let mut selected = None;
    for reference in analysis
        .namespace_refs
        .iter()
        .filter(|row| row.span.start() <= cursor && cursor < row.span.end())
    {
        let input = reference.original_name_input.as_ref()?;
        if !crate::original_name_edit::original_input_matches_source(
            source,
            analysis,
            input,
            reference.span,
        ) {
            return None;
        }
        let candidate = OriginalNamespaceSymbol {
            scope: reference.source_namespace.clone()?,
            policy: input.policy(),
        };
        if reference.name_policy != Some(candidate.policy) {
            return None;
        }
        if selected
            .as_ref()
            .is_some_and(|previous| previous != &candidate)
        {
            return None;
        }
        selected = Some(candidate);
    }
    selected
}

/// Select an original namespace operand without conflating an unavailable
/// retained identity with an authored lookup. The complete current document
/// and grammar must correspond before any original occurrence can be used.
pub fn select_at_offset(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> ControlFlow<Option<OriginalNamespaceSymbol>> {
    let image = tcl_lexer::SourceImage::document(source);
    if analysis.body_lexer_config.is_some_and(|config| {
        analysis
            .original_variable_root_in_source(&image, config, cursor)
            .is_some()
    }) {
        return ControlFlow::Continue(());
    }
    let has_original = analysis.namespace_refs.iter().any(|reference| {
        reference.name_policy.is_some() || reference.original_name_input.is_some()
    }) || !analysis.namespace_name_unknowns.is_empty();
    if has_original
        && analysis.body_lexer_config.is_none_or(|config| {
            !analysis
                .matches_original_source_image(&tcl_lexer::SourceImage::document(source), config)
        })
    {
        return ControlFlow::Break(None);
    }
    if let Some(symbol) = original_namespace_at_offset(source, analysis, cursor) {
        return ControlFlow::Break(Some(symbol));
    }
    let contains = |span: Span| span.start() <= cursor && cursor < span.end();
    if analysis.namespace_refs.iter().any(|reference| {
        (reference.name_policy.is_some() || reference.original_name_input.is_some())
            && contains(reference.span)
    }) || analysis
        .namespace_name_unknowns
        .iter()
        .copied()
        .any(contains)
    {
        return ControlFlow::Break(None);
    }
    ControlFlow::Continue(())
}

/// Exact declaring extents, including implicit parents when no source block
/// declares the selected address itself. Byte geometry and policy supply the
/// join; reporting names are not identity.
#[must_use]
pub fn original_namespace_declaration_spans(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &OriginalNamespaceSymbol,
) -> Vec<Span> {
    let declarations = analysis.namespace_refs.iter().filter(|reference| {
        reference.declares
            && reference.name_policy == Some(symbol.policy())
            && reference.original_name_input.as_ref().is_some_and(|input| {
                input.policy() == symbol.policy()
                    && crate::original_name_edit::original_input_matches_source(
                        source,
                        analysis,
                        input,
                        reference.span,
                    )
            })
    });
    let mut spans: Vec<_> = declarations
        .clone()
        .filter(|reference| reference.source_namespace.as_ref() == Some(symbol.scope()))
        .map(|reference| reference.span)
        .collect();
    if spans.is_empty() {
        spans.extend(declarations.filter_map(|reference| {
            namespace_implicit_parent_span_in(source, reference, symbol.scope())
        }));
    }
    spans.sort_by_key(|span| (span.start(), span.end()));
    spans.dedup();
    spans
}

/// Exact source declaration/reference rows for the selected namespace.
#[must_use]
pub fn original_namespace_spans(
    analysis: &AnalysisResult,
    symbol: &OriginalNamespaceSymbol,
    include_declaration: bool,
) -> Vec<Span> {
    analysis
        .namespace_refs
        .iter()
        .filter(|row| {
            (include_declaration || !row.declares)
                && row.source_namespace.as_ref() == Some(&symbol.scope)
                && row.name_policy == Some(symbol.policy)
                && row
                    .original_name_input
                    .as_ref()
                    .is_some_and(|input| input.policy() == symbol.policy)
        })
        .map(|row| row.span)
        .collect()
}

/// Counts from exact retained scope/policy joins rather than reporting names.
#[must_use]
pub fn original_namespace_facts(
    analysis: &AnalysisResult,
    symbol: &OriginalNamespaceSymbol,
) -> NamespaceFacts {
    let mut facts = NamespaceFacts::default();
    for row in &analysis.namespace_refs {
        if row.name_policy != Some(symbol.policy) || row.original_name_input.is_none() {
            continue;
        }
        let Some(scope) = row.source_namespace.as_ref() else {
            continue;
        };
        if scope == &symbol.scope {
            if row.declares {
                facts.declarations += 1;
            } else {
                facts.references += 1;
            }
        } else if row.declares
            && symbol.scope.is_strict_ancestor_of(scope, symbol.policy) == Some(true)
        {
            facts.implicit_declarations += 1;
        }
    }
    facts.documents =
        usize::from(facts.declarations + facts.references + facts.implicit_declarations > 0);
    facts
}

/// Namespace hover for a typed cursor selection, including opaque names.
#[must_use]
pub fn original_namespace_hover_text(
    analysis: &AnalysisResult,
    symbol: &OriginalNamespaceSymbol,
) -> Option<String> {
    let label = symbol.source_word(
        tcl_lexer::SourceChannel::Document,
        analysis.body_lexer_config?,
    )?;
    namespace_hover_markdown(&label, original_namespace_facts(analysis, symbol))
}

/// The `::`-rooted **namespace** the cursor names, when it names one.
///
/// The single entry point definition / hover / find-references (and their
/// cross-document tiers) resolve a namespace through, so they cannot disagree
/// about which position is about a namespace at all.  Deliberately
/// span-driven rather than word-driven: the answer is `Some` only when the
/// cursor sits inside a word the registry marked
/// [`tcl_registry::ArgRole::NamespaceName`] and the analyser recorded, so a
/// bare word that merely *looks* like a namespace never claims a position a
/// proc / class / variable resolver owns.
///
/// Both cursor shapes answer, and they are the same shape:
///
/// 1. A **reference** — the `::tomato` of `namespace children ::tomato`.
/// 2. A **declaration** — the `::tomato` of `namespace eval ::tomato { … }`,
///    which is also a `NamespaceName` word.  That is what lets
///    find-references run *from* the declaration.
#[must_use]
pub fn namespace_cell_at(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<String> {
    let line_index = tcl_lexer::LineIndex::new(source);
    let cursor_off = tcl_ide_model::positions::byte_offset_at(&line_index, source, line, character);
    namespace_cell_at_offset(source, analysis, cursor_off)
}

/// [`namespace_cell_at`] keyed on a byte offset the caller already has.
#[must_use]
pub fn namespace_cell_at_offset(
    source: &str,
    analysis: &AnalysisResult,
    cursor_off: u32,
) -> Option<String> {
    match select_at_offset(source, analysis, cursor_off) {
        ControlFlow::Break(symbol) => return symbol.and_then(|symbol| symbol.scope().display()),
        ControlFlow::Continue(()) => {}
    }
    let hit = analysis
        .namespace_refs
        .iter()
        .find(|r| r.span.start() <= cursor_off && cursor_off < r.span.end())?;
    if hit.original_name_input.is_some() {
        return original_namespace_at_offset(source, analysis, cursor_off)
            .and_then(|symbol| symbol.scope().display());
    }
    // The recording itself is the liveness proof, and it is a *stronger* one
    // than the textual data-brace test: a `NamespaceRef` exists only because
    // the analyser walked that command as live code, and the walk never
    // descends a comment or a braced data word (`set d {namespace children
    // ::mypkg}` records nothing at all — see the TN test).
    //
    // Applying [`tcl_ide_model::inert_text::offset_in_data_brace_in_analysis`] here would be
    // actively wrong, because a namespace-name argument may legitimately *be*
    // a braced word.  Pinned on tclsh 9.0.4 and 8.6.16, byte-identical:
    // `namespace eval {my ns} { variable v 7; proc p {} {return P} }` creates
    // a real namespace — `namespace exists {my ns}` is `1`, `namespace
    // children ::` lists `{::my ns}`, `set {::my ns::v}` is `7`, `{::my
    // ns::p}` runs — and `namespace eval {} { … }` reopens the global one.
    // The brace-role test sees a word whose `ArgRole` does not carry script
    // and calls it data, which would silently un-resolve every such name.
    //
    // The actual retained physical-comment inventory supplies source syntax
    // only. A stale or unavailable original analysis cannot sustain this
    // reporting fallback; multiline quoting is never reconstructed by line.
    if tcl_ide_model::inert_text::offset_in_physical_comment_in_analysis(
        source, analysis, cursor_off,
    )? {
        return None;
    }
    let (scope, policy) = retained_namespace_for_report(analysis, &hit.qualified_name)?;
    (hit.source_namespace.as_ref() == Some(&scope) && hit.name_policy == Some(policy))
        .then(|| hit.qualified_name.clone())
}

/// Whether `a` and `b` name the same namespace.
///
/// Both are `::`-rooted by the analyser, so this is an exact comparison —
/// with the one normalisation the **root** needs: the global namespace's real
/// name is the empty string and `::` is its accepted synonym everywhere
/// (`namespace current` at top level prints `::` on both interpreters, and
/// `namespace eval :: {…}` / `namespace eval {} {…}` reopen the same
/// namespace — `namespace current` inside each is `::`).
///
/// Only the root collapses.  A *trailing* separator elsewhere is a different
/// namespace, not a spelling of its parent: `::outer::` is the empty-named
/// child of `::outer`, which Tcl refuses to create at all (`can't create
/// namespace "": only global namespace can have empty name`, and `namespace
/// exists {}` inside `namespace eval ::outer` answers `0` — tclsh 9.0.4 and
/// 8.6.16, byte-identical). Folding it into `::outer` would answer a query
/// about a namespace that cannot exist with the enclosing namespace's
/// declarations.
fn normalise_namespace(name: &str) -> &str {
    tcl_syntax::naming::unroot_rooted_key(name).unwrap_or(name)
}

/// Select one exact original namespace receipt behind a presentation query.
/// A display shared by distinct scopes cannot identify a navigable namespace.
#[must_use]
pub fn retained_namespace_for_report(
    analysis: &AnalysisResult,
    cell: &str,
) -> Option<(
    tcl_names::namespace::SignatureNamespaceScope,
    tcl_syntax::naming::NamePolicyProtocol,
)> {
    retained_namespace_from_refs(analysis.namespace_refs.iter(), cell)
}

/// Select exact geometry across retained rows, including report collisions.
#[must_use]
pub fn retained_namespace_from_refs<'a>(
    references: impl IntoIterator<Item = &'a tcl_compiler::analyser::types::NamespaceRef>,
    cell: &str,
) -> Option<(
    tcl_names::namespace::SignatureNamespaceScope,
    tcl_syntax::naming::NamePolicyProtocol,
)> {
    let mut selected = None;
    for reference in references {
        let Some(policy) = reference.name_policy else {
            if same_namespace(&reference.qualified_name, cell) {
                return None;
            }
            continue;
        };
        let Some(mut scope) = reference.source_namespace.clone() else {
            if same_namespace(&reference.qualified_name, cell) {
                return None;
            }
            continue;
        };
        loop {
            if scope
                .display()
                .is_some_and(|report| same_namespace(&report, cell))
            {
                let candidate = (scope.clone(), policy);
                match &selected {
                    Some(previous) if previous != &candidate => return None,
                    None => selected = Some(candidate),
                    Some(_) => {}
                }
            }
            scope = match scope {
                tcl_names::namespace::SignatureNamespaceScope::C(path) => {
                    let Some(parent) = path.parent() else { break };
                    tcl_names::namespace::SignatureNamespaceScope::C(parent)
                }
                tcl_names::namespace::SignatureNamespaceScope::Jim(value) => {
                    if value.as_bytes().is_empty() || value.as_bytes().contains(&0) {
                        break;
                    }
                    let parent = policy.recipe().namespace_qualifier_bytes(value.as_bytes());
                    if parent == value.as_bytes() {
                        break;
                    }
                    tcl_names::namespace::SignatureNamespaceScope::Jim(parent.into())
                }
                tcl_names::namespace::SignatureNamespaceScope::Symbolic(_) => break,
            };
        }
    }
    selected
}

fn same_namespace(a: &str, b: &str) -> bool {
    normalise_namespace(a) == normalise_namespace(b)
}

/// Every **declaring** site of `cell` in this document, in source order — the
/// name token of each `namespace eval` block that creates or extends it.
///
/// Empty when the document declares the namespace nowhere, including the
/// implicit-parent case described in the module docs.
#[must_use]
pub fn namespace_declaration_spans(analysis: &AnalysisResult, cell: &str) -> Vec<Span> {
    let Some((scope, policy)) = retained_namespace_for_report(analysis, cell) else {
        return Vec::new();
    };
    analysis
        .namespace_refs
        .iter()
        .filter(|r| {
            r.declares
                && r.source_namespace.as_ref() == Some(&scope)
                && r.name_policy == Some(policy)
        })
        .map(|r| r.span)
        .collect()
}

/// The sites that create `cell` **implicitly**, as the parent of a deeper
/// declared namespace — `namespace eval ::p::q::r {}` really does create
/// `::p` and `::p::q` on both interpreters (`namespace exists ::p::q` is `1`
/// straight after), but neither name is written as a name of its own.
///
/// The answer is the **covering prefix** of the deepest written name: the
/// leading sub-range of that `namespace eval`'s name word which spells
/// `cell`, so the span is real source text naming exactly this namespace and
/// nothing more — never the whole word, which names a different namespace.
///
/// Empty when `cell` is declared outright (the declaration is the better
/// answer and [`namespace_declaration_spans`] already gives it), and empty
/// when the prefix is not written either: inside `namespace eval ::p`, the
/// word of `namespace eval q::r` spells only `q::r`, so `::p` has no covering
/// prefix here and the honest answer is nothing at all.
#[must_use]
pub fn namespace_implicit_parent_spans(
    source: &str,
    analysis: &AnalysisResult,
    cell: &str,
) -> Vec<Span> {
    let Some((scope, policy)) = retained_namespace_for_report(analysis, cell) else {
        return Vec::new();
    };
    if scope.source_spelling(Some(policy)).is_none() {
        return Vec::new();
    }
    let wanted = normalise_namespace(cell);
    if wanted.is_empty() {
        // The global namespace is created by the interpreter, not by any
        // block, so it has no implicit site either.
        return Vec::new();
    }
    analysis
        .namespace_refs
        .iter()
        .filter(|r| r.declares)
        .filter(|r| r.name_policy == Some(policy))
        .filter_map(|r| namespace_implicit_parent_span_in(source, r, &scope))
        .collect()
}

/// Strict containment of analytical namespace report keys. Source namespace
/// identity and editable occurrences require their independent retained owners.
#[must_use]
pub fn namespace_strictly_contains(parent: &str, child: &str) -> bool {
    tcl_syntax::naming::reported_namespace_strictly_contains(parent, child)
}

/// The covering-prefix span of **one** declaring name word: the leading
/// sub-range of the word at `span` (written in `source`, declaring
/// `declared_qualified`) that spells exactly `cell`.
///
/// The single-row form of [`namespace_implicit_parent_spans`], split out so
/// the workspace tier can ask the same question of a *sibling* document's
/// row: the index knows the row's qualified name and span, but
/// the covering prefix is a sub-range of the written word, so the answer
/// needs that document's own text.  One implementation, so the in-document
/// and cross-document tiers cannot disagree about where the prefix ends.
///
/// `None` when `cell` is not a strict ancestor of the declared name (an exact
/// match is a real declaration, not an implicit creation), when `cell` is the
/// global namespace (created by the interpreter, never by a block), or when
/// the prefix is not written in this word at all.
#[must_use]
pub fn namespace_implicit_parent_span_in(
    source: &str,
    reference: &tcl_compiler::analyser::types::NamespaceRef,
    wanted: &tcl_names::namespace::SignatureNamespaceScope,
) -> Option<Span> {
    if reference.source_namespace.as_ref() == Some(wanted) {
        return None;
    }
    reference.written_ancestor_span(source, wanted)
}

/// Every **non-declaring** occurrence of `cell` in this document, in source
/// order — the reference set find-references reports when the declarations
/// are not asked for.
#[must_use]
pub fn namespace_reference_spans(analysis: &AnalysisResult, cell: &str) -> Vec<Span> {
    let Some((scope, policy)) = retained_namespace_for_report(analysis, cell) else {
        return Vec::new();
    };
    analysis
        .namespace_refs
        .iter()
        .filter(|r| {
            !r.declares
                && r.source_namespace.as_ref() == Some(&scope)
                && r.name_policy == Some(policy)
        })
        .map(|r| r.span)
        .collect()
}

/// Every occurrence of `cell` in this document — declarations included when
/// `include_declaration`, in source order.
#[must_use]
pub fn namespace_all_spans(
    analysis: &AnalysisResult,
    cell: &str,
    include_declaration: bool,
) -> Vec<Span> {
    let Some((scope, policy)) = retained_namespace_for_report(analysis, cell) else {
        return Vec::new();
    };
    analysis
        .namespace_refs
        .iter()
        .filter(|r| {
            (include_declaration || !r.declares)
                && r.source_namespace.as_ref() == Some(&scope)
                && r.name_policy == Some(policy)
        })
        .map(|r| r.span)
        .collect()
}

/// What is known about a namespace, over whatever document set the caller
/// gathered — one document for the in-document provider, the whole workspace
/// index for the server's cross-document tier.
///
/// The counts and the document tally travel together so
/// [`namespace_hover_markdown`] can say *which* set it is describing. A
/// namespace reopened in three files is a single symbol with three declaring
/// blocks (tclsh 9.0.4 / 8.6.16: `namespace eval ::a {}` twice leaves one
/// namespace holding both blocks' contents), so a hover that counted only the
/// blocks in the file under the cursor would contradict go-to-definition,
/// which offers all of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NamespaceFacts {
    /// Declaring `namespace eval` blocks.
    pub declarations: usize,
    /// Occurrences that are not declarations.
    pub references: usize,
    /// Deeper `namespace eval` blocks that create this namespace **only as a
    /// parent** — `namespace eval ::p::q::r {}` for `::p::q`.  Counted
    /// separately because it is a weaker statement than a
    /// declaration and hover must not word the two alike.
    pub implicit_declarations: usize,
    /// How many documents contributed — `1` for a single-document tally.
    pub documents: usize,
}

impl NamespaceFacts {
    /// Fold another document's counts in.
    #[must_use]
    pub fn merged(self, other: Self) -> Self {
        Self {
            declarations: self.declarations + other.declarations,
            references: self.references + other.references,
            implicit_declarations: self.implicit_declarations + other.implicit_declarations,
            documents: self.documents + other.documents,
        }
    }
}

/// What one document knows about `cell`.
#[must_use]
pub fn namespace_facts(analysis: &AnalysisResult, cell: &str) -> NamespaceFacts {
    let (declarations, references) = analysis
        .namespace_refs
        .iter()
        .filter(|r| same_namespace(&r.qualified_name, cell))
        .fold(
            (0, 0),
            |(d, r), row| {
                if row.declares { (d + 1, r) } else { (d, r + 1) }
            },
        );
    // Deeper blocks that create `cell` only as a parent.  Pure name
    // arithmetic, so the workspace tier can fold in its own rows the same
    // way without needing any document's text.
    let implicit_declarations = analysis
        .namespace_refs
        .iter()
        .filter(|r| r.declares && !normalise_namespace(cell).is_empty())
        .filter(|r| namespace_strictly_contains(cell, &r.qualified_name))
        .count();
    NamespaceFacts {
        declarations,
        references,
        implicit_declarations,
        documents: usize::from(declarations + references + implicit_declarations > 0),
    }
}

/// Render hover markdown for the namespace `cell` from `facts`.
///
/// `None` when nothing in the gathered set **declares** it — hover then
/// abstains rather than describing a namespace nothing in view creates, the
/// same rule the variable tier follows
/// (the qualified-variable hover provider).  The abstention is what lets
/// the server's cross-document tier answer; it must never become a
/// fall-through to *command* hover, because the cursor is provably on a
/// namespace-name argument.
///
/// The one renderer, so the in-document provider and the workspace tier
/// cannot word the same fact differently — they differ only in how wide a set
/// they counted, which the text states.
#[must_use]
pub fn namespace_hover_markdown(cell: &str, facts: NamespaceFacts) -> Option<String> {
    if facts.declarations == 0 {
        // Nothing declares it outright — but a deeper block may still create
        // it as a parent, which is a real answer and a differently-worded
        // one.
        if facts.implicit_declarations == 0 {
            return None;
        }
        let blocks = if facts.implicit_declarations == 1 {
            "1 deeper `namespace eval` block".to_owned()
        } else {
            format!(
                "{} deeper `namespace eval` blocks",
                facts.implicit_declarations,
            )
        };
        return Some(format!(
            "**Namespace** `{cell}`\n\nImplicitly created by {blocks}; {} other reference(s)",
            facts.references,
        ));
    }
    let blocks = if facts.declarations == 1 {
        "1 `namespace eval` block".to_owned()
    } else {
        format!("{} `namespace eval` blocks", facts.declarations)
    };
    let scope = if facts.documents > 1 {
        format!(" across {} documents", facts.documents)
    } else {
        " in this document".to_owned()
    };
    Some(format!(
        "**Namespace** `{cell}`\n\nDeclared by {blocks}{scope}; {} other reference(s)",
        facts.references,
    ))
}

/// Hover text for the namespace `cell` from a single document's analysis.
#[must_use]
pub fn namespace_hover_text(analysis: &AnalysisResult, cell: &str) -> Option<String> {
    namespace_hover_markdown(cell, namespace_facts(analysis, cell))
}
