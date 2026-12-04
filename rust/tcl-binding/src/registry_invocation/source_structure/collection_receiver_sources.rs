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

//! The source collection associations a receiver display reads: one
//! extraction's represented insertion sources and the receiver path that
//! selected them. The unit build captures them from a whole compilation unit;
//! binding reads them through [`OriginalCollectionReceiverSources`].

use super::OriginalRegistryWords;
use crate::command_binding::BodyReport;
use crate::signature_scan::variable_symbol::SignatureSourceVariableOccurrence;
use tcl_lexer::{NativeScriptCommandWords, NativeWord};

/// One genuine insertion schema and its whole inserted constructor syntax.
/// The association is conditional source evidence, never a stored element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalCollectionElementSource {
    writer: OriginalRegistryWords,
    variable: SignatureSourceVariableOccurrence,
    value: NativeWord,
    construction: NativeScriptCommandWords,
    effect: tcl_registry::VarElementsEffect,
}
impl OriginalCollectionElementSource {
    #[must_use]
    pub const fn new(
        writer: OriginalRegistryWords,
        variable: SignatureSourceVariableOccurrence,
        value: NativeWord,
        construction: NativeScriptCommandWords,
        effect: tcl_registry::VarElementsEffect,
    ) -> Self {
        Self {
            writer,
            variable,
            value,
            construction,
            effect,
        }
    }
    /// Exact effect selected by the retained writer schema. A name-concatenating
    /// contribution stays distinct from a whole-element write.
    #[must_use]
    pub const fn source_effect(&self) -> tcl_registry::VarElementsEffect {
        self.effect
    }
    /// The retained original schema for this collection writer.
    #[must_use]
    pub const fn writer(&self) -> &OriginalRegistryWords {
        &self.writer
    }
    /// The original container variable occurrence selected by the writer.
    #[must_use]
    pub const fn original_variable(&self) -> &SignatureSourceVariableOccurrence {
        &self.variable
    }
    /// The original written value operand supplied by the collection writer.
    #[must_use]
    pub const fn original_value(&self) -> &NativeWord {
        &self.value
    }
    /// The complete original constructor invocation supplying the element.
    #[must_use]
    pub const fn construction(&self) -> &NativeScriptCommandWords {
        &self.construction
    }
}

/// Actual extraction schema, original container occurrence and represented
/// insertion sources. Unrepresented contents and execution remain unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalObjectCollectionSourceCandidates {
    extraction: OriginalRegistryWords,
    variable: SignatureSourceVariableOccurrence,
    elements: Vec<OriginalCollectionElementSource>,
    path: OriginalCollectionReceiverPath,
}
impl OriginalObjectCollectionSourceCandidates {
    #[must_use]
    pub const fn new(
        extraction: OriginalRegistryWords,
        variable: SignatureSourceVariableOccurrence,
        elements: Vec<OriginalCollectionElementSource>,
        path: OriginalCollectionReceiverPath,
    ) -> Self {
        Self {
            extraction,
            variable,
            elements,
            path,
        }
    }
    /// The retained original extraction schema and complete invocation.
    #[must_use]
    pub const fn extraction(&self) -> &OriginalRegistryWords {
        &self.extraction
    }
    /// The original container variable occurrence selected by extraction.
    #[must_use]
    pub const fn original_variable(&self) -> &SignatureSourceVariableOccurrence {
        &self.variable
    }
    /// Represented insertion sources, without claiming complete contents.
    #[must_use]
    pub fn elements(&self) -> &[OriginalCollectionElementSource] {
        &self.elements
    }
    /// The original receiver association selected for this extraction.
    #[must_use]
    pub const fn receiver_path(&self) -> &OriginalCollectionReceiverPath {
        &self.path
    }
    /// This source union never closes contents versions or unknown producers.
    #[must_use]
    pub const fn has_unknown_residual(&self) -> bool {
        true
    }
}

/// Exact setter/loop association used by an element receiver. These retain
/// source syntax without claiming an executed assignment or loop iteration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginalCollectionReceiverPath {
    /// A direct original collection-element receiver expression.
    ElementRead,
    /// A receiver retained through its selected original handle assignment.
    HandleAssignment(crate::registry_invocation::OriginalSourceHandleConstruction),
    /// A receiver associated with an original loop source, without an entered iteration.
    LoopBinding {
        /// Actual selected loop schema and original full invocation.
        words: OriginalRegistryWords,
        /// Honest list-field producer; no child word or Native name is issued.
        field: tcl_syntax::word_rules::OriginalSourceListElement,
        /// Actual selected body containing the receiver occurrence.
        body: crate::registry_invocation::OriginalSourceScriptBody,
    },
}

/// The captured collection associations of one original compilation unit, as
/// a receiver display asks them for one whole receiver word.
pub trait OriginalCollectionReceiverSources {
    /// Source constructor associations for one genuine whole receiver word.
    /// Alternatives retain unknown contents; a read is never a selected value.
    fn for_receiver(
        &self,
        source: &str,
        analysis: &dyn BodyReport,
        receiver: &NativeWord,
        offset: u32,
    ) -> Option<OriginalObjectCollectionSourceCandidates>;
}
