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

//! Retained editing inputs, independently of native execution admission.

use std::sync::Arc;

mod entry_frame;
mod source_modules;
mod source_settings;

pub use entry_frame::EntryProcedureFrame;
pub use source_modules::TrustedSourceModuleLoader;
pub use source_settings::{AnalysisDepth, OriginalAnalyserSourceSettings};

/// The exact profile, availability generation and whole-source configuration
/// supplied by a driver. Clones retain the same immutable generation for cache
/// keys; independently assembled generations conservatively invalidate them.
/// The workspace modules it offers are per-document and take no part in its
/// identity: documents of one configuration share an input, and each consumer
/// keys the modules it reads separately.
/// An extracted body explicitly projects the retained input to nested source.
#[derive(Clone)]
pub struct ResolvedAnalysisInput {
    profile: &'static tcl_dialect::DialectProfile,
    unit_profile: &'static tcl_dialect::DialectProfile,
    context: Arc<tcl_registry::model::ContextRegistry>,
    config: tcl_lexer::LexerConfig,
    vendor_source_policy: Option<tcl_syntax::naming::VendorSourceNamePolicy>,
    workspace_source_modules: Option<Arc<Vec<TrustedSourceModuleLoader>>>,
    script_encoding: tcl_registry::value_transfer::ScriptEncoding,
    entry_procedure_frame: Option<Arc<EntryProcedureFrame>>,
}

impl ResolvedAnalysisInput {
    /// Retain the driver's complete editing inputs, including its supplied
    /// whole-source boundary and position configuration. Body-only producers
    /// explicitly use `for_nested_source` before isolated analysis. Native
    /// execution admission remains the separate `SourceAnalysisEntry` contract.
    #[must_use]
    pub const fn new(
        profile: &'static tcl_dialect::DialectProfile,
        unit_profile: &'static tcl_dialect::DialectProfile,
        context: Arc<tcl_registry::model::ContextRegistry>,
        config: tcl_lexer::LexerConfig,
    ) -> Self {
        Self {
            profile,
            unit_profile,
            context,
            config,
            vendor_source_policy: None,
            workspace_source_modules: None,
            script_encoding: tcl_registry::value_transfer::ScriptEncoding::Auto,
            entry_procedure_frame: None,
        }
    }

    /// The procedure frame the driver evaluates this document inside
    /// ([`EntryProcedureFrame`]); without it the document runs in a fresh
    /// interpreter's global frame.
    #[must_use]
    pub fn with_entry_procedure_frame(mut self, frame: Arc<EntryProcedureFrame>) -> Self {
        self.entry_procedure_frame = Some(frame);
        self
    }

    /// The driver-supplied entry procedure frame, shared, if any.
    #[must_use]
    pub fn shared_entry_procedure_frame(&self) -> Option<Arc<EntryProcedureFrame>> {
        self.entry_procedure_frame.clone()
    }

    /// The driver-supplied entry procedure frame, if any.
    #[must_use]
    pub fn entry_procedure_frame(&self) -> Option<&EntryProcedureFrame> {
        self.entry_procedure_frame.as_deref()
    }

    /// The encoding the target reads this document's script in, as the
    /// driver declared it and decoded the text with.
    #[must_use]
    pub const fn with_script_encoding(
        mut self,
        encoding: tcl_registry::value_transfer::ScriptEncoding,
    ) -> Self {
        self.script_encoding = encoding;
        self
    }

    /// The declared script encoding; `Auto` when the driver declared none.
    #[must_use]
    pub const fn script_encoding(&self) -> tcl_registry::value_transfer::ScriptEncoding {
        self.script_encoding
    }

    /// Project a genuinely extracted body into local source coordinates.
    /// Availability, profiles and hosted naming policy stay identical; only
    /// the nested-source BOM rule and positional bookkeeping are adjusted.
    #[must_use]
    pub fn for_nested_source(&self) -> Self {
        Self {
            config: self.config.nested().normalized(),
            ..self.clone()
        }
    }

    /// Sibling workspace files the document may auto-load; part of the
    /// document's input, so analysis and compilation see the same world.
    #[must_use]
    pub fn with_workspace_source_modules(
        mut self,
        modules: Option<Arc<Vec<TrustedSourceModuleLoader>>>,
    ) -> Self {
        self.workspace_source_modules = modules.filter(|modules| !modules.is_empty());
        self
    }

    /// The sibling workspace files this input offers for auto-loading.
    #[must_use]
    pub fn workspace_source_modules(&self) -> &[TrustedSourceModuleLoader] {
        self.workspace_source_modules
            .as_deref()
            .map_or(&[], Vec::as_slice)
    }

    /// Explicit hosted source policy, including contexts without a catalogue
    /// environment. This does not change runtime admission or the parser.
    #[must_use]
    pub fn with_vendor_source_policy(
        mut self,
        policy: tcl_syntax::naming::VendorSourceNamePolicy,
    ) -> Self {
        self.vendor_source_policy = Some(policy);
        self
    }

    /// Independently supplied hosted source policy; no compatibility fallback.
    #[must_use]
    pub const fn vendor_source_policy(&self) -> Option<tcl_syntax::naming::VendorSourceNamePolicy> {
        self.vendor_source_policy
    }

    /// The retained input independently selects a hosted source naming domain.
    /// Empty or unavailable source inventories cannot enable Logical naming
    /// compatibility. This supplies no execution, native recipe or allocation.
    #[must_use]
    pub fn has_hosted_source_name_context(&self) -> bool {
        self.vendor_source_policy.is_some()
            || tcl_dialect::model::bigip_execution_context::BigIpExecutionContext::for_environment(
                &self.context.context().environment.id,
            )
            .is_some_and(tcl_dialect::model::bigip_execution_context::BigIpExecutionContext::is_appliance_hosted)
    }

    /// Positively selected Logical editing inputs, independently of the
    /// unversioned Tcl authored naming simulation. A lexical point alone does
    /// not supply a Native naming policy; hosted source stays separate.
    #[must_use]
    pub fn has_logical_source_name_context(&self) -> bool {
        // naming.minifier.complete-logical-metadata
        // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
        !self.has_hosted_source_name_context()
            && [self.profile, self.unit_profile]
                .into_iter()
                .all(|profile| {
                    let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
                    dialect.native_name_protocol().is_none()
                })
    }

    /// Exact profile used for analyser assistance, including custom policies.
    #[must_use]
    pub const fn analyser_profile(&self) -> &'static tcl_dialect::DialectProfile {
        self.profile
    }

    /// Exact compilation-unit profile, independently of analyser assistance.
    #[must_use]
    pub const fn unit_profile(&self) -> &'static tcl_dialect::DialectProfile {
        self.unit_profile
    }

    /// Share the immutable availability generation without resolving its label.
    #[must_use]
    pub fn context_registry(&self) -> Arc<tcl_registry::model::ContextRegistry> {
        Arc::clone(&self.context)
    }

    /// Borrow the actual immutable command store and complete availability.
    #[must_use]
    pub fn borrowed_context_registry(&self) -> &tcl_registry::model::ContextRegistry {
        &self.context
    }

    /// Borrow the complete retained authoring availability context. This
    /// metadata supplies no loaded package, runtime table or execution grant.
    #[must_use]
    pub fn availability_context(&self) -> &tcl_registry::model::ResolvedContext {
        self.context.context()
    }

    /// Exact body lexer configuration, before document-offset BOM handling.
    #[must_use]
    pub const fn lexer_config(&self) -> tcl_lexer::LexerConfig {
        self.config
    }
}

impl std::fmt::Debug for ResolvedAnalysisInput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ResolvedAnalysisInput")
            .field("profile", &self.profile)
            .field("unit_profile", &self.unit_profile)
            .field("context", self.context.context())
            .field("config", &self.config)
            .field("vendor_source_policy", &self.vendor_source_policy)
            .field("script_encoding", &self.script_encoding)
            .finish_non_exhaustive()
    }
}

/// Whether two availability contexts are the same registry generation by
/// value: an equal resolved context assembled over a command store with an
/// equal semantic key. Assembly is a function of those two, so independently
/// assembled equal generations answer every query alike.
#[must_use]
pub fn same_context_generation(
    left: &Arc<tcl_registry::model::ContextRegistry>,
    right: &Arc<tcl_registry::model::ContextRegistry>,
) -> bool {
    Arc::ptr_eq(left, right)
        || (left.context() == right.context()
            && (Arc::ptr_eq(left.commands(), right.commands())
                || left.commands().facts().snapshot().semantic_key()
                    == right.commands().facts().snapshot().semantic_key()))
}

impl ResolvedAnalysisInput {
    /// Equality with the registry generation compared by value rather than
    /// by allocation, for a memo whose entries must recur when an equal
    /// generation is assembled again.
    #[must_use]
    pub fn same_by_generation(&self, other: &Self) -> bool {
        self.profile.cache_key() == other.profile.cache_key()
            && self.unit_profile.cache_key() == other.unit_profile.cache_key()
            && self.config == other.config
            && self.vendor_source_policy == other.vendor_source_policy
            && self.script_encoding == other.script_encoding
            && self.entry_procedure_frame == other.entry_procedure_frame
            && self.workspace_source_modules == other.workspace_source_modules
            && same_context_generation(&self.context, &other.context)
    }

    /// A hash consistent with [`Self::same_by_generation`].
    pub fn hash_by_generation<H: std::hash::Hasher>(&self, state: &mut H) {
        use std::hash::Hash;
        self.profile.cache_key().hash(state);
        self.unit_profile.cache_key().hash(state);
        self.config.hash(state);
        self.script_encoding.hash(state);
    }
}

impl PartialEq for ResolvedAnalysisInput {
    fn eq(&self, other: &Self) -> bool {
        self.profile.cache_key() == other.profile.cache_key()
            && self.unit_profile.cache_key() == other.unit_profile.cache_key()
            && self.config == other.config
            && self.vendor_source_policy == other.vendor_source_policy
            && self.script_encoding == other.script_encoding
            && self.entry_procedure_frame == other.entry_procedure_frame
            && Arc::ptr_eq(&self.context, &other.context)
    }
}

impl Eq for ResolvedAnalysisInput {}

impl std::hash::Hash for ResolvedAnalysisInput {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.profile.cache_key().hash(state);
        self.unit_profile.cache_key().hash(state);
        self.config.hash(state);
        self.vendor_source_policy.hash(state);
        self.script_encoding.hash(state);
        self.entry_procedure_frame.hash(state);
        Arc::as_ptr(&self.context).hash(state);
    }
}
