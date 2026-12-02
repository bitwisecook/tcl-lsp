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

//! The registry side of the native procedure protocol: the trusted core row's
//! descriptor attachment, the procedure-header compile selection, and the
//! definition grammar over invocation arguments. The protocol itself is
//! [`tcl_native_model::native_procedure`].

pub use tcl_native_model::native_procedure::*;

use crate::InvocationArguments;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

/// Descriptor data applied only while preparing actual compiled-in core rows.
/// Reading this data grants no command, compiler or current-registration proof.
#[derive(Debug, Clone, Copy)]
pub struct BuiltinCoreProcedureDescriptor {
    /// Exact builtin command spelling selected by the trusted compiled loader.
    pub name: &'static str,
    /// Required builtin family provider of the canonical source row.
    pub provider: tcl_dialect::model::SpecProvider,
    /// Required analyser hook identity of the trusted source row.
    pub analyser_hook: crate::hooks::AnalyserHookId,
    /// Required complete trait set of the trusted source row.
    pub traits: crate::Traits,
    /// Descriptor attached to the matching trusted row without changing authority.
    pub definition: NativeProcedureDefinitionSpec,
}

/// The registry-owned argv descriptor of the trusted embedded Jim procedure row.
pub const BUILTIN_CORE_PROCEDURE_DESCRIPTORS: &[BuiltinCoreProcedureDescriptor] =
    &[BuiltinCoreProcedureDescriptor {
        name: "proc",
        provider: tcl_dialect::model::SpecProvider::Core(tcl_dialect::model::Family::Jim),
        analyser_hook: crate::hooks::AnalyserHookId::Proc,
        traits: crate::Traits::DEFINES_PROCEDURE.union(crate::Traits::DEFERS_BODY),
        definition: NativeProcedureDefinitionSpec::Core,
    }];

/// One stable descriptor clone per actual compiled-in core row. Repeated core
/// registration retains pointer identity and does not advance its generation.
type CoreDefinitionSpecs = HashMap<usize, &'static crate::CommandSpec>;

/// Complete the trusted embedded Jim procedure row with its typed native argv
/// descriptor. This is called only by compiled-in core-surface registration;
/// ordinary pack loading/installation cannot enter this attachment boundary.
/// No compiler, command token, successful definition or body execution follows.
pub(crate) fn attach_builtin_core_definition(
    spec: &'static crate::CommandSpec,
) -> &'static crate::CommandSpec {
    static ATTACHED: OnceLock<Mutex<CoreDefinitionSpecs>> = OnceLock::new();
    if spec.procedure_definition.is_some() {
        return spec;
    }
    let Some(descriptor) = BUILTIN_CORE_PROCEDURE_DESCRIPTORS
        .iter()
        .find(|descriptor| {
            spec.name == descriptor.name
                && spec.analyser_hook == Some(descriptor.analyser_hook)
                && spec.traits.contains(descriptor.traits)
                && spec.surface.is_some_and(|surface| {
                    surface
                        .iter()
                        .any(|row| row.provider == descriptor.provider)
                })
        })
    else {
        return spec;
    };
    let mut memo = ATTACHED
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    memo.entry(std::ptr::from_ref(spec).addr())
        .or_insert_with(|| {
            let mut attached = spec.clone();
            attached.procedure_definition = Some(descriptor.definition);
            Box::leak(Box::new(attached))
        })
}

/// Select an independently observed procedure-header compiler. This operation
/// never confers stock command identity or executes a procedure body.
#[must_use]
pub fn select_procedure_header(
    header: tcl_dialect::NativeProcedureHeaderCompilation,
    dialect: tcl_native_model::InvocationDialect,
    shapes: &[crate::native_compilation::NativeCompilationWordShape],
    context: crate::native_compilation::NativeCompilationContext,
) -> crate::native_compilation::NativeCompilationSelection {
    use crate::native_compilation::{
        NativeCompilationGuard as Guard, NativeCompilationMode as Mode,
        NativeCompilationSelection as Selection, NativeCompilationWordShape as Shape,
    };
    use tcl_dialect::{NativeProcedureHeaderCompilation as Header, TclVersion, model::Family};
    if context.mode == Mode::Direct
        || header == Header::Absent
        || dialect.family() == Some(Family::Jim)
    {
        return Selection::Generic;
    }
    if header != Header::NoOp
        || dialect.family() != Some(Family::Tcl)
        || context.mode != Mode::BytecodeObject
        || shapes.contains(&Shape::Opaque)
    {
        return Selection::Unknown;
    }
    let Some(version) = dialect.tcl_version else {
        return Selection::Unknown;
    };
    if shapes.contains(&Shape::Expanded) {
        return Selection::Generic;
    }
    Selection::Inline {
        operation: crate::SemanticOperationId::Intrinsic(crate::IntrinsicId::ProcedureNoOp),
        guard: if version == TclVersion::V8_4 {
            Guard::ChunkEntry
        } else {
            Guard::BeforeArguments
        },
    }
}

/// The definition grammar of a [`NativeProcedureDefinitionSpec`] over
/// invocation arguments.
pub trait NativeProcedureDefinitionGrammar {
    /// Select the grammar after the original arguments evaluated.
    #[must_use]
    fn select(self, arguments: InvocationArguments<'_>) -> NativeProcedureDefinitionSelection;

    /// Pure argv positions for authored source. This selects no native result,
    /// formal/static acceptance, installation, frame or execution receipt.
    fn authored_source_positions(
        self,
        arguments: InvocationArguments<'_>,
    ) -> Option<ProcedureArgumentPositions>;

    /// Native operand count under an explicitly selected interpreter policy.
    #[must_use]
    fn arity(self, dialect: Option<tcl_native_model::InvocationDialect>) -> crate::Arity;
}

impl NativeProcedureDefinitionGrammar for NativeProcedureDefinitionSpec {
    fn select(self, arguments: InvocationArguments<'_>) -> NativeProcedureDefinitionSelection {
        self.select_count(arguments.dialect(), arguments.exact_argv_len())
    }

    fn authored_source_positions(
        self,
        arguments: InvocationArguments<'_>,
    ) -> Option<ProcedureArgumentPositions> {
        match self {
            Self::Core => procedure_argument_positions(
                arguments.dialect()?.parameter_grammar()?,
                arguments.exact_argv_len()?,
            ),
        }
    }

    fn arity(self, dialect: Option<tcl_native_model::InvocationDialect>) -> crate::Arity {
        match dialect.and_then(tcl_native_model::InvocationDialect::parameter_grammar) {
            Some(tcl_dialect::ParameterGrammar::Tcl) => crate::Arity::exact(3),
            Some(tcl_dialect::ParameterGrammar::Jim) => crate::Arity::new(3, 4),
            None => crate::Arity::any(),
        }
    }
}

/// Select the native operation's definition shape independently of its name.
#[must_use]
pub fn select_native_procedure_definition(
    arguments: InvocationArguments<'_>,
) -> NativeProcedureDefinitionSelection {
    native_procedure_definition(arguments.dialect(), arguments.exact_argv_len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_native_model::InvocationDialect;

    #[test]
    fn native_noop_selection_retains_versioned_token_capture_boundary() {
        use crate::native_compilation::{
            NativeCompilationContext, NativeCompilationGuard, NativeCompilationMode,
            NativeCompilationSelection, NativeCompilationWordShape,
        };
        use tcl_dialect::NativeProcedureHeaderCompilation as Header;
        let context = NativeCompilationContext {
            mode: NativeCompilationMode::BytecodeObject,
            ..Default::default()
        };
        for version in tcl_dialect::TclVersion::ALL {
            let dialect = InvocationDialect::for_version(version);
            assert_eq!(
                select_procedure_header(
                    Header::NoOp,
                    dialect,
                    &[NativeCompilationWordShape::Substituted],
                    context
                ),
                NativeCompilationSelection::Inline {
                    operation: crate::SemanticOperationId::Intrinsic(
                        crate::IntrinsicId::ProcedureNoOp
                    ),
                    guard: if version == tcl_dialect::TclVersion::V8_4 {
                        NativeCompilationGuard::ChunkEntry
                    } else {
                        NativeCompilationGuard::BeforeArguments
                    },
                }
            );
            assert_eq!(
                select_procedure_header(
                    Header::NoOp,
                    dialect,
                    &[NativeCompilationWordShape::Expanded],
                    context
                ),
                NativeCompilationSelection::Generic
            );
            assert_eq!(
                select_procedure_header(
                    Header::NoOp,
                    dialect,
                    &[NativeCompilationWordShape::Opaque],
                    context
                ),
                NativeCompilationSelection::Unknown
            );
            assert_eq!(
                select_procedure_header(
                    Header::NoOp,
                    dialect,
                    &[],
                    NativeCompilationContext {
                        mode: NativeCompilationMode::Direct,
                        ..context
                    }
                ),
                NativeCompilationSelection::Generic
            );
        }
    }

    #[test]
    fn evaluated_argv_shape_selects_native_body_and_result() {
        let words = ["p", "a", "{x 1}", "set x"];
        let c = InvocationArguments::literals(&words).with_dialect(InvocationDialect::for_version(
            tcl_dialect::TclVersion::V8_6,
        ));
        assert_eq!(
            NativeProcedureDefinitionSpec::Core.select(c),
            NativeProcedureDefinitionSelection::Invalid
        );
        let profile = crate::model::ingress::resolve_environment("jim").unit_profile();
        let jim = InvocationArguments::literals(&words).with_profile(Some(profile));
        assert_eq!(
            NativeProcedureDefinitionSpec::Core.select(jim),
            NativeProcedureDefinitionSelection::Valid(NativeProcedureDefinition {
                name_at: 0,
                parameters_at: 1,
                statics_at: Some(2),
                body_at: 3,
                result: ProcedureDefinitionResult::NameArgument,
            })
        );
        assert_eq!(
            NativeProcedureDefinitionSpec::Core.select(InvocationArguments::literals(&words)),
            NativeProcedureDefinitionSelection::Unknown
        );
    }
}

#[cfg(test)]
mod trusted_core_attachment_controls {
    use super::*;
    use crate::{CommandSpec, Traits, hooks::AnalyserHookId};
    use tcl_dialect::model::{Family, SpecSurface};

    #[test]
    fn trusted_core_attachment_preserves_non_core_and_explicit_rows() {
        static JIM: &[SpecSurface] = &[SpecSurface::core(Family::Jim)];
        let ordinary = Box::leak(Box::new(CommandSpec {
            name: "proc",
            analyser_hook: Some(AnalyserHookId::Proc),
            traits: Traits::DEFINES_PROCEDURE | Traits::DEFERS_BODY,
            ..CommandSpec::DEFAULT
        }));
        assert!(std::ptr::eq(
            attach_builtin_core_definition(ordinary),
            ordinary
        ));
        let explicit = Box::leak(Box::new(CommandSpec {
            name: "proc",
            surface: Some(JIM),
            analyser_hook: Some(AnalyserHookId::Proc),
            traits: Traits::DEFINES_PROCEDURE | Traits::DEFERS_BODY,
            procedure_definition: Some(NativeProcedureDefinitionSpec::Core),
            ..CommandSpec::DEFAULT
        }));
        assert!(std::ptr::eq(
            attach_builtin_core_definition(explicit),
            explicit
        ));
    }
}
