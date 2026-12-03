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

use crate::command_binding::formal_topology::OriginalFormalTopology;
use crate::command_binding::ir::{Module, Procedure};
use crate::command_binding::ir_facts::ModuleBinding;
use tcl_core_types::NameBytes;
use tcl_names::variable::{VariableCellKey, VariableExecutionFrame};

/// Original fixed scalar argument slots for a proposed source calling convention.
/// These ordinals are argument positions, never a physical compiled-local layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalScalarArgumentSlots {
    input: tcl_names::word::SignatureSourceNameKey,
    names: Vec<NameBytes>,
}

impl OriginalScalarArgumentSlots {
    pub(crate) fn from_topology(topology: &OriginalFormalTopology) -> Option<Self> {
        if topology
            .parameters()
            .iter()
            .any(|formal| formal.default.is_some())
        {
            return None;
        }
        let names = topology.fixed_scalar_binding_names(topology.parameters().len())?;
        if names.len() != topology.parameters().len() {
            return None;
        }
        if names
            .iter()
            .enumerate()
            .any(|(index, name)| names[..index].contains(name))
        {
            return None;
        }
        Some(Self {
            input: topology.original_input().clone(),
            names,
        })
    }

    pub(crate) fn independent_compiler_arguments(
        &self,
        protocol: tcl_syntax::naming::NativeCompiledVariableProtocol,
    ) -> bool {
        self.names.iter().enumerate().all(|(index, name)| {
            self.names.iter().position(|candidate| {
                protocol.compiled_local_names_equal(candidate.as_bytes(), name.as_bytes())
            }) == Some(index)
        })
    }

    /// Actual counted scalar formal keys in argument order.
    #[must_use]
    pub fn names(&self) -> &[NameBytes] {
        &self.names
    }

    /// Complete original `ParamList` producer, independent of activation entry.
    #[must_use]
    pub fn original_input(&self) -> &tcl_names::word::SignatureSourceNameKey {
        &self.input
    }

    /// Exact argument position; display labels cannot select this ordinal.
    #[must_use]
    pub fn ordinal(&self, original: &[u8]) -> Option<u32> {
        u32::try_from(
            self.names
                .iter()
                .position(|name| name.as_bytes() == original)?,
        )
        .ok()
    }
}

pub(crate) fn original_procedure_topology<'a>(
    module: &'a Module,
    procedure: &Procedure,
) -> Option<&'a OriginalFormalTopology> {
    let mut selected = None;
    for body in module
        .facts
        .procedure_implementation_bodies
        .iter()
        .filter(|body| {
            body.allocation
                .matches_source_declaration_image(&module.source, procedure.span.start())
                && procedure.body.executed_source.as_deref() == Some(&body.source)
        })
    {
        let topology = body.original_parameters.as_ref()?;
        let input = topology.original_input();
        if input.source_image() != &module.source
            || input.lexer_config() != module.native_lexer_config()
        {
            return None;
        }
        if selected.is_some_and(|previous| previous != topology) {
            return None;
        }
        selected = Some(topology);
    }
    selected
}

#[doc(hidden)]
#[must_use]
pub fn original_procedure_argument_slots(
    module: &Module,
    procedure: &Procedure,
) -> Option<OriginalScalarArgumentSlots> {
    let topology = original_procedure_topology(module, procedure)?;
    let slots = OriginalScalarArgumentSlots::from_topology(topology)?;
    let protocol = module
        .source_entry()
        .options()
        .compiled_variable_protocol()?;
    // A formal prefix precedes every body allocation. Validate first-primary
    // selection independently of argument binding; full byte uniqueness alone
    // does not close C's bounded CString compiler comparison.
    slots
        .independent_compiler_arguments(protocol)
        .then_some(slots)
}

/// Argument positions in a newly compiled original procedure declaration.
/// This receipt selects a proposed calling convention, not a borrowed frame's
/// compiled-local cache. Admission, contents and observer closure are separate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalDeclaredProcedureArgumentSlots {
    arguments: OriginalScalarArgumentSlots,
    topology: std::sync::Arc<OriginalFormalTopology>,
    declaration: tcl_lexer::Span,
    protocol: tcl_syntax::naming::NativeCompiledVariableProtocol,
}

impl OriginalDeclaredProcedureArgumentSlots {
    pub(crate) fn from_module(module: &Module, procedure: &Procedure) -> Option<Self> {
        use tcl_syntax::naming::NativeCompiledVariableEnvironment;
        if module.source_entry().compilation_scope
            != tcl_runtime_api::SourceCompilationScope::WholeModule
        {
            return None;
        }
        let protocol = module
            .source_entry()
            .options()
            .compiled_variable_protocol()?;
        if !protocol.supports_environment(NativeCompiledVariableEnvironment::DeclareProcedure) {
            return None;
        }
        let topology = original_procedure_topology(module, procedure)?;
        let arguments = original_procedure_argument_slots(module, procedure)?;
        Some(Self {
            arguments,
            topology: std::sync::Arc::new(topology.clone()),
            declaration: procedure.span,
            protocol,
        })
    }

    /// Join one genuine reached substitution to this declaration's argument.
    /// Each physical activation retains its own incoming cell. The declaration
    /// compiler protocol does not supply an existing local-cache index.
    pub(crate) fn incoming_source_read(
        &self,
        access: &crate::command_binding::SourceVariableAccess,
        ordinal: usize,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<crate::ssa::SsaIncomingSlotRead> {
        let name = self.arguments.names().get(ordinal)?.try_utf8().ok()?;
        if access.source.span.start() < self.declaration.start()
            || access.source.span.end() > self.declaration.end()
            || access.context_alternatives().is_empty()
            || access.context_residual()
                != crate::command_binding::SourceVariableReadResidual::Closed
        {
            return None;
        }
        let mut cells = Vec::new();
        for context in access.context_alternatives() {
            if context.original_formal_topology.as_deref() != Some(self.topology.as_ref())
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
        Some(crate::ssa::SsaIncomingSlotRead {
            source: access.source.clone(),
            slot: name.to_owned(),
            cells,
        })
    }

    /// Original fixed counted argument keys and calling-convention ordinals.
    #[must_use]
    pub const fn arguments(&self) -> &OriginalScalarArgumentSlots {
        &self.arguments
    }

    /// Independently selected compiler recipe for creating this declaration.
    #[must_use]
    pub const fn protocol(&self) -> tcl_syntax::naming::NativeCompiledVariableProtocol {
        self.protocol
    }

    /// Exact original declaration extent in the retained source image.
    #[must_use]
    pub const fn declaration_span(&self) -> tcl_lexer::Span {
        self.declaration
    }

    pub(crate) fn topology(&self) -> &OriginalFormalTopology {
        &self.topology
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
    pub(crate) fn from_entry(module: &Module, cell: &VariableCellKey) -> Option<Self> {
        use tcl_runtime_api::native_compilation::NativeCompilationFrame;
        use tcl_syntax::naming::{
            NativeCompiledVariableAuthority, NativeCompiledVariableEnvironment,
        };
        let entry = module.source_entry().native_entry.as_ref()?;
        let layout = entry.compiled_local_layout.as_ref()?;
        let protocol = entry.compiled_variable_protocol?;
        if module.top_level_kind != crate::command_binding::ir::TopLevelKind::Script
            || entry.frame != NativeCompilationFrame::Procedure
            || layout.owner != entry.interpreter
            || layout.token == 0
            || protocol.authority() != NativeCompiledVariableAuthority::Native
            || !protocol.supports_environment(NativeCompiledVariableEnvironment::BorrowFrameSlots)
        {
            return None;
        }
        let frame = crate::command_binding::source_analysis_frame(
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
    pub(crate) fn matches_current_activation(
        &self,
        context: &crate::var_resolve::ResolveContext,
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
        context.frame_kind == crate::var_resolve::VariableFrameKind::Local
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

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_lexer::{LexerConfig, SourceImage, Span};
    use tcl_native_model::InvocationDialect;
    use tcl_syntax::word_rules::WordValueRules;

    fn topology(parameters: &[u8], engine: &str) -> OriginalFormalTopology {
        let dialect = InvocationDialect::of_point(
            tcl_dialect::model::DialectPoint::of_dialect_name(Some(engine)).unwrap(),
        );
        let config = LexerConfig::from_grammar(dialect.lexer_grammar);
        let mut source = b"proc p ".to_vec();
        source.extend_from_slice(parameters);
        source.extend_from_slice(b" {return}");
        let image = SourceImage::native(source.as_slice());
        let words = tcl_lexer::native_script_words_in(
            image.clone(),
            Span::new(0, u32::try_from(image.len()).unwrap()),
            config,
        )
        .unwrap();
        let input = tcl_names::word::SignatureSourceNameKey::from_original_native_word(
            &words.commands[0].words[2],
            WordValueRules::from_config(&config),
            dialect.authored_name_policy().unwrap(),
        )
        .unwrap();
        OriginalFormalTopology::from_original_key(input, dialect).unwrap()
    }

    #[test]
    // Implementation contract: naming.variable.aot-original-slot-purpose
    // docs/design/analysis/name-resolution-proofs/aot-original-slot-purpose.md
    fn original_argument_slots_keep_counted_order_and_reject_nonpositional_bindings() {
        for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let original = topology(br"{a {b} n\uD800}", engine);
            let slots = OriginalScalarArgumentSlots::from_topology(&original).unwrap();
            assert_eq!(
                slots.names(),
                &[
                    NameBytes::from(b"a"),
                    NameBytes::from(b"b"),
                    NameBytes::from(b"n\xed\xa0\x80")
                ],
                "{engine}"
            );
            assert_eq!(slots.ordinal(b"n\xed\xa0\x80"), Some(2), "{engine}");
            assert_eq!(slots.ordinal(br"n\uD800"), None, "{engine}");
            assert_eq!(slots.original_input(), original.original_input());
            for rejected in [b"{a a}".as_slice(), b"{a {optional DEFAULT}}", b"{a args}"] {
                assert!(
                    OriginalScalarArgumentSlots::from_topology(&topology(rejected, engine))
                        .is_none(),
                    "{engine}"
                );
            }
        }
        assert!(
            OriginalScalarArgumentSlots::from_topology(&topology(b"{&linked}", "jim")).is_none()
        );
    }

    #[test]
    // Native proof: naming.variable.compiled-versus-runtime-root-purpose
    // docs/design/analysis/name-resolution-proofs/variable.compiled-versus-runtime-root-purpose.md
    fn original_argument_primary_collision_matches_retained_native_compiled_results() {
        // Only the C8.6+ equal-count comparison/result is borrowed from this
        // capture. The separate receipt tests do not infer native layout data.
        for (engine, captured) in [
            (
                "tcl8.6",
                include_str!(
                    "../../../tcl-vm/tests/data/native_formal_slots/compiled-local-names-8.6.18.jsonl"
                ),
            ),
            (
                "tcl9.0",
                include_str!(
                    "../../../tcl-vm/tests/data/native_formal_slots/compiled-local-names-9.0.4.jsonl"
                ),
            ),
            (
                "tcl9.1",
                include_str!(
                    "../../../tcl-vm/tests/data/native_formal_slots/compiled-local-names-9.1.0.jsonl"
                ),
            ),
        ] {
            let row = captured
                .lines()
                .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                .find(|row| {
                    row["case"] == "nul-equal-length"
                        && row["path"] == "two-original-formals"
                        && row["op"] == "compiled-and-dynamic-invocation"
                })
                .unwrap();
            assert_eq!(row["code"], 0);
            assert_eq!(
                row["result"],
                "30204f4e452030204f4e452030204f4e4520302054574f"
            );
            let original = topology(b"{k\0a k\0b}", engine);
            let arguments = OriginalScalarArgumentSlots::from_topology(&original).unwrap();
            assert_eq!(arguments.ordinal(b"k\0b"), Some(1));
            let protocol = InvocationDialect::of_point(
                tcl_dialect::model::DialectPoint::of_dialect_name(Some(engine)).unwrap(),
            )
            .native_compiled_variable_protocol()
            .unwrap();
            assert!(
                !arguments.independent_compiler_arguments(protocol),
                "{engine}"
            );
            assert_eq!(
                original.first_compiled_formal_name(b"k\0b", protocol, false),
                Some(b"k\0a".as_slice())
            );
        }
    }
}
