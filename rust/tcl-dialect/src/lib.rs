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

//! Foundational dialect vocabulary for the whole Tcl toolchain.
//!
//! This crate is the single owner of what a *dialect* means:
//!
//! - `SpecSurface` — the compact membership bitflags commands and options
//!   are tagged with (the availability atom).
//! - [`TclVersion`] — the ordered Tcl release enum behaviour/const-fold
//!   semantics key off.
//! - [`LexerGrammar`] / [`BracedVarStyle`] / [`ArrayIndexSyntax`] / [`ExprCommentStyle`] /
//!   [`NumberSyntax`] — the
//!   dialect-derived lexing grammar knobs.
//! - [`DialectProfile`] — one interned profile per canonical dialect,
//!   resolved once at ingest and threaded everywhere.
//! - [`LibraryPin`] / [`LibraryVersion`] / [`VersionKey`] — the
//!   versioned-library axis (§7.1, D5): which packages a profile ships
//!   ambiently and at what version floor.
//!
//! It deliberately depends only on `tcl-core-types` so every layer —
//! `tcl-lexer` and `tcl-syntax` *below* the registry included — can consume
//! the same source of truth without a dependency cycle. Dialect *detection*
//! heuristics (which need the lexer) stay in `tcl-registry::dialects`.
//!
//! See `docs/design/registry/dialect-profile-model.md` for the full model.

#![deny(missing_docs)]

mod expression_arguments;
pub use expression_arguments::ExpressionArguments;

mod arithmetic;
pub mod build_info;
mod command_grammar;
pub use command_grammar::{
    BinaryFormats, BinaryGrammar, ClockFormatGrammar, ClockFreeScan, ClockGrammar, ClockOptionNoun,
    ClockUnits, ScanConversions, ScanGrammar, ScanIntWidth,
};
mod expr_number;
mod grammar;
mod library;
pub mod model;
mod profile;
pub mod release_facts;
pub mod release_policy;
mod release_unicode;
pub use release_unicode::CharacterClass;
pub mod trace_env;
mod version;

pub use arithmetic::NativeArithmetic;
mod double_string;
pub use double_string::{DoubleFormat, DoubleStringPolicy};
pub use expr_number::{
    ExprNumberLexeme, JimExpressionNumberKind, NanPayloadLexeme, expr_binary_word_operator_at,
    expr_word_operator_boundary_ok, expr_word_operator_right_boundary_ok, is_expr_bareword_byte,
    scan_expr_number, scan_jim_expression_number, scan_nan_payload, tcl84_formal_integer_end,
};
pub use grammar::{
    ArrayIndexSyntax, BraceBackslashNewline, BraceLineContinuation, BracedVarStyle, DoubleSpelling,
    EXPR_WORD_OPERATORS, EscapeSyntax, ExprCommentStyle, LexerGrammar, ListParse, NumberSpelling,
    NumberSyntax, QuoteTermination, SourceLineEndings, VarSyntax, WordSeparators,
    expr_word_operator_since, grammar_of_dialect_name, is_expr_word_operator,
};
pub use library::{LibraryPin, LibraryVersion, LibraryVersionOverrides, VersionKey};
pub use profile::{DialectFileExtension, DialectProfile, DialectProfileKey, EvaluationEvidence};
pub use version::{
    ByteStringEncoding, CharacterUnits, ConcatPolicy, CorePackage, CorePackageRole,
    DirectPackageFile, DirectPackageFileBytes, DirectPackageFileKind, FrameLevelPresence,
    IndexGrammar, IndexIntegerWidth, IndexSyntax, InterpreterProtocol, LeaveTraceResult,
    ListSetBounds, NamespaceImportBinding, NativeProcedureHeaderCompilation, PackageDiagnostic,
    PackagePrefer, PackageProtocol, ParameterGrammar, ProcessExitConversion, RegexStartGrammar,
    RegexSubjectStart, RequirementBytesValidationError, RequirementValidationError,
    StringCharacterModel, TclVersion, Ternary, UnitRun, VariableContainerModel,
    VariableLinkBinding, VariableLookupPolicy, compare_versions, compare_versions_bytes_for,
    compare_versions_for, exact_requirement, package_requirement_bounds_for,
    package_version_prefix_for, select_package_version, select_package_version_bytes_for,
    select_package_version_exact_bytes_for, select_package_version_exact_for,
    select_package_version_for, validate_requirement, validate_requirement_bytes_for,
    validate_requirement_for, validate_version, validate_version_bytes_for, validate_version_for,
    version_in_any_window, version_is_stable, version_is_stable_bytes_for, version_is_stable_for,
    version_matches_exact_bytes_for, version_matches_exact_for, version_satisfies,
    version_satisfies_bytes_for, version_satisfies_for,
};

/// Crate version string.
///
/// ```
/// assert!(!tcl_dialect::VERSION.is_empty());
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
