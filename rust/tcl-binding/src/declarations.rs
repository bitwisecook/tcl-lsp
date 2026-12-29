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

//! The declaration records binding issues and reads back from a finished
//! report: the procedure, class and method aliases at binding's receipts, the
//! original class ledgers and configurations, the logical procedure and class
//! cards, and the occurrence rows a body report carries.

use crate::signature_scan::receipts::BindingReceipts;

mod logical_members;
mod logical_procedures;
mod occurrence_records;
mod original_configurations;
mod original_member_context;
mod original_members;
mod original_properties;
mod original_relations;
mod original_special_members;

pub use logical_members::{
    LogicalSourceClassDeclaration, LogicalSourceMemberDeclaration, LogicalSourceMemberInsertion,
    LogicalSourceRelationStatement, LogicalSourceSelfSelector,
};
pub use logical_procedures::{LogicalSourceProcedureDeclaration, original_header_matches};
pub use occurrence_records::{
    AutoPathEntry, AutoPathForm, DynamicVariableNameSite, InstanceCommandBinding, NamespaceRef,
    PackageIfneeded, PackageProvide, QualifiedVarRef, RegexPattern,
};
pub use original_configurations::{
    OriginalSourceClassConfiguration, OriginalSourceObjectConfiguration,
};
pub use original_member_context::{
    OriginalLexicalMemberContext, OriginalLexicalNextCall, parameter_arity,
};
pub use original_members::OriginalSourceMethodNameBody;
pub use original_members::{
    OriginalSourceMemberDeclaration, OriginalSourceMemberEffect, OriginalSourceMemberEffectKind,
    OriginalSourceMemberLedger, OriginalSourceMethodMetadata,
};
pub use original_properties::{OriginalSourcePropertyLedger, OriginalSourcePropertyMetadata};
pub use original_relations::{
    OriginalSourceClassRelation, OriginalSourceClassRelationEffect,
    OriginalSourceClassRelationKind, OriginalSourceClassRelationLedger,
};
pub use original_special_members::{
    OriginalSourceSpecialMemberLedger, OriginalSourceSpecialMemberMetadata,
};

/// A procedure declaration with binding's receipts.
pub type ProcDef = tcl_model::procedure::ProcDef<BindingReceipts>;

/// A class record with binding's receipts and the analyser's ledgers.
pub type ClassDef = tcl_model::class_def::ClassDef<BindingReceipts>;

/// Class records other documents write, by qualified name. A name has more
/// than one when several documents create or extend the class.
pub type WorkspaceClassDefs = std::collections::BTreeMap<String, Vec<std::sync::Arc<ClassDef>>>;

/// A class member method with binding's receipts.
pub type MethodDef = tcl_model::class_members::MethodDef<BindingReceipts>;

/// A registry-defined symbol with binding's receipts.
pub type DefinedSymbol = tcl_model::scope::DefinedSymbol<BindingReceipts>;

/// A per-object method with binding's receipts.
pub type ObjectMethodDef = tcl_model::class_members::ObjectMethodDef<BindingReceipts>;
