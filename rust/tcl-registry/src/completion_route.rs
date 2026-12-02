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

//! Registry-owned completion routes, including pending procedure unwinding.

use crate::completion::CompletionCode;

/// A pending return, retaining the native eventual code and remaining level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReturnCompletionRoute {
    /// Code released when the remaining return level reaches its boundary.
    pub eventual_code: CompletionCode,
    /// Native pending unwind level. Zero still denotes a pending return when
    /// the released code itself is `return`, as in Jim's return protocol.
    pub remaining_level: u64,
}

/// What an abrupt completion that ends a procedure body hands its caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcedureResult {
    /// No result reaches the caller: an error, a loop exit or a process exit.
    None,
    /// A pending return, whose value is one of the completing invocation's
    /// own argument words.
    InvocationWords,
    /// Another command's result (a tail invocation) or an unresolved code.
    Unknown,
}

/// Completion of one proved invocation after its arguments have evaluated.
/// Unknown is explicit and includes both normal and abrupt continuations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvocationCompletionRoute {
    /// A concrete Tcl completion without pending return options.
    Tcl(CompletionCode),
    /// Finite authored code alternatives without pending return options.
    TclAlternatives(&'static [CompletionCode]),
    /// A pending return whose eventual code and level have been established.
    Return(ReturnCompletionRoute),
    /// Native scheduled tail invocation, retaining its catch-visible code.
    /// The target completion is released by the enclosing procedure boundary.
    Tailcall {
        /// C Tcl uses return (2); Jim uses eval (7).
        code: CompletionCode,
    },
    /// Tail scheduling or validation error; neither completes this script normally.
    TailcallOrError {
        /// Native scheduling code, independently of validation error (1).
        code: CompletionCode,
    },
    /// Immediate interpreter-process exit, outside catch/cleanup handling.
    ProcessExit,
    /// A dynamic return-code option either returns or fails its validation.
    ReturnOrError,
    /// Dynamic exit status either terminates or fails its validation.
    ExitOrError,
    /// Jim exit either emits catch-filterable native code 6 or validation error.
    CatchableExitOrError,
    /// Runtime-dependent normal/abrupt completion with unresolved residue.
    Unknown,
    /// An unresolved catchable non-OK completion; normal continuation is absent.
    UnknownAbrupt,
}

impl InvocationCompletionRoute {
    /// Whether execution can continue with the next statement in this script.
    #[must_use]
    pub const fn normal_possible(self) -> bool {
        match self {
            Self::TclAlternatives(codes) => {
                let mut index = 0;
                while index < codes.len() {
                    if matches!(codes[index], CompletionCode::Ok) {
                        return true;
                    }
                    index += 1;
                }
                false
            }
            _ => matches!(self, Self::Tcl(CompletionCode::Ok) | Self::Unknown),
        }
    }

    /// Whether execution can leave the current script before its next statement.
    #[must_use]
    pub const fn abrupt_possible(self) -> bool {
        match self {
            Self::TclAlternatives(codes) => {
                let mut index = 0;
                while index < codes.len() {
                    if !matches!(codes[index], CompletionCode::Ok) {
                        return true;
                    }
                    index += 1;
                }
                false
            }
            _ => !matches!(self, Self::Tcl(CompletionCode::Ok)),
        }
    }

    /// Concrete catch-visible code, excluding process exit and dynamic unions.
    #[must_use]
    pub const fn immediate_code(self) -> Option<CompletionCode> {
        match self {
            Self::Tcl(code) | Self::Tailcall { code } => Some(code),
            Self::TclAlternatives(codes) => {
                if codes.len() == 1 {
                    Some(codes[0])
                } else {
                    None
                }
            }
            Self::Return(_) => Some(CompletionCode::Return),
            Self::ProcessExit
            | Self::TailcallOrError { .. }
            | Self::ReturnOrError
            | Self::ExitOrError
            | Self::CatchableExitOrError
            | Self::Unknown
            | Self::UnknownAbrupt => None,
        }
    }

    /// What this completion, ending a procedure body, can hand the caller as
    /// the call's result.
    #[must_use]
    pub fn procedure_result(self) -> ProcedureResult {
        const fn ends_without_result(code: CompletionCode) -> bool {
            matches!(
                code,
                CompletionCode::Ok
                    | CompletionCode::Error
                    | CompletionCode::Break
                    | CompletionCode::Continue
            )
        }
        match self {
            Self::Return(_) | Self::ReturnOrError | Self::Tcl(CompletionCode::Return) => {
                ProcedureResult::InvocationWords
            }
            Self::Tcl(code) if ends_without_result(code) => ProcedureResult::None,
            Self::TclAlternatives(codes) if codes.iter().all(|code| ends_without_result(*code)) => {
                ProcedureResult::None
            }
            Self::TclAlternatives(codes)
                if codes
                    .iter()
                    .all(|code| *code == CompletionCode::Return || ends_without_result(*code)) =>
            {
                ProcedureResult::InvocationWords
            }
            Self::ProcessExit | Self::ExitOrError | Self::CatchableExitOrError => {
                ProcedureResult::None
            }
            Self::Tcl(_)
            | Self::TclAlternatives(_)
            | Self::Tailcall { .. }
            | Self::TailcallOrError { .. }
            | Self::Unknown
            | Self::UnknownAbrupt => ProcedureResult::Unknown,
        }
    }

    /// Expand authored finite domains before attaching execution states.
    /// Each abrupt alternative then retains its own exact code at a boundary.
    #[must_use]
    pub fn alternatives(self) -> Vec<Self> {
        match self {
            Self::TclAlternatives(codes) => codes.iter().copied().map(Self::Tcl).collect(),
            Self::TailcallOrError { code } => {
                vec![Self::Tailcall { code }, Self::Tcl(CompletionCode::Error)]
            }
            route => vec![route],
        }
    }

    /// Cross one procedure return boundary. Namespace/eval activations must
    /// retain the route unchanged; allocating a frame alone does not unwind.
    ///
    /// ```
    /// use tcl_registry::completion::CompletionCode;
    /// use tcl_registry::completion_route::{InvocationCompletionRoute, ReturnCompletionRoute};
    /// let route = InvocationCompletionRoute::Return(ReturnCompletionRoute {
    ///     eventual_code: CompletionCode::Ok, remaining_level: 2,
    /// });
    /// assert!(!route.through_procedure_boundary().normal_possible());
    /// assert!(route.through_procedure_boundary().through_procedure_boundary().normal_possible());
    /// ```
    #[must_use]
    pub const fn through_procedure_boundary(self) -> Self {
        match self {
            Self::Return(route) if route.remaining_level > 1 => {
                Self::Return(ReturnCompletionRoute {
                    remaining_level: route.remaining_level - 1,
                    ..route
                })
            }
            Self::Return(ReturnCompletionRoute {
                eventual_code: CompletionCode::Return,
                ..
            }) => {
                // Releasing a native return code starts another pending return
                // with reset options. Jim retains code=return until this point;
                // C Tcl normalises it before the invocation produces its route.
                Self::Return(ReturnCompletionRoute {
                    eventual_code: CompletionCode::Ok,
                    remaining_level: 0,
                })
            }
            Self::Return(route) => Self::Tcl(route.eventual_code),
            Self::TclAlternatives(codes) => {
                let mut index = 0;
                while index < codes.len() {
                    if matches!(codes[index], CompletionCode::Return) {
                        return Self::Unknown;
                    }
                    index += 1;
                }
                self
            }
            Self::Tcl(CompletionCode::Return)
            | Self::ReturnOrError
            | Self::Tailcall { .. }
            | Self::TailcallOrError { .. } => Self::Unknown,
            route => route,
        }
    }

    /// Apply native procedure completion semantics after reducing a pending
    /// return. C rejects raw break/continue escaping a procedure; Jim propagates
    /// them. Codes released by a configured return keep their own identity.
    #[must_use]
    pub fn through_procedure_boundary_in(
        self,
        dialect: Option<tcl_native_model::InvocationDialect>,
    ) -> Self {
        if let Self::TclAlternatives(codes) = self
            && codes
                .iter()
                .any(|code| matches!(code, CompletionCode::Break | CompletionCode::Continue))
            && dialect.map(tcl_native_model::InvocationDialect::procedure_completion_policy)
                != Some(ProcedureCompletionPolicy::Jim)
        {
            return if self.normal_possible() {
                Self::Unknown
            } else {
                Self::UnknownAbrupt
            };
        }
        if matches!(
            self,
            Self::Tcl(CompletionCode::Break | CompletionCode::Continue)
        ) {
            return match dialect
                .map(tcl_native_model::InvocationDialect::procedure_completion_policy)
            {
                Some(ProcedureCompletionPolicy::Tcl) => Self::Tcl(CompletionCode::Error),
                Some(ProcedureCompletionPolicy::Jim) => self,
                Some(ProcedureCompletionPolicy::Unknown) | None => Self::UnknownAbrupt,
            };
        }
        self.through_procedure_boundary()
    }
}

/// Native handling of raw loop completions escaping a procedure activation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProcedureCompletionPolicy {
    /// C Tcl converts raw break/continue to an outside-loop error.
    Tcl,
    /// Jim propagates raw break/continue to the caller.
    Jim,
    /// The selected runtime does not establish either protocol.
    Unknown,
}

/// [`InvocationDialect`](tcl_native_model::InvocationDialect) selectors for this module's types. The types
/// live in the registry core, so the selectors are an extension trait.
pub trait ProcedureCompletionDialect {
    /// The actual engine's procedure boundary, independent of host surfaces.
    #[must_use]
    fn procedure_completion_policy(self) -> ProcedureCompletionPolicy;
}

impl ProcedureCompletionDialect for tcl_native_model::InvocationDialect {
    fn procedure_completion_policy(self) -> ProcedureCompletionPolicy {
        match self.family() {
            Some(tcl_dialect::model::Family::Jim) => ProcedureCompletionPolicy::Jim,
            Some(tcl_dialect::model::Family::Tcl) => ProcedureCompletionPolicy::Tcl,
            _ if self.tcl_version.is_some() => ProcedureCompletionPolicy::Tcl,
            _ => ProcedureCompletionPolicy::Unknown,
        }
    }
}

/// Selected return-options grammar, independent of command availability and
/// native entry. The decoder also requires release, numeric policy and the
/// source or evaluated-argument facet; this selector grants no execution proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnInvocationGrammar {
    /// C Tcl 8.4's fixed return-option vocabulary.
    LegacyTcl,
    /// C Tcl 8.5+ extensible options, interpreted under the actual release.
    OptionsTcl,
    /// Jim's fixed return-option vocabulary and completion rules.
    Jim,
    /// No grammar is selected; only unanimous answers remain available.
    Unknown,
}

impl ReturnInvocationGrammar {
    /// Select return's option vocabulary from the retained engine family and
    /// release. Numeral and lexer overrides do not select another handler.
    /// This describes its grammar, without supplying a compiler or entry.
    #[must_use]
    pub fn for_dialect(dialect: tcl_native_model::InvocationDialect) -> Self {
        Self::for_family_release(dialect.family(), dialect.tcl_version)
    }

    pub(crate) fn for_family_release(
        family: Option<tcl_dialect::model::Family>,
        release: Option<tcl_dialect::TclVersion>,
    ) -> Self {
        if family == Some(tcl_dialect::model::Family::Jim) {
            Self::Jim
        } else {
            match release {
                Some(tcl_dialect::TclVersion::V8_4) => Self::LegacyTcl,
                Some(_) => Self::OptionsTcl,
                None => Self::Unknown,
            }
        }
    }

    pub(crate) fn completion_code_policy(
        self,
        release: Option<tcl_dialect::TclVersion>,
    ) -> crate::completion::CompletionCodePolicy {
        use crate::completion::CompletionCodePolicy as Policy;
        match self {
            Self::Jim => Policy::Jim,
            Self::LegacyTcl => Policy::Tcl8,
            Self::OptionsTcl => match release {
                Some(release) if release >= tcl_dialect::TclVersion::V9_0 => Policy::Tcl9,
                Some(_) => Policy::Tcl8,
                None => Policy::Unknown,
            },
            Self::Unknown => Policy::Unknown,
        }
    }
}

/// Mutable-state envelope of a native return after argv evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReturnStateEffect {
    /// Only result/return-option storage changes; no error globals are written.
    ResultAndCompletion,
    /// Error or unresolved options may materialise observable error globals.
    MayMaterialiseError,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_native_model::InvocationDialect;

    #[test]
    fn procedure_boundaries_distinguish_raw_loop_codes_from_released_returns() {
        let c = InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
        let jim = InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
            tcl_dialect::model::Release::JIM_0_84,
        ));
        for code in [CompletionCode::Break, CompletionCode::Continue] {
            let raw = InvocationCompletionRoute::Tcl(code);
            assert_eq!(
                raw.through_procedure_boundary_in(Some(c)),
                InvocationCompletionRoute::Tcl(CompletionCode::Error)
            );
            assert_eq!(raw.through_procedure_boundary_in(Some(jim)), raw);
            assert_eq!(
                raw.through_procedure_boundary_in(None),
                InvocationCompletionRoute::UnknownAbrupt
            );
            let configured = InvocationCompletionRoute::Return(ReturnCompletionRoute {
                eventual_code: code,
                remaining_level: 1,
            });
            assert_eq!(configured.through_procedure_boundary_in(Some(c)), raw);
            assert_eq!(configured.through_procedure_boundary_in(Some(jim)), raw);
        }
    }

    #[test]
    fn procedure_result_names_what_reaches_the_caller() {
        use super::ProcedureResult::{InvocationWords, None, Unknown};
        use InvocationCompletionRoute as Route;
        let pending = Route::Return(ReturnCompletionRoute {
            eventual_code: CompletionCode::Ok,
            remaining_level: 1,
        });
        for (route, expected) in [
            (pending, InvocationWords),
            (Route::ReturnOrError, InvocationWords),
            (Route::Tcl(CompletionCode::Return), InvocationWords),
            (
                Route::TclAlternatives(&[CompletionCode::Return, CompletionCode::Error]),
                InvocationWords,
            ),
            (Route::Tcl(CompletionCode::Error), None),
            (Route::Tcl(CompletionCode::Break), None),
            (Route::ProcessExit, None),
            (Route::ExitOrError, None),
            (Route::Tcl(CompletionCode::Other(5)), Unknown),
            (
                Route::Tailcall {
                    code: CompletionCode::Return,
                },
                Unknown,
            ),
            (Route::Unknown, Unknown),
            (Route::UnknownAbrupt, Unknown),
        ] {
            assert_eq!(route.procedure_result(), expected, "{route:?}");
        }
    }
}
