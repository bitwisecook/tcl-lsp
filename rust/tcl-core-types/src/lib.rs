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

//! Dependency-free shared vocabulary for the Tcl runtimes, command cores, and
//! analysis layers.
//!
//! These are the value-less types every Tcl runtime agrees on regardless of its
//! value representation or execution model: the completion [`Code`], the generic
//! [`Completion`] container, and the opaque arena handles
//! ([`NsId`]/[`FrameId`]/[`CommandId`]/[`OoId`]/[`CommandSlot`]/[`VarId`]). It
//! also holds the editor vocabulary the analysis and LSP layers share — the
//! diagnostic [`Severity`] — so the analyser, compiler-checks, CLI, and server
//! name one type rather than each maintaining its own copy.
//!
//! They live in their own leaf crate (depending on nothing) so that pure
//! command logic — `tcl-cmd-core`'s helpers — can name a completion code
//! without transitively pulling in `tcl-bytecode` (which `tcl-runtime-api` needs
//! for `CompileService`). See
//! `docs/design/rust/current-architecture.md` (the crate graph).

#![no_std]

extern crate alloc;

/// Shared naming knowledge, provenance and editor refusal types.
pub mod answer;
pub use answer::{
    Answer, EditorOutcome, Knowledge, NamingAuthority, NamingProvenance, Refusal, UnknownReason,
};

/// Typed allocation keys shared by analysis and runtime adapters.
pub mod semantic_identity;
pub use semantic_identity::{
    BodyUnitRef, CommandRef, FrameRef, IdentityDomain, IdentityInterner, IdentityKey,
    IdentityProvenance, InstanceRef, InterpreterRef, NamespaceRef, PackageRef, SemanticRef,
    VariablePlaceRef,
};

mod artifact_string;
pub use artifact_string::{ArtifactCString, ArtifactStringError, ArtifactStringTable};

mod body_identity;
pub use body_identity::{BodyFrameId, ProcedureId, ProcedureIdIssuer, ProcedureModuleId};

mod native_value;
pub use native_value::{
    NativeCVersion, NativeIntegerRadix, NativeScalarCache, NativeStringStorageIdentity,
};

mod native_hash_order;
pub use native_hash_order::{
    NativeEntryLedger, NativeHashAbi, NativeHashBytePromotion, NativeHashOrder, NativeHashRecipe,
    NativeHashWordWidth,
};

mod native_index;
pub use native_index::{
    NativeIndexCache, NativeIndexLookupFlags, NativeIndexTable, NativeIndexUnavailable,
};

mod resident_string_mutation;
pub use resident_string_mutation::ResidentStringMutation;

mod shared;
pub use shared::Shared;

mod name_bytes;
pub use name_bytes::{
    ByteCommandSlot, ByteNamespacePath, NameBytes, NativeByteCommandSlot, c_string_extent,
};

mod diag_code;
pub use diag_code::{
    DiagCode, DiagFamily, DiagSection, DiagTag, DocRow, OptCategory, UnknownDiagCode,
};

mod recursion;
pub use recursion::{RecursionGuard, RecursionLimit};

/// Shared byte-level scanners used by all Tcl runtime variable parsers.
pub mod naming;

/// A Tcl completion code (`tcl.h` `TCL_OK`..`TCL_CONTINUE`, plus arbitrary user
/// codes from `return -code N` / `try on N`).
///
/// The named variants are `0..=4`; [`Code::Other`] carries any other `int`
/// produced by `return -code N`. It propagates like an exception until a
/// `catch`/`try` reports it, and is never `0..=4` (those canonicalise to the
/// named variants via [`Code::from_int`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Code {
    /// `TCL_OK` — normal completion.
    Ok,
    /// `TCL_ERROR` — an error; `result` is the message, `options` the dict.
    Error,
    /// `TCL_RETURN` — a `return` propagating to the enclosing proc boundary.
    Return,
    /// `TCL_BREAK` — a loop `break`.
    Break,
    /// `TCL_CONTINUE` — a loop `continue`.
    Continue,
    /// A non-standard completion code (any `int` other than `0..=4`), produced
    /// by `return -code N`.
    Other(i32),
}

impl Code {
    /// The integer completion code (`TCL_OK` = 0 … `TCL_CONTINUE` = 4, or the
    /// raw value for [`Code::Other`]) — what `catch` returns and the `-code`
    /// options-dict entry uses.
    #[must_use]
    pub fn as_int(self) -> i64 {
        i64::from(self.as_i32())
    }

    /// The signed native Tcl completion code, as used by interpreter ABIs.
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        match self {
            Code::Ok => 0,
            Code::Error => 1,
            Code::Return => 2,
            Code::Break => 3,
            Code::Continue => 4,
            Code::Other(n) => n,
        }
    }

    /// Map an integer completion code to a [`Code`]: `0..=4` to the named
    /// variants, anything else to [`Code::Other`] (`TclProcessReturn` /
    /// `TclGetCompletionCodeFromObj`).
    #[must_use]
    pub fn from_int(n: i32) -> Code {
        match n {
            0 => Code::Ok,
            1 => Code::Error,
            2 => Code::Return,
            3 => Code::Break,
            4 => Code::Continue,
            other => Code::Other(other),
        }
    }

    /// Whether this is `TCL_OK`.
    #[must_use]
    pub fn is_ok(self) -> bool {
        matches!(self, Code::Ok)
    }
}

/// Provenance of the dictionary transported with a completion.
/// Native private error fields are not an installed `return -options` dictionary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionOptionOrigin {
    /// An actual carried return-options dictionary, preserving its insertion order.
    NativeReturnOptions,
    /// An actual merged private header, whose control keys were removed.
    /// These fields are native out parameters, not inferred dictionary text.
    MergedReturnOptions { code: i32, level: i64 },
    /// Transport of private primitive error fields, with no carried dictionary.
    ErrorMetadata,
}

/// A command/script completion: a code, the result value, and the return
/// options dict. The "result is not a bare string" contract — every dispatch
/// yields this. Generic over the runtime's value type `V`.
#[derive(Debug, Clone)]
pub struct Completion<V> {
    /// The completion code.
    pub code: Code,
    /// The result value (the message when `code == Error`).
    pub result: V,
    /// The return-options dict (carries `-code`/`-level`/`-errorinfo`/…).
    pub options: V,
    /// Whether the transported pairs are an actual carried dictionary.
    pub option_origin: CompletionOptionOrigin,
}

impl<V> Completion<V> {
    /// Construct a completion from its parts.
    pub fn new(code: Code, result: V, options: V) -> Self {
        Self {
            code,
            result,
            options,
            option_origin: CompletionOptionOrigin::NativeReturnOptions,
        }
    }

    /// Transport primitive error fields without inventing a native carried dict.
    pub fn new_error_metadata(code: Code, result: V, options: V) -> Self {
        Self {
            code,
            result,
            options,
            option_origin: CompletionOptionOrigin::ErrorMetadata,
        }
    }

    /// Whether the completion is `TCL_OK`.
    pub fn is_ok(&self) -> bool {
        self.code.is_ok()
    }
}

// -- Opaque handles --
//
// Arena indices into the runtime's storage; they cross the trait boundary, the
// concrete storage behind them does not.

/// A namespace handle (arena id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NsId(pub u32);

/// A call-frame handle (absolute level / arena id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameId(pub usize);

/// A command handle (arena id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandId(pub u32);

/// Stable interpreter-local identity of a `TclOO` object command.
///
/// Tcl command names are mutable display projections: rename changes the
/// visible location, and deferred namespace deletion can leave an old object
/// alive while a new one is published at the same spelling. Runtime OO tables
/// therefore carry this opaque token through class, provider, and active-call
/// relationships instead of recovering identity from command text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OoId(pub u64);

impl core::fmt::Display for OoId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}

/// The injective location of a command in a runtime command table.
///
/// Tcl's fully-qualified display spelling is not an identity: legal lone-colon
/// segment edges can make two different `(namespace, simple name)` pairs render
/// to the same bytes. Runtimes and command consumers keep this pair structured
/// and render it only at Tcl-facing boundaries. `N` is the consumer's stable
/// namespace identity (`NsId` in a runtime, a segment path in static analysis)
/// and `S` is its owned or interned simple command name.
/// Storage ordering compares retained namespace and simple-name fields when
/// those fields have an order. It does not select a Tcl lookup order, naming
/// purpose, namespace incarnation or current command binding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandSlot<S, N = NsId> {
    /// Stable namespace-table owner.
    pub namespace: N,
    /// Simple command name within that table.
    pub simple: S,
}

impl<S, N> CommandSlot<S, N> {
    /// Construct a structured command-table slot.
    pub const fn new(namespace: N, simple: S) -> Self {
        Self { namespace, simple }
    }
}
/// A variable-cell handle (arena id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VarId(pub u32);

/// The global call frame (level 0).
pub const GLOBAL_FRAME: FrameId = FrameId(0);
/// The root (`::`) namespace handle.
pub const ROOT_NS: NsId = NsId(0);

// -- Editor vocabulary --

/// Severity of a diagnostic, shared by the analyser, the compiler-checks
/// pipeline, and the LSP/CLI consumers that lower it.
///
/// Ordered least-to-most severe. The wire form ([`Severity::as_str`]) is the
/// stable lower-case vocabulary every LSP layer consumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Hint — non-actionable suggestion.
    Hint,
    /// Suggestion — minor improvement opportunity.
    Suggestion,
    /// Info — observational note (LSP `Information`), not a problem. Used by the
    /// constant-branch I230/I231 family so it renders as `Information` rather
    /// than collapsing to `Hint`.
    Info,
    /// Warning — likely-incorrect code that still compiles.
    Warning,
    /// Error — definitely-incorrect code.
    Error,
}

impl Severity {
    /// Stable lower-case wire form (`"hint"`, `"suggestion"`, `"info"`,
    /// `"warning"`, `"error"`) — the vocabulary every LSP layer consumes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hint => "hint",
            Self::Suggestion => "suggestion",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_as_int_covers_every_variant() {
        assert_eq!(Code::Ok.as_int(), 0);
        assert_eq!(Code::Error.as_int(), 1);
        assert_eq!(Code::Return.as_int(), 2);
        assert_eq!(Code::Break.as_int(), 3);
        assert_eq!(Code::Continue.as_int(), 4);
        assert_eq!(Code::Other(7).as_int(), 7);
        assert_eq!(Code::Other(-9).as_int(), -9);
    }

    #[test]
    fn code_from_int_maps_named_and_other() {
        assert_eq!(Code::from_int(0), Code::Ok);
        assert_eq!(Code::from_int(1), Code::Error);
        assert_eq!(Code::from_int(2), Code::Return);
        assert_eq!(Code::from_int(3), Code::Break);
        assert_eq!(Code::from_int(4), Code::Continue);
        assert_eq!(Code::from_int(5), Code::Other(5));
        assert_eq!(Code::from_int(-1), Code::Other(-1));
    }

    #[test]
    fn code_round_trips_through_int() {
        for n in -3..=10 {
            // Named codes 0..=4 canonicalise; Other preserves the raw value.
            let c = Code::from_int(n);
            assert_eq!(c.as_int(), i64::from(n));
        }
    }

    #[test]
    fn code_is_ok_only_for_ok() {
        assert!(Code::Ok.is_ok());
        assert!(!Code::Error.is_ok());
        assert!(!Code::Return.is_ok());
        assert!(!Code::Break.is_ok());
        assert!(!Code::Continue.is_ok());
        assert!(!Code::Other(0).is_ok());
    }

    #[test]
    fn code_is_copy_and_eq() {
        let a = Code::Other(42);
        let b = a; // Copy
        assert_eq!(a, b);
        assert_ne!(Code::Ok, Code::Error);
    }

    #[test]
    fn completion_new_and_is_ok() {
        let ok: Completion<i32> = Completion::new(Code::Ok, 1, 0);
        assert_eq!(ok.code, Code::Ok);
        assert_eq!(ok.result, 1);
        assert_eq!(ok.options, 0);
        assert!(ok.is_ok());

        let err: Completion<i32> = Completion::new(Code::Error, -1, 99);
        assert!(!err.is_ok());
        // Clone yields an equal-by-field copy.
        let cloned = err.clone();
        assert_eq!(cloned.code, Code::Error);
        assert_eq!(cloned.result, -1);
        assert_eq!(cloned.options, 99);
    }

    #[test]
    fn opaque_handles_construct_and_compare() {
        assert_eq!(NsId(3).0, 3);
        assert_eq!(FrameId(5).0, 5);
        assert_eq!(CommandId(7).0, 7);
        assert_eq!(OoId(8).0, 8);
        assert_eq!(VarId(9).0, 9);
        // Copy + Eq.
        let n = NsId(1);
        assert_eq!(n, n);
        assert_ne!(NsId(1), NsId(2));
        assert_ne!(FrameId(1), FrameId(2));
        assert_ne!(CommandId(1), CommandId(2));
        assert_ne!(OoId(1), OoId(2));
        assert_ne!(VarId(1), VarId(2));
    }

    #[test]
    fn frame_and_namespace_constants() {
        assert_eq!(GLOBAL_FRAME, FrameId(0));
        assert_eq!(ROOT_NS, NsId(0));
    }

    #[test]
    fn command_slots_keep_namespace_and_simple_identity_separate() {
        let first = CommandSlot::new(NsId(1), ":p");
        let second = CommandSlot::new(NsId(2), "p");
        assert_ne!(first, second);
        assert_eq!(first.simple, ":p");
    }

    #[test]
    fn severity_as_str_covers_every_variant() {
        assert_eq!(Severity::Hint.as_str(), "hint");
        assert_eq!(Severity::Suggestion.as_str(), "suggestion");
        assert_eq!(Severity::Info.as_str(), "info");
        assert_eq!(Severity::Warning.as_str(), "warning");
        assert_eq!(Severity::Error.as_str(), "error");
    }

    #[test]
    fn severity_is_copy_and_eq() {
        let s = Severity::Warning;
        let t = s; // Copy
        assert_eq!(s, t);
        assert_ne!(Severity::Hint, Severity::Error);
    }
}
/// Native array-search cache vocabulary and persistent cursor storage.
pub mod native_array_search;
pub use native_array_search::{
    NativeArraySearchAbi, NativeArraySearchCache, NativeArraySearchChain,
};

mod native_jim_enum;
pub use native_jim_enum::NativeJimOptionCache;

mod native_jim_subcommand;
pub use native_jim_subcommand::NativeJimSubcommandCache;
