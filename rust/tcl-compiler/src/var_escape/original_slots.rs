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

//! Exact slot inputs for source rewrites and retained native frame layouts.

use tcl_binding::command_binding::argument_slots::OriginalDeclaredProcedureArgumentSlots;
use tcl_binding::command_binding::ir::Module;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_core_types::NameBytes;
use tcl_names::variable::{VariableCellKey, VariableExecutionFrame};

/// Join one genuine reached substitution to a declaration's argument slot.
pub trait DeclaredArgumentIncomingRead {
    /// Join one genuine reached substitution to this declaration's argument.
    /// Each physical activation retains its own incoming cell. The declaration
    /// compiler protocol does not supply an existing local-cache index.
    fn incoming_source_read(
        &self,
        access: &tcl_binding::command_binding::SourceVariableAccess,
        ordinal: usize,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<tcl_lowering::ssa::SsaIncomingSlotRead>;
}

impl DeclaredArgumentIncomingRead for OriginalDeclaredProcedureArgumentSlots {
    fn incoming_source_read(
        &self,
        access: &tcl_binding::command_binding::SourceVariableAccess,
        ordinal: usize,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<tcl_lowering::ssa::SsaIncomingSlotRead> {
        let name = self.arguments().names().get(ordinal)?.try_utf8().ok()?;
        if access.source.span.start() < self.declaration_span().start()
            || access.source.span.end() > self.declaration_span().end()
            || access.context_alternatives().is_empty()
            || access.context_residual()
                != tcl_binding::command_binding::SourceVariableReadResidual::Closed
        {
            return None;
        }
        let mut cells = Vec::new();
        for context in access.context_alternatives() {
            if context.original_formal_topology.as_deref() != Some(self.topology())
                || !context.activation_observers_closed()
                || context.dynamic_bindings
                || context.dynamic_traces
            {
                return None;
            }
            let cell =
                context.incoming_activation_slot(&access.original_spelling, name, registry)?;
            if !cells.contains(&cell) {
                cells.push(cell);
            }
        }
        Some(tcl_lowering::ssa::SsaIncomingSlotRead {
            source: access.source.clone(),
            slot: name.to_owned(),
            cells,
        })
    }
}

/// One actual retained native layout slot. Source-formal and escape inventories
/// cannot construct this receipt or establish its current layout incarnation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalNativeFrameSlot {
    entry: std::sync::Arc<tcl_runtime_api::NativeCompilationEntry>,
    layout: tcl_runtime_api::native_compilation::NativeCompiledLocalLayout,
    frame: VariableExecutionFrame,
    name: NameBytes,
    ordinal: u32,
}

impl OriginalNativeFrameSlot {
    /// The procedure entry's borrowed native-frame slot for `cell`, when the
    /// entry's compiled-variable protocol lends one.
    pub fn from_entry(module: &Module, cell: &VariableCellKey) -> Option<Self> {
        use tcl_runtime_api::native_compilation::NativeCompilationFrame;
        use tcl_syntax::naming::{
            NativeCompiledVariableAuthority, NativeCompiledVariableEnvironment,
        };
        let entry = module.source_entry().native_entry.as_ref()?;
        let layout = entry.compiled_local_layout.as_ref()?;
        let protocol = entry.compiled_variable_protocol?;
        if module.top_level_kind != tcl_binding::command_binding::ir::TopLevelKind::Script
            || entry.frame != NativeCompilationFrame::Procedure
            || layout.owner != entry.interpreter
            || layout.token == 0
            || protocol.authority() != NativeCompiledVariableAuthority::Native
            || !protocol.supports_environment(NativeCompiledVariableEnvironment::BorrowFrameSlots)
        {
            return None;
        }
        let frame = tcl_binding::command_binding::source_analysis_frame(
            Some(entry),
            &module.top_level_namespace,
            module.top_level_kind,
        );
        let VariableExecutionFrame::Procedure { identity, .. } = frame.layout() else {
            return None;
        };
        // A lifetime or element key is not an ordinary incoming scalar slot.
        let VariableCellKey::Activation {
            identity: owner,
            simple,
        } = cell
        else {
            return None;
        };
        if owner != identity {
            return None;
        }
        let table = tcl_bytecode_tables::LocalVarTable::from_native_slot_names(&layout.names);
        let ordinal = table.find_native(protocol, simple.as_bytes())?;
        // The comparator may select another counted primary. Its actual key,
        // rather than the requested spelling, must be the represented SSA cell.
        if layout.names.get(ordinal)?.as_ref()? != simple {
            return None;
        }
        Some(Self {
            entry: std::sync::Arc::clone(entry),
            layout: layout.clone(),
            frame,
            name: simple.clone(),
            ordinal: u32::try_from(ordinal).ok()?,
        })
    }

    /// Independently selected entry activation owning this layout use.
    #[must_use]
    pub fn frame(&self) -> &VariableExecutionFrame {
        &self.frame
    }

    /// Exact retained primary, without a display conversion.
    #[must_use]
    pub fn name(&self) -> &NameBytes {
        &self.name
    }

    /// Actual native index, including preceding anonymous slots.
    #[must_use]
    pub const fn ordinal(&self) -> u32 {
        self.ordinal
    }

    /// Retained layout owner and incarnation required by later execution.
    #[must_use]
    pub fn layout(&self) -> &tcl_runtime_api::native_compilation::NativeCompiledLocalLayout {
        &self.layout
    }

    /// Check the actual point's activation, namespace owner and name policy.
    /// Layout currency alone cannot lend this slot to a different frame.
    #[must_use]
    pub fn matches_current_activation(
        &self,
        context: &tcl_binding::var_resolve::ResolveContext,
    ) -> bool {
        let VariableExecutionFrame::Procedure { identity, .. } = self.frame.layout() else {
            return false;
        };
        let Some(namespace) = self.frame.namespace_identity() else {
            return false;
        };
        let Some(policy) = self.entry.execution_name_policy() else {
            return false;
        };
        context.frame_kind == tcl_binding::var_resolve::VariableFrameKind::Local
            && context.activation.as_ref() == Some(identity)
            && context.selected_frame.is_none()
            && context.namespace_identity.as_ref() == Some(namespace)
            && context.execution_name_policy == Some(policy)
    }

    /// Recheck the complete native compilation world, separately from contents
    /// and observers. Equal labels or a later source layout cannot replace it.
    #[must_use]
    pub fn matches_entry(&self, entry: &tcl_runtime_api::NativeCompilationEntry) -> bool {
        self.entry.same_compilation_world(entry)
            && entry.compiled_local_layout.as_ref() == Some(&self.layout)
    }
}
