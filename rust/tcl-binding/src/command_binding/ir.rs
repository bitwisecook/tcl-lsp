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

//! The structured IR as binding fills it: [`tcl_ir`]'s types with their
//! facts slots holding [`BindingReceipts`]' records ([`super::ir_facts`]).

use crate::signature_scan::receipts::BindingReceipts;

pub use super::byte_source_namespace::OriginalByteSourceNamespace;
pub use super::definition_script::DefinitionScriptLayout;
pub use super::definition_script::OriginalDefinitionScriptSource;
pub use super::source_bpf::{SourceBpfClosedEffects, SourceBpfModuleContext};
pub use tcl_ir::{
    CommandEvaluation, DeclaredFrameEffects, DeferredWrites, ExecutionNamespace, ForeachIterator,
    HandlerMatch, MethodCoordinate, MethodKind, NO_DEFERRED_WRITES, OoDefinitionEvidence,
    OriginalArgvInventoryDisposition, ProcedureBindingRequirements, ProcedureBodyKind, ProcedureId,
    ProcedureIdIssuer, ReferenceBodies, ReferenceImport, SourceBpfCommand, SpliceSite,
    StatementResultUse, SwitchMode, SyntheticMarker, TopLevelKind, WordEffectsHost,
    for_each_script_mut, for_each_statement, statements_have_opaque_native_accesses,
    when_event_name,
};

/// [`tcl_ir::CarriedInstalledLowerings`] carrying binding's facts.
pub type CarriedInstalledLowerings = tcl_ir::CarriedInstalledLowerings<BindingReceipts>;
/// [`tcl_ir::ClassRelation`] carrying binding's facts.
pub type ClassRelation = tcl_ir::ClassRelation<BindingReceipts>;
/// [`tcl_ir::CommandBindingSite`] carrying binding's facts.
pub type CommandBindingSite = tcl_ir::CommandBindingSite<BindingReceipts>;
/// [`tcl_ir::CommandBindingSites`] carrying binding's facts.
pub type CommandBindingSites = tcl_ir::CommandBindingSites<BindingReceipts>;
/// [`tcl_ir::CommandBindingSiteTable`] carrying binding's facts.
pub type CommandBindingSiteTable = tcl_ir::CommandBindingSiteTable<BindingReceipts>;
/// [`tcl_ir::CommandTokens`] carrying binding's facts.
pub type CommandTokens = tcl_ir::CommandTokens<BindingReceipts>;
/// [`tcl_ir::IfClause`] carrying binding's facts.
pub type IfClause = tcl_ir::IfClause<BindingReceipts>;
/// [`tcl_ir::MethodDef`] carrying binding's facts.
pub type MethodDef = tcl_ir::MethodDef<BindingReceipts>;
/// [`tcl_ir::MethodInventory`] carrying binding's facts.
pub type MethodInventory = tcl_ir::MethodInventory<BindingReceipts>;
/// [`tcl_ir::Module`] carrying binding's facts.
pub type Module = tcl_ir::Module<BindingReceipts>;
/// [`tcl_ir::Procedure`] carrying binding's facts.
pub type Procedure = tcl_ir::Procedure<BindingReceipts>;
/// [`tcl_ir::ProcedureInventory`] carrying binding's facts.
pub type ProcedureInventory = tcl_ir::ProcedureInventory<BindingReceipts>;
/// [`tcl_ir::Script`] carrying binding's facts.
pub type Script = tcl_ir::Script<BindingReceipts>;
/// [`tcl_ir::SourceIrulesEventBody`] carrying binding's facts.
pub type SourceIrulesEventBody = tcl_ir::SourceIrulesEventBody<BindingReceipts>;
/// [`tcl_ir::Statement`] carrying binding's facts.
pub type Statement = tcl_ir::Statement<BindingReceipts>;
/// [`tcl_ir::SwitchArm`] carrying binding's facts.
pub type SwitchArm = tcl_ir::SwitchArm<BindingReceipts>;
/// [`tcl_ir::TryHandler`] carrying binding's facts.
pub type TryHandler = tcl_ir::TryHandler<BindingReceipts>;

/// A one-command [`Statement::NativeCall`] over `bytes`, for tests that
/// build IR by hand.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub fn native_call_for_test(bytes: &[u8]) -> Statement {
    let image = tcl_lexer::SourceImage::native(bytes);
    // dialect-drift-ok: a test-support fixture constructor
    let config = tcl_lexer::LexerConfig::default();
    let tokens = tcl_lexer::Lexer::with_source_image(&image, config)
        .tokenise_all()
        .expect("complete original native words");
    let groups = tcl_lexer::group_commands_bytes(&tokens, image.bytes(), config);
    assert_eq!(groups.len(), 1, "one native invocation");
    let words: Vec<_> = groups[0]
        .words
        .iter()
        .map(|word| {
            tcl_lexer::word_parts::NativeWord::from_group(image.clone(), config, &tokens, word)
                .expect("original token word extent")
        })
        .collect();
    let first = words.first().expect("command head");
    let last = words.last().expect("final operand");
    Statement::NativeCall {
        span: tcl_lexer::Span::new(first.span().start(), last.span().end()),
        words,
    }
}
