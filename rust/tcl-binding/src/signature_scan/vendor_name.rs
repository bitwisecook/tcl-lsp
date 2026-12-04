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

//! Original hosted source names without borrowing a C/Jim recipe.

use tcl_lexer::{LexerConfig, NativeWord, SourceImage, Span};
use tcl_syntax::naming::{VendorSourceNamePolicy, VendorSourceNamePurpose};

/// A complete original hosted source word and independently selected context.
/// Unsupported materialisation still retains this producer; it cannot fall
/// back to a reporting string, C compatibility recipe or another context.
/// Registry operand roles, source advice, execution, storage and edits remain
/// separate consumers of this read-only syntax input.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VendorSourceNameInput {
    original: NativeWord,
    policy: VendorSourceNamePolicy,
}

impl VendorSourceNameInput {
    #[must_use]
    pub fn from_original_word(original: &NativeWord, policy: VendorSourceNamePolicy) -> Self {
        Self {
            original: original.clone(),
            policy,
        }
    }

    /// Full original word, including source channel, grouping and arena.
    #[must_use]
    pub const fn original_word(&self) -> &NativeWord {
        &self.original
    }

    /// Whole original producer image, rather than a name substring.
    #[must_use]
    pub fn source_image(&self) -> &SourceImage {
        self.original.image()
    }

    /// Full original parser configuration, independently of display labels.
    #[must_use]
    pub fn lexer_config(&self) -> LexerConfig {
        self.original.executable_parts().config()
    }

    /// Explicit hosted source context and authoring/observed authority.
    #[must_use]
    pub const fn policy(&self) -> VendorSourceNamePolicy {
        self.policy
    }

    /// Actual complete original word extent; no partial root is forged here.
    #[must_use]
    pub fn span(&self) -> Span {
        self.original.span()
    }

    /// Purpose-selected literal source units, when that producer is supported.
    /// A missing projection leaves the original input owned and unavailable.
    #[must_use]
    pub fn literal_units(&self, purpose: VendorSourceNamePurpose) -> Option<&[u8]> {
        tcl_syntax::naming::vendor_source_literal_units(self.policy, &self.original, purpose)
    }

    /// Nominal root command coordinate from the original authored head.
    /// Shared written-name segmentation handles repeated namespace separators.
    /// This source coordinate supplies no current namespace or runtime lookup;
    /// catalogue and stored-body callers must retain their own applicability.
    #[must_use]
    pub fn root_command_coordinate(&self) -> Option<tcl_core_types::NameBytes> {
        self.root_coordinate(VendorSourceNamePurpose::CommandHead)
    }

    /// Nominal authored procedure coordinate for conservative source collisions.
    /// This supplies no installed procedure, actual namespace or Native recipe.
    #[must_use]
    pub fn root_procedure_coordinate(&self) -> Option<tcl_core_types::NameBytes> {
        let units = self.literal_units(VendorSourceNamePurpose::ProcedureName)?;
        let written = std::str::from_utf8(units).ok()?;
        let simple = tcl_syntax::naming::unroot_rooted_key(written).unwrap_or(written);
        if simple.is_empty() || simple.contains(':') {
            return None;
        }
        self.root_coordinate(VendorSourceNamePurpose::ProcedureName)
    }

    fn root_coordinate(
        &self,
        purpose: VendorSourceNamePurpose,
    ) -> Option<tcl_core_types::NameBytes> {
        let units = self.literal_units(purpose)?;
        let written = std::str::from_utf8(units).ok()?;
        let mut candidates = tcl_syntax::naming::command_resolution_candidates_from_namespace_keys(
            "::",
            &[] as &[&str],
            written,
        );
        (candidates.len() == 1).then_some(())?;
        Some(tcl_core_types::NameBytes::from(
            candidates.pop()?.as_bytes(),
        ))
    }

    /// Complete consumer source/configuration correspondence; no live grant.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, config: LexerConfig) -> bool {
        self.source_image() == image && self.lexer_config() == config
    }
}

/// Actual lexical command site and complete vendor input retained before
/// runtime lookup. A name role or declaration is not inferred from this site.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VendorSourceNameOccurrence {
    site: tcl_names::command::CommandAllocationSite,
    input: VendorSourceNameInput,
    original_words: std::sync::Arc<[NativeWord]>,
    body_origin: Option<std::sync::Arc<crate::registry_invocation::OriginalSourceScriptBodyOrigin>>,
}

impl VendorSourceNameOccurrence {
    #[must_use]
    pub fn new(
        site: &tcl_names::command::CommandAllocationSite,
        original: &NativeWord,
        policy: VendorSourceNamePolicy,
        original_words: std::sync::Arc<[NativeWord]>,
    ) -> Option<Self> {
        (site.source.source_image() == original.image()
            && site.offset == original_words.first()?.group().span.start()
            && original_words.contains(original)
            && original_words.iter().all(|word| {
                word.image() == original.image()
                    && word.executable_parts().config() == original.executable_parts().config()
            })
            && original_words
                .windows(2)
                .all(|words| words[0].span().end() <= words[1].span().start()))
        .then(|| Self {
            site: site.clone(),
            input: VendorSourceNameInput::from_original_word(original, policy),
            original_words,
            body_origin: None,
        })
    }

    #[must_use]
    pub fn with_body_origin(
        mut self,
        origin: Option<&std::sync::Arc<crate::registry_invocation::OriginalSourceScriptBodyOrigin>>,
    ) -> Self {
        self.body_origin = origin.cloned();
        self
    }
    pub(crate) fn body_origin(
        &self,
    ) -> Option<&crate::registry_invocation::OriginalSourceScriptBodyOrigin> {
        self.body_origin.as_deref()
    }
    #[must_use]
    pub fn retained_body_origin(
        &self,
    ) -> Option<std::sync::Arc<crate::registry_invocation::OriginalSourceScriptBodyOrigin>> {
        self.body_origin.clone()
    }
    /// Combine the same lexical occurrence's optional sealed source ancestry.
    /// An ordinary walk cannot erase a previously issued body-role receipt.
    #[must_use]
    pub fn merge_source_origin(&self, other: &Self) -> Option<Self> {
        if self.site != other.site
            || self.input != other.input
            || self.original_words != other.original_words
        {
            return None;
        }
        match (&self.body_origin, &other.body_origin) {
            (Some(left), Some(right)) if left == right => Some(self.clone()),
            (Some(left), Some(right)) => {
                let mut merged = self.clone();
                merged.body_origin = Some(std::sync::Arc::new(left.merge(right)?));
                Some(merged)
            }
            (None, Some(_)) => Some(other.clone()),
            _ => Some(self.clone()),
        }
    }

    /// Genuine pre-walk original command layout, without reached invocation.
    #[must_use]
    pub const fn site(&self) -> &tcl_names::command::CommandAllocationSite {
        &self.site
    }

    /// Complete original word and its independently selected hosted context.
    #[must_use]
    pub const fn name_input(&self) -> &VendorSourceNameInput {
        &self.input
    }

    /// Complete original lexical vector retained by the same pre-walk issuer.
    /// No effective argv, Registry role or handler preparation is inferred.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.original_words
    }
}

/// Registry-selected hosted declaration advice. The authentic original name
/// remains present when its literal units are unsupported. This record grants
/// no canonical command slot, runtime cell, lookup, frame, or source edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorSourceDeclarationMetadata<T> {
    original: VendorSourceNameOccurrence,
    purpose: VendorSourceNamePurpose,
    metadata: T,
}

impl<T> VendorSourceDeclarationMetadata<T> {
    pub fn new(
        original: &VendorSourceNameOccurrence,
        purpose: VendorSourceNamePurpose,
        metadata: T,
    ) -> Self {
        Self {
            original: original.clone(),
            purpose,
            metadata,
        }
    }

    /// Actual selected declaration worker and independently retained word.
    #[must_use]
    pub const fn original_occurrence(&self) -> &VendorSourceNameOccurrence {
        &self.original
    }

    /// Complete hosted source producer; unavailable units never mean absent input.
    #[must_use]
    pub const fn name_input(&self) -> &VendorSourceNameInput {
        self.original.name_input()
    }

    /// Source role selected independently by the genuine Registry worker.
    #[must_use]
    pub const fn purpose(&self) -> VendorSourceNamePurpose {
        self.purpose
    }

    /// Source-card metadata, independent of runtime publication or identity.
    #[must_use]
    pub const fn metadata(&self) -> &T {
        &self.metadata
    }
}
