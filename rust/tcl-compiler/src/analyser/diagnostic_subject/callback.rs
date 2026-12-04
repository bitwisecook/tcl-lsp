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

//! Callback signature advice from retained source prefix and declaration headers.

use crate::analyser::{ItemKind, SourceDeclarationSignature};
use std::sync::Arc;
use tcl_binding::command_binding::{OriginalCallbackPrefix, OriginalSourceCallbackProcedureTarget};
use tcl_core_types::DiagCode;
use tcl_lexer::{SourceChannel, Span};
use tcl_model::procedure::SourceFormalCountOrigin;

/// Complete suffix-count contract plus baked prefix words. These are source
/// descriptor counts, not an actual callback argv or entered frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceCallbackArgumentCounts {
    /// Every finite alternative must fit at least one source declaration.
    Finite(Vec<usize>),
    /// The receiver's suffix has no known upper bound.
    AtLeast(usize),
}

/// Exact source-signature incompatibility selected by the emitting owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceCallbackArityIssue {
    /// Every retained source signature requires more arguments.
    TooFew {
        /// Effective source argument count that cannot fit a retained header.
        supplied: usize,
        /// Smallest lower bound across the retained source headers.
        expected_minimum: usize,
    },
    /// Every retained source signature accepts fewer arguments.
    TooMany {
        /// Effective source argument count that cannot fit a retained header.
        supplied: usize,
        /// Greatest finite upper bound across the retained source headers.
        expected_maximum: usize,
    },
    /// A finite suffix count lies between disjoint signature alternatives.
    NoCompatibleSignature {
        /// Effective source argument count between retained signature alternatives.
        supplied: usize,
    },
}
impl SourceCallbackArityIssue {
    /// Stable diagnostic classification, independent of message presentation.
    #[must_use]
    pub const fn code(self) -> DiagCode {
        match self {
            Self::TooFew { .. } => DiagCode::E002,
            Self::TooMany { .. } => DiagCode::E003,
            Self::NoCompatibleSignature { .. } => DiagCode::E005,
        }
    }
}

/// Body-free local signature and the genuine registration-horizon lookup.
/// Refusals remain explicit so external headers cannot bypass source barriers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCallbackSignatureLookup {
    prefix: Arc<OriginalCallbackPrefix>,
    original: Arc<tcl_binding::command_binding::OriginalSourceCallbackProcedureLookup>,
    declaration: Option<SourceDeclarationSignature>,
}
impl SourceCallbackSignatureLookup {
    /// Join the authentic target to its own canonical original declaration.
    /// Neither current UI maps nor cross-file name/offset pairs enter this join.
    #[must_use]
    pub fn from_original_lookup(
        analysis: &crate::analyser::AnalysisResult,
        prefix: Arc<OriginalCallbackPrefix>,
        original: Arc<tcl_binding::command_binding::OriginalSourceCallbackProcedureLookup>,
    ) -> Option<Self> {
        let input = analysis.resolved_input.as_ref()?;
        let container = prefix.name_input().original_static_list_container()?;
        let parent = container.parent_word();
        if parent.config() != input.lexer_config()
            || !analysis.matches_original_source_image(parent.image(), input.lexer_config())
            || !original.matches_source_context(
                parent.image(),
                input.lexer_config(),
                &input.context_registry(),
            )
        {
            return None;
        }
        let retained = original.prefix();
        if prefix
            .source_registration()
            .is_some_and(|registration| registration != original.registration())
            || retained.name_input() != prefix.name_input()
            || retained.scope() != prefix.scope()
            || retained.appended_arity() != prefix.appended_arity()
            || retained.baked_argument_count() != prefix.baked_argument_count()
            || prefix
                .lookup()
                .is_some_and(|lookup| lookup.site() != original.registration().site())
        {
            return None;
        }
        let declaration = original
            .target()
            .and_then(|target| target.source_procedure(analysis))
            .map(SourceDeclarationSignature::from_original_procedure);
        Some(Self {
            prefix,
            original,
            declaration,
        })
    }
    /// Captured alias count under the shared argv owner, independently of the
    /// callback's baked words and appended suffix. Expansion remains uncertain.
    #[must_use]
    pub fn captured_argument_count(&self) -> Option<tcl_registry::InvocationArgumentCount> {
        let arguments = self.original.target().map_or_else(
            Vec::new,
            OriginalSourceCallbackProcedureTarget::captured_arguments,
        );
        let words = arguments
            .iter()
            .map(tcl_binding::registry_invocation::EffectiveInvocationWord::as_registry_word)
            .collect::<Vec<_>>();
        tcl_registry::resolved_invocation::count_invocation_argv(
            tcl_registry::InvocationArguments::structured(&words),
            0,
        )
    }
    /// Positioned registration-horizon source target or structured refusal.
    #[must_use]
    pub fn original(&self) -> &tcl_binding::command_binding::OriginalSourceCallbackProcedureLookup {
        &self.original
    }
    /// Genuine original readonly prefix used by the receiving invocation.
    #[must_use]
    pub fn prefix(&self) -> &OriginalCallbackPrefix {
        &self.prefix
    }
    /// Local header projected from the target's own original declaration.
    #[must_use]
    pub const fn declaration(&self) -> Option<&SourceDeclarationSignature> {
        self.declaration.as_ref()
    }
}

/// Conditional callback signature advice. Current source declarations and
/// callback lookup purpose cannot prove registration, future command occupancy,
/// native argument activation, callback entry or normal completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCallbackAritySubject {
    prefix: Arc<OriginalCallbackPrefix>,
    declarations: Vec<SourceDeclarationSignature>,
    source_lookup: Option<Arc<SourceCallbackSignatureLookup>>,
    counts: SourceCallbackArgumentCounts,
    issue: SourceCallbackArityIssue,
    span: Span,
    source_channel: SourceChannel,
}
impl SourceCallbackAritySubject {
    /// Select exact current source headers with the original prefix's ordered
    /// lookup. Unknown counts, missing geometry and non-procedure candidates
    /// refuse assistance; display labels and nominal tails never enter the join.
    #[must_use]
    pub fn from_source_signatures(
        prefix: Arc<OriginalCallbackPrefix>,
        headers: &[SourceDeclarationSignature],
    ) -> Option<Self> {
        // naming.diagnostic.original-callback-signature-subject
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-callback-signature-subject.md
        let lookup = prefix.lookup()?;
        if lookup.name_input() != prefix.name_input()
            || lookup.callback_lookup_scope() != prefix.scope()
        {
            return None;
        }
        let declarations = lookup
            .matching_publications(headers.iter().map(|header| (header.name(), header.clone())))?;
        Self::from_selected_signatures(prefix, declarations, 0, false, None)
    }
    /// Assess the proper conditional alias target before external header advice.
    /// Known source barriers and unavailable callback frames remain terminal.
    #[must_use]
    pub fn from_source_lookup(
        selection: Arc<SourceCallbackSignatureLookup>,
        external_headers: &[SourceDeclarationSignature],
    ) -> Option<Self> {
        // naming.source.original-callback-procedure-target
        // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
        use tcl_binding::command_binding::OriginalSourceCallbackProcedureTargetKind as Kind;
        let original = selection.original();
        let (declarations, captured, indeterminate) = if let Some(target) = original.target() {
            let declarations = match target.kind() {
                Kind::LocalProcedure => vec![selection.declaration()?.clone()],
                Kind::ExternalSourceName => {
                    let policy = target.target_input().native_input()?.policy();
                    tcl_binding::signature_scan::scope::first_matching_byte_publications(
                        policy,
                        std::slice::from_ref(target.source_slot()),
                        external_headers
                            .iter()
                            .map(|header| (header.name(), header.clone())),
                    )
                }
            };
            let count = selection.captured_argument_count()?;
            (
                declarations,
                usize::from(count.minimum),
                count.indeterminate,
            )
        } else if original.permits_external_signature_lookup() {
            let lookup = selection.prefix().lookup()?;
            let declarations = lookup.matching_publications(
                external_headers
                    .iter()
                    .map(|header| (header.name(), header.clone())),
            )?;
            (declarations, 0, false)
        } else {
            return None;
        };
        Self::from_selected_signatures(
            Arc::clone(&selection.prefix),
            declarations,
            captured,
            indeterminate,
            Some(selection),
        )
    }
    fn from_selected_signatures(
        prefix: Arc<OriginalCallbackPrefix>,
        declarations: Vec<SourceDeclarationSignature>,
        captured: usize,
        indeterminate: bool,
        source_lookup: Option<Arc<SourceCallbackSignatureLookup>>,
    ) -> Option<Self> {
        if declarations.is_empty()
            || declarations.iter().any(|header| {
                let formal = header.formal_count_projection();
                header.kind() != ItemKind::Proc
                    || formal.origin() != SourceFormalCountOrigin::OriginalSource
                    || formal.parameter_grammar().is_none()
            })
        {
            return None;
        }
        let appended = prefix.appended_arity()?;
        if !appended.is_checkable() {
            return None;
        }
        let fixed = prefix.baked_argument_count().checked_add(captured)?;
        let counts = if !indeterminate && let Some(exact) = appended.exact_counts() {
            SourceCallbackArgumentCounts::Finite(
                exact
                    .map(|count| fixed.checked_add(usize::from(count)))
                    .collect::<Option<Vec<_>>>()?,
            )
        } else {
            SourceCallbackArgumentCounts::AtLeast(fixed.checked_add(usize::from(appended.min()))?)
        };
        let issue = signature_issue(&counts, &declarations)?;
        let input = prefix.name_input();
        let container = input.original_static_list_container()?;
        let span = input
            .original_static_value_source_extent(0..input.bytes().len())
            .unwrap_or_else(|| container.parent_word().span());
        let source_channel = container.parent_word().image().channel();
        Some(Self {
            prefix,
            declarations,
            source_lookup,
            counts,
            issue,
            span,
            source_channel,
        })
    }
    /// Genuine readonly prefix; it grants no writable complete child word.
    #[must_use]
    pub fn prefix(&self) -> &OriginalCallbackPrefix {
        &self.prefix
    }
    /// Body-free original declarations selected by the retained source lookup.
    #[must_use]
    pub fn declarations(&self) -> &[SourceDeclarationSignature] {
        &self.declarations
    }
    /// Retained registration-horizon alias target, capture and source obligations.
    /// Its absence denotes independently selected direct source-header advice.
    #[must_use]
    pub fn source_lookup(&self) -> Option<&SourceCallbackSignatureLookup> {
        self.source_lookup.as_deref()
    }
    /// Effective source descriptor counts including all baked words.
    #[must_use]
    pub const fn argument_counts(&self) -> &SourceCallbackArgumentCounts {
        &self.counts
    }
    /// Exact mismatch computed before presentation is constructed.
    #[must_use]
    pub const fn issue(&self) -> SourceCallbackArityIssue {
        self.issue
    }
    /// Original readonly head extent, or its whole authentic parent operand
    /// when decoding prevents a child substring. This is not an edit span.
    #[must_use]
    pub const fn span(&self) -> Span {
        self.span
    }
    /// Original source channel, independently of the message or output protocol.
    #[must_use]
    pub const fn source_channel(&self) -> SourceChannel {
        self.source_channel
    }
}
fn signature_issue(
    counts: &SourceCallbackArgumentCounts,
    declarations: &[SourceDeclarationSignature],
) -> Option<SourceCallbackArityIssue> {
    let minimum = declarations
        .iter()
        .map(|header| usize::from(header.formal_count_projection().arity().min))
        .min()?;
    let maximum = declarations
        .iter()
        .map(|header| {
            let arity = header.formal_count_projection().arity();
            if arity.is_unlimited() {
                usize::MAX
            } else {
                usize::from(arity.max)
            }
        })
        .max()?;
    match counts {
        SourceCallbackArgumentCounts::Finite(counts) => {
            let supplied = counts.iter().copied().find(|&count| {
                !declarations.iter().any(|header| {
                    let arity = header.formal_count_projection().arity();
                    usize::from(arity.min) <= count
                        && (arity.is_unlimited() || count <= usize::from(arity.max))
                })
            })?;
            Some(if supplied < minimum {
                SourceCallbackArityIssue::TooFew {
                    supplied,
                    expected_minimum: minimum,
                }
            } else if supplied > maximum {
                SourceCallbackArityIssue::TooMany {
                    supplied,
                    expected_maximum: maximum,
                }
            } else {
                SourceCallbackArityIssue::NoCompatibleSignature { supplied }
            })
        }
        SourceCallbackArgumentCounts::AtLeast(supplied) if *supplied > maximum => {
            Some(SourceCallbackArityIssue::TooMany {
                supplied: *supplied,
                expected_maximum: maximum,
            })
        }
        SourceCallbackArgumentCounts::AtLeast(_) => None,
    }
}

/// The analyser's own reading of the callback signature lookup it attached to
/// a binding invocation record.
pub trait InvocationCallbackSignature {
    /// The attached callback signature lookup, when there is one.
    fn callback_signature_lookup(&self) -> Option<&SourceCallbackSignatureLookup>;
    /// The same lookup, shared.
    fn callback_signature_lookup_arc(&self) -> Option<Arc<SourceCallbackSignatureLookup>>;
}

impl InvocationCallbackSignature
    for tcl_binding::signature_scan::types::SignatureCommandInvocation
{
    fn callback_signature_lookup(&self) -> Option<&SourceCallbackSignatureLookup> {
        self.original_callback_signature_lookup.as_ref()?.get()
    }
    fn callback_signature_lookup_arc(&self) -> Option<Arc<SourceCallbackSignatureLookup>> {
        self.original_callback_signature_lookup.as_ref()?.get_arc()
    }
}
