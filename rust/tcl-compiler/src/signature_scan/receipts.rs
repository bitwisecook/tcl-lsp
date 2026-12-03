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

//! Binding's receipts for the model records: the one [`Receipts`]
//! implementation. The analyser's `types` module names the records'
//! aliases.

use tcl_model::procedure::{ParamDef, SourceFormalCountProjection};
use tcl_model::receipts::{ClassReceipts, FormalCountReceipt, Receipts, SourceCommandReceipt};

use super::formal_count::SourceFormalCount;
use super::scope::{SignatureSourceCommand, SignatureSourceLookup, SignatureSourceNameInput};
use crate::analyser::types::{
    OriginalSourceClassRelationLedger, OriginalSourceMemberLedger, OriginalSourcePropertyLedger,
    OriginalSourceSpecialMemberLedger,
};

/// The receipts binding issues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BindingReceipts;

impl Receipts for BindingReceipts {
    type Command = SignatureSourceCommand;
    type FormalCount = SourceFormalCount;
    type Lookup = SignatureSourceLookup;
    type NameInput = SignatureSourceNameInput;
}

/// The class ledgers are the analyser's source records, which binding reads.
impl ClassReceipts for BindingReceipts {
    type MemberLedger = OriginalSourceMemberLedger;
    type SpecialMemberLedger = OriginalSourceSpecialMemberLedger;
    type PropertyLedger = OriginalSourcePropertyLedger;
    type RelationLedger = OriginalSourceClassRelationLedger;
}

impl SourceCommandReceipt for SignatureSourceCommand {
    fn source_spelling(&self) -> Option<String> {
        Self::source_spelling(self)
    }
}

impl FormalCountReceipt for SourceFormalCount {
    fn projection(&self, params: &[ParamDef], computed: bool) -> SourceFormalCountProjection {
        Self::projection(self, params, computed)
    }
}
