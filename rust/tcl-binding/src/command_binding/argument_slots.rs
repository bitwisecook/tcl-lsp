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

//! Original argument slots of a newly compiled procedure declaration: the
//! counted scalar formals in argument order, read from the declaration's
//! retained formal topology. A proposed calling convention, not a frame.

use crate::command_binding::formal_topology::OriginalFormalTopology;
use crate::command_binding::ir::{Module, Procedure};
use crate::command_binding::ir_facts::ModuleBinding;
use tcl_core_types::NameBytes;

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

#[must_use]
pub fn original_procedure_topology<'a>(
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
    #[must_use]
    pub fn from_module(module: &Module, procedure: &Procedure) -> Option<Self> {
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

    #[must_use]
    pub fn topology(&self) -> &OriginalFormalTopology {
        &self.topology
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
