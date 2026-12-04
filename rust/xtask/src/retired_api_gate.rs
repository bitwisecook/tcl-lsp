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

//! `retired-api-gate` — the zero-reference gate for the retirements recorded
//! in `docs/design/registry/dialect-and-package-registry-centralisation.md` §3, plus
//! the `head_identity` binding table's retirement (now
//! the realm command-binding state in `tcl_compiler::realm`).
//!
//! It also holds the paths the compiler split retired: the source-syntax
//! modules now in `tcl-source`, and the source-key descriptors now in
//! `tcl-names` (`tcl_compiler::place`, and the namespace, command, origin,
//! variable-cell and signature-name keys under `command_binding`,
//! `var_resolve`, `raw_binding` and `signature_scan`), and the value kernel
//! now in `tcl-values` (`tcl_expr_eval`, the lattice types of `analyses`,
//! the root expression re-exports and the variable-reference cells), and the
//! analysis vocabulary now in `tcl-model` (`bounded_set` and the completion
//! lattice with its root re-exports, the analysis inputs, the class
//! factories, the procedure and class records, the side-effect and
//! analysis-result records, the namespace declaration records, the
//! scope records and the code fixes), and the IR and CFG data types now in
//! `tcl-ir` (`tcl_compiler::{ir, cfg}`, the root IR re-exports and
//! `rebase_script`).
//!
//! It also holds the `one-loader` retirements: the CST pack-loader front
//! end (`load_pack`, `load_pack_cached`, `expand_includes`,
//! `report_extra_speclib_blocks`) and the second cache identity
//! (`LOADER_BUILD`, `eval_snapshot_memoised`), all replaced by design E's
//! evaluation loader behind one cache door.
//!
//! The retired dialect-name validators
//! (`DialectProfile::by_name` / `by_opt_name` / `resolve_known` /
//! `availability_for_name`) and the string-keyed registry doors
//! (`tcl_registry::registry_for_dialect` / `registry_handle_for_dialect`)
//! are deleted, and the profile-keyed cache doors and the `ProfileQueries` trait
//! are `pub(crate)` inside `tcl-registry`. The compiler enforces the deletion
//! for the names that no longer exist; this gate additionally fails on any
//! **textual** reintroduction — a same-named public twin, a revived
//! import, a copy-pasted call — anywhere in the Rust tree, so the retired
//! spelling cannot come back under a fresh definition either.
//!
//! It also holds the `one-vocabulary` retirements: the
//! `StubOverlay` per-document command overlay (gap ruling R1 — stubs are
//! provenance-tagged `SurfaceDeclaration`s now) and the second command-table
//! transition vocabulary (`CommandRegistry::command_table_effect`
//! and `tcl_compiler::alias`'s argument destructuring, both replaced by
//! `CommandBindingTransition` facts).
//!
//! Comment lines are exempt (the ledger and the seam docs cite the retired
//! names as history), as are the crate-internal survivors inside
//! `rust/tcl-registry/src/` (`ProfileQueries` and the cache doors live on
//! there behind `pub(crate)` — the compile-level half of the gate). A
//! deliberate, reviewed exception carries a `// retired-api-ok: <reason>`
//! waiver on the flagged line or in its preceding comment block, and must
//! be recorded in the centralisation ledger.
//!
//! # The one-oracle gate
//!
//! The second family this file carries is not about *deleted* spellings but
//! about **owned** ones: does
//! this command exist here, is it available here, what did this call do to
//! the command table — each of which a consumer could quietly grow a second
//! copy of. R10's answer is visibility narrowing where that is enough
//! (`Analyser::builtin_command_names` and
//! `model::declaration::DeclaredSurface::get` are `pub(crate)`;
//! `tcl-registry`'s cache doors and `ProfileQueries` are narrowed too)
//! **plus** this call-site sweep for the doors that cannot be narrowed
//! because legitimate spec-content readers share them.
//!
//! Each [`OwnedPattern`] names one such answer and the file prefixes that
//! own it. Writing it anywhere else fails the gate, and the escape hatch is
//! a `// one-oracle-ok: <reason>` waiver **plus** a row in the
//! centralisation ledger's §3 table — the same discipline the retired
//! family uses, for the same reason: an exception that nobody wrote down is
//! how a second oracle comes back.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// One retired spelling: the needle, whether the following character may
/// continue an identifier (it may not — `registry_for_dialect_profile` and
/// `resolve_known_environment` are live seam names), and whether the
/// pattern is scoped to code **outside** `rust/tcl-registry/src/` (the
/// crate-internal survivors).
struct RetiredPattern {
    needle: &'static str,
    outside_registry_only: bool,
}

/// The retired spellings. Every entry names a mechanism the §3 ledger
/// retired; the seam replacements are
/// `tcl_registry::model::ingress::{resolve_environment,
/// resolve_known_environment, static_context_for, static_context_for_profile,
/// static_document_context_for, static_document_context_for_profile}` and
/// `ResolvedContext`'s query surface.
const RETIRED: &[RetiredPattern] = &[
    // Per-surface command rows leave the core after the registry split. The
    // catalogue and surface crates are the remaining registry owners; no
    // consumer may retain a path through the old aggregate module.
    RetiredPattern {
        needle: "tcl_registry::commands::",
        outside_registry_only: false,
    },
    // The old feature facade and its SpecTcl edge were removed by 288 and 289.
    RetiredPattern {
        needle: "tcl_lsp_core",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_registry::value_transfer::ScriptEncoding",
        outside_registry_only: false,
    },
    // Configured source syntax and geometry are owned by tcl-source.
    RetiredPattern {
        needle: "tcl_compiler::parsing",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::segmenter",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::text",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::word_expr",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::ir::WordExpr",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::ir::WordPart",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::ir::WordOpacity",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::ir::SourceSite",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::ir::Provenance",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::ir::DerivedKind",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::ir::NodeId",
        outside_registry_only: false,
    },
    // Source-key descriptors are owned by tcl-names.
    RetiredPattern {
        needle: "tcl_compiler::place",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::SourceNamespaceKey",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::SourceCommandKey",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::CommandIdentity",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::RuntimeCommandTokenIdentity",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::CommandAllocationSite",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::CommandAllocation",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::AllocationIncarnation",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::CommandRefInterner",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::SourceOriginId",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::SourceOriginKind",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::MaterialisedSourceKind",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::OriginalSourcePointOrigin",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::ExecutedScriptSource",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::ExecutedScriptMapping",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::SourceObjectAllocation",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::BindingKind",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::VariableExecutionFrame",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::VariableCellKey",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::VariableCellKeyQuery",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::VariableCellSet",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::VariableCellTable",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::VariableNamespaceMembership",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::VariableNamespaceQuery",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::VariableNamespaceSet",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::SharedSet",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve::namespace_contains",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::raw_binding::RawBindingSlotId",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::raw_binding::CallableStorageIdentity",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::scope::SignatureNamespaceScope",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::scope::SignatureSourceNameKey",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::original_name::SignatureSourceNameKey",
        outside_registry_only: false,
    },
    // The IR and CFG data types are owned by tcl-ir; the compiler keeps only
    // the binding aliases under `command_binding::{ir, cfg}`.
    RetiredPattern {
        needle: "tcl_compiler::ir::",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::cfg::",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::{ir",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::rebase_script",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::{Module, Procedure, Script, Statement}",
        outside_registry_only: false,
    },
    // The value kernel is owned by tcl-values.
    RetiredPattern {
        needle: "tcl_compiler::tcl_expr_eval",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "crate::tcl_expr_eval",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyses::LatticeValue",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyses::ConstValue",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyses::LatticeKind",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyses::LatticeText",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyses::MAX_CONSTSET_SIZE",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::TclValue",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::EnvValue",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::Env",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::eval_tcl_expr",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::format_tcl_value",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::native_lowering::cells::CellPlace",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::native_lowering::cells::variable_word_place",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::native_lowering::cells::VariableWordDecline",
        outside_registry_only: false,
    },
    // The analysis vocabulary is owned by tcl-model.
    RetiredPattern {
        needle: "tcl_compiler::bounded_set",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::completion",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::CompletionCodeLattice",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::CompletionObligations",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::MAX_EXACT_COMPLETION_CODES",
        outside_registry_only: false,
    },
    // Item 250: binding reads a finished report through `BodyReport` and never
    // names the analyser. Its report helpers, class metadata and current-image
    // check live under `command_binding`; the readonly realm captures live in
    // `analyser::registry_context`; the analyser configures itself for a source
    // point.
    RetiredPattern {
        needle: "source_graph::current_analysis",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "original_metadata::original_instance_metadata_order",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "original_metadata::original_direct_metadata_relations_for_records",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "original_metadata::OriginalInstanceClassMetadata",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "original_metadata::OriginalInstanceMethodDisplay",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "original_metadata::original_instance_method_display",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "OriginalSourceRegistryContext::capture",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "OriginalPackageIndexSourceSurvey::capture",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "SourceAnalysisEntry::analyse_in_extensible_host_for_test",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "configure_analyser",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "accepts_analyser_source_settings",
        outside_registry_only: false,
    },
    // Item 279: binding names no unit module. The unit-taking receiver class
    // query lives with the collection sources in `object_types`.
    RetiredPattern {
        needle: "source_structure::original_project_receiver_class_in_unit",
        outside_registry_only: false,
    },
    // Item 253: binding is its own crate. The modules that moved name
    // `tcl_binding::<module>` (and `alias`, `environment_ingress` and
    // `analysis_control` name `tcl_model`); the compiler keeps no path to them.
    RetiredPattern {
        needle: "tcl_compiler::command_binding",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::registry_invocation",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::realm",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::raw_binding",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::variable_bindings",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_resolve",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::dynamic_names",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::ir_helpers",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::native_numeric",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::place_bridge",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::math_function_binding",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::existence_query",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::allocated_instance",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::array_destruction",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::lambda_literal",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::literal_contents",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::dictionary_bindings",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::script_binds",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::captured_cell",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_refs",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::execution_region",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::native_compilation_admission",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::site_claims",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::var_scoping",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::word_subst",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::declared_frame_effects",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::contents_source",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::alias",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::environment_ingress",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analysis_control",
        outside_registry_only: false,
    },
    // Item 583: item 279's old-path re-exports are gone; callers name the
    // owners' paths.
    RetiredPattern {
        needle: "value_transfer::SourceWord",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "value_transfer::queries::SourceWord",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "value_transfer::literal_template_plan",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "value_transfer::queries::literal_template_plan",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "var_escape::helpers::invocation_facts",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "var_escape::helpers::invocation_facts_from_tokens",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "var_escape::helpers::original_substitution_invocations",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "var_escape::helpers::statement_needs_original_substitution_inventory",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "var_escape::original_slots::OriginalDeclaredProcedureArgumentSlots",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "var_escape::original_slots::OriginalScalarArgumentSlots",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "var_escape::original_slots::original_procedure_argument_slots",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "var_escape::original_slots::original_procedure_topology",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "shimmer::commit::CommitState",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "shimmer::commit::MAX_MAY_TYPES",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "shimmer::hints::is_numeric_compatible",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "memory_ssa::is_clobber",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "value_shapes::parse_command_substitution_with_config",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "value_shapes::parse_command_substitution_with_spans_and_config",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "connection_scope::event_resolve_context",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "lowering::declared_surface_package_loader",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "optimiser::MAX_OPTIMISER_WALK_DEPTH",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "expr_simplify::expr_has_command_subst",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "analyser::utils::parse_param_list",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "analyser::utils::param_name_spans",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "analyser::utils::param_name_spans_for_token",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "object_types::OriginalCollectionElementSource",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "object_types::OriginalCollectionReceiverPath",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "object_types::OriginalObjectCollectionSourceCandidates",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ProcDef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ClassDef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::MethodDef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ObjectMethodDef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::DefinedSymbol",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::QualifiedVarRef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ResolvedAnalysisInput",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::EntryProcedureFrame",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::input",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::OriginalAnalyserSourceSettings",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::command_binding::TrustedSourceModuleLoader",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ClassFactory",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ClassFactoryIndex",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::SubclassProvidedMethods",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ManufacturerSpec",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::FactoryMember",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::FactoryWord",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ProcArgTrait",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ScriptParameter",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ScriptParameterFrame",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ScriptParameterTiming",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::ProcArgTrait",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::types::ParamDef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::formal_count::SourceFormalCountProjection",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::formal_count::SourceFormalCountOrigin",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::MetaclassProvenance",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::SourceNameAmbiguity",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ClassCommandFallback",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::PropertyDef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::MemberSide",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::DefinitionAbort",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::DefinitionAbortKind",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::MemberRetractionRecord",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::RenamedMember",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::class_member_key",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::class_property_key",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::class_constructor_key",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::class_destructor_key",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::MetaclassProvenance",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::SourceNameAmbiguity",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::ClassCommandFallback",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::PropertyDef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::MemberSide",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::DefinitionAbort",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::DefinitionAbortKind",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::MemberRetractionRecord",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::RenamedMember",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::class_member_key",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::class_property_key",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::class_constructor_key",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::class_destructor_key",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyses::ConstantBranch",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyses::DeadStore",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyses::ReadBeforeSet",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyses::UnusedVariable",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::side_effects::StorageType",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::side_effects::StorageScope",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::side_effects::ConnectionSide",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::side_effects::EffectRegion",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::side_effects::SideEffect",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::side_effects::SideEffectTarget",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::side_effects::CommandSideEffects",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::side_effects::CalleeSummary",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::side_effects::target_to_region",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::types::SignatureNamespaceImport",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::types::SignatureNamespaceImportSource",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::types::SignatureNamespaceForget",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::types::SignatureNamespaceExport",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::signature_scan::types::SignaturePackagePrefer",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::ScopeKind",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::VarDef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::ScopeKind",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::VarDef",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::irules_checks::CodeFix",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::irules_checks::FixSafety",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::CodeFix",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::FixSafety",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::CodeFix",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_compiler::analyser::types::FixSafety",
        outside_registry_only: false,
    },
    // The one reported diagnostic and its producer are `tcl_model::diagnostic`'s.
    RetiredPattern {
        needle: "tcl_ide_diagnostics::diagnostic_policy::Producer",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_ide_diagnostics::diagnostic_policy::Fix",
        outside_registry_only: false,
    },
    // Literal algorithms are owned by tcl-cmd-core; registry adapters project policy.
    RetiredPattern {
        needle: "crate::const_fold",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_registry::const_fold",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "mod const_fold;",
        outside_registry_only: false,
    },
    // Purity is derived from a call's complete effect domains
    // (`CommandSpec::is_pure_at`, `InvocationFacts::is_pure`), never authored
    // or read as a trait (#1712).
    RetiredPattern {
        needle: "Traits::PURE",
        outside_registry_only: false,
    },
    // The availability bitmask, and every projection that only made
    // sense as bits. Availability is stated as `SpecSurface` rows and asked
    // as a `SurfaceQuery` point.
    RetiredPattern {
        needle: "DialectSet",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "availability_mask",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "get_for_dialect(",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "load_dialect(",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "DialectProfile::by_name",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "DialectProfile::by_opt_name",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "DialectProfile::resolve_known",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "DialectProfile::availability_for_name",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "availability_for_name(",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_registry::registry_for_dialect",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_registry::cache::registry_for_dialect",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "registry_handle_for_dialect",
        outside_registry_only: true,
    },
    RetiredPattern {
        needle: "tcl_registry::registry_for_profile",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "tcl_registry::cache::registry_for_profile",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "registry_handle_for_profile",
        outside_registry_only: true,
    },
    RetiredPattern {
        needle: "ProfileQueries",
        outside_registry_only: true,
    },
    RetiredPattern {
        needle: "special_vars::resolve_dialect",
        outside_registry_only: false,
    },
    // The parallel offset-keyed head-identity binding
    // table is retired wholesale onto the realm command-binding state
    // (`tcl_compiler::realm`, answering `BindingKnowledge`).
    RetiredPattern {
        needle: "head_identity",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "HeadIdentityMap",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "HeadIdentity",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "command_head_identities",
        outside_registry_only: false,
    },
    // The dead axes.
    // Each was declared-and-unpopulated model surface — a word no data used,
    // inviting packs to guess at semantics the engine never implemented.
    // Anything genuinely needed later comes back *with* its consumer, under
    // whatever name that consumer wants.
    //
    // `ProfileSpec::conflicts` is deliberately NOT here: it is the one axis of
    // the six with a live consumer (`tcl-bigip`'s BIGIP6039 profile-graph
    // check), so it was kept.
    RetiredPattern {
        needle: "PASSWORD_OPTION",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "PasswordOption",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "IRULES_DATA_GETTER",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "IrulesDataGetter",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "xc_operation",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "arg_rows",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "VersionedArgRow",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "ProjectedArgs",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "ArgTables",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "arg_tables_at",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "project_arg_rows",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "arg_indices_for_role_at",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "command_prefixes_at",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "init_only",
        outside_registry_only: false,
    },
    // The `EventRequires` capability axis. Scoped to a needle that cannot
    // collide with the live `CapabilitySet` / `BuildCapability` vocabulary:
    // the retired word was a bare `capability` **field** on that struct.
    RetiredPattern {
        needle: "requires.capability",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "OptionConstraint",
        outside_registry_only: false,
    },
    // The `one-loader` retirements: `SpecTcl` had two
    // live implementations of "load a pack" — design E's evaluation loader
    // and the CST front end it was proved byte-identical to. The CST front
    // end is deleted; `tcl_spectcl::loader::evaluate_pack` (uncached) and
    // `tcl_spectcl::cache::evaluate_pack_cached` (the one production door)
    // are what remain. `PackTables`, `apply_pack_stmt` and the row readers
    // are deliberately NOT here: they are the one `SpecTcl` vocabulary, not
    // a second loader, and the evaluation loader replays through them.
    RetiredPattern {
        needle: "load_pack",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "expand_includes",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "report_extra_speclib_blocks",
        outside_registry_only: false,
    },
    // The parse-memo half of the two caching layers: one key
    // (`EvalSnapshotKey` stamped with the build) now serves both the
    // in-memory snapshot tier and the on-disk segmentation tier.
    RetiredPattern {
        needle: "LOADER_BUILD",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "eval_snapshot_memoised",
        outside_registry_only: false,
    },
    // The `one-vocabulary` retirements, gap ruling R1: the
    // per-document `# tcl-lsp: stub` overlay and its parallel vocabulary.
    // Stubs ingest as provenance-tagged `SurfaceDeclaration`s now
    // (`tcl_registry::model::declaration`), read through the one
    // `DocumentCommandSurface` door.
    RetiredPattern {
        needle: "StubOverlay",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "stub_overlay",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "StubSig",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "StubSigFlags",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "build_stub_overlay",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "to_stub_sig",
        outside_registry_only: false,
    },
    // The `one-vocabulary` retirements: the second command-table transition
    // vocabulary. `CommandTableEffect` survives as
    // the pack-authoring **selector** — `CommandSpec::command_table_effect`
    // is still a field a `SpecTcl` pack writes — but the consumer-facing
    // resolver is gone: the needle carries its call parenthesis so the
    // surviving field reads do not match it.
    RetiredPattern {
        needle: "command_table_effect(",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "command_table_effects",
        outside_registry_only: false,
    },
    // …and the per-consumer argument destructuring it forced. The layout
    // lives in `tcl_registry::state_transition::command_binding` now, once.
    RetiredPattern {
        needle: "detect_rename",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "detect_interp_alias",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "detect_interp_alias_delete",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "is_interp_alias_shape",
        outside_registry_only: false,
    },
    // Trace facts have one owner in binding
    // (`tcl_compiler::command_binding::trace_registrations`): the textual
    // observation-name module, the flow lattice's own trace flag and the
    // per-consumer `is_traced` checks are views over it now.
    RetiredPattern {
        needle: "variable_observation_names",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "VariableObservationNameSet",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "VariableProtectionPurpose",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "VariableWriteObservationPurpose",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "module_observation_key",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "EscapeFlag::TRACED",
        outside_registry_only: false,
    },
    RetiredPattern {
        needle: "is_traced",
        outside_registry_only: false,
    },
];

/// One **owned** spelling: an answer the programme centralised, and the
/// repository-relative path prefixes whose files may write it (ruling R10).
///
/// Unlike a [`RetiredPattern`] the spelling is alive and correct — in its
/// owner. What the gate forbids is a *second* home for it, which is how a
/// consumer grows its own existence oracle, availability rule, or binding
/// table without ever reintroducing a retired name.
struct OwnedPattern {
    needle: &'static str,
    owners: &'static [&'static str],
}

/// The owned answers (ruling R10). Each row is one question the
/// centralisation programme gave a single answer to.
const OWNED: &[OwnedPattern] = &[
    // **Does this command exist at this program point?** — the one oracle
    // (R-c). Its registry tier and its typed verdict live with it in
    // the analyser; nothing else may assemble either.
    OwnedPattern {
        needle: "CommandExistenceOracle",
        owners: &["rust/tcl-compiler/src/analyser/"],
    },
    OwnedPattern {
        needle: "command_existence_oracle",
        owners: &["rust/tcl-compiler/src/analyser/"],
    },
    OwnedPattern {
        needle: "builtin_command_names",
        owners: &["rust/tcl-compiler/src/analyser/"],
    },
    OwnedPattern {
        needle: "w123_registry_known_names",
        owners: &["rust/tcl-compiler/src/analyser/"],
    },
    // **Is this command available in this dialect?** — the registry's own
    // profile-visible surface. The compiler's constant folder is the one
    // consumer outside the registry that legitimately asks: a
    // fold skips the runtime availability gate, so it must; anything else
    // asking is a second availability rule.
    // The Jim and Tcl lookup tests assert the registry's own profile answer.
    OwnedPattern {
        needle: "has_command_in_this_dialect",
        owners: &[
            "rust/tcl-registry/src/",
            "rust/tcl-codegen/src/codegen/",
            "rust/tcl-spectcl-it/tests/jim/jim_own_surface.rs",
            "rust/tcl-registry-it/tests/it_2/tcl_registry_lookup.rs",
        ],
    },
    OwnedPattern {
        needle: "all_dialect_command_names",
        owners: &["rust/tcl-registry/src/"],
    },
    // **Is this package's presence a placement question?** — the one
    // closed-world classification. A profile-side gate and a resolved
    // context must not disagree about which packages a runtime ships, so the
    // two predicates that answer it live with the surface model; a caller
    // that recomputes the set from the catalogue is a second rule.
    OwnedPattern {
        needle: "is_closed_world_package",
        owners: &[
            "rust/tcl-registry/src/",
            "rust/tcl-catalogue/tests/tcllib_packages.rs",
            "rust/tcl-registry-it/tests/it_2/tcl_p13_model/legacy_profile.rs",
        ],
    },
    // The bundled-manifest generator precompiles exactly this classification
    // into the deferrable-pack table, asking the predicate rather than
    // recomputing it.
    OwnedPattern {
        needle: "is_placement_gated_package",
        owners: &[
            "rust/tcl-registry/src/",
            "rust/xtask/src/gen_bundled_manifests.rs",
            "rust/tcl-catalogue/tests/tcllib_packages.rs",
            "rust/tcl-registry-it/tests/it_2/tcl_p13_model/mod.rs",
        ],
    },
    // **What did this call do to the command table?** — one
    // vocabulary. The registry resolves the facts; `tcl_model::alias` is
    // the single bridge from reconstructed source words to that resolution.
    // A consumer building its own bridge is a second vocabulary.
    OwnedPattern {
        needle: "command_binding_transitions",
        // The registry's own sweeps, hosted by `tcl-spectcl` because they
        // load the shipped packs.
        owners: &[
            "rust/tcl-registry/",
            "rust/tcl-model/src/alias.rs",
            "rust/tcl-spectcl-it/tests/it_4/analyser_hooks.rs",
        ],
    },
    OwnedPattern {
        needle: "command_table_transitions",
        owners: &[
            "rust/tcl-compiler/src/",
            "rust/tcl-model/src/alias.rs",
            "rust/tcl-codegen/src/",
            "rust/tcl-ide-views/src/tk_preview.rs",
        ],
    },
    // **May a trace observe this?** — the binding trace owner. A consumer
    // asks `traits_may_register_trace` or the module projection's queries
    // instead of reading the trace trait or the traced-command set itself.
    // The registry-invocation hazard mask lists the trait beside other
    // non-trace hazards.
    OwnedPattern {
        needle: "ESTABLISHES_VARIABLE_TRACE",
        owners: &[
            "rust/tcl-registry/",
            "rust/tcl-dialect-tcl/src/trace.rs",
            // The registry sweep, hosted by `tcl-spectcl` because it loads
            // the shipped packs.
            "rust/tcl-spectcl-it/tests/it_5/registry_sweep.rs",
            "rust/tcl-binding/src/command_binding/trace_registrations.rs",
            "rust/tcl-binding/src/registry_invocation/source_remote_first_operand.rs",
        ],
    },
    OwnedPattern {
        needle: "traced_commands.contains",
        owners: &["rust/tcl-binding/src/command_binding/trace_registrations.rs"],
    },
    // **Which command surface does this document analyse against?** — gap
    // ruling R1's one door. The per-document declaration set is assembled in
    // the analyser and read through `DocumentCommandSurface`; a consumer
    // holding the raw set would be rebuilding the overlay R1 retired.
    //
    // The compiler files below are *carriers*, not consumers: the unit build
    // options and the lowering / interprocedural contexts hold the
    // declaration set only to hand it to `DocumentCommandSurface`, the one
    // thing any of them queries. A stub's argument roles have to reach
    // lowering and the call-graph scan for a declaration to mean anything
    // there, and the borrowed set is how it travels; the call-site scan
    // (`unit_scope.rs`) carries it for the same reason, and `tcl-cli`'s
    // `diag.rs` builds one per document to hand that scan. The exact
    // `source_analysis_entry.rs` leaf holds immutable owned/borrowed entry
    // contracts; binding and invocation consumers still query only the surface.
    // `optimiser/branch_folding.rs` is on the list for a test fixture that
    // hand-builds a `CompilationUnit` and so has to name the field's type.
    // `tcl-ide-format`'s `minify.rs` is a carrier too (its rename-barrier walk
    // hands `build_declared_surface`'s set to `DocumentCommandSurface`), but
    // it never spells `DeclaredSurface` itself, so it is not listed as an
    // owner: an inert entry would silence a future hand-built
    // `DeclaredSurface::new()` there instead of catching it. The retained
    // source entry, the optimiser's source-owner options and the LSP server's
    // fresh-analysis and proposal inputs carry the workspace set the same way;
    // `declared_frame_effects.rs` reads it only through `DocumentCommandSurface`.
    OwnedPattern {
        needle: "DeclaredSurface",
        owners: &[
            "rust/tcl-registry/src/",
            "rust/tcl-registry-it/tests/it_2/tcl_model_context.rs",
            "rust/tcl-registry-it/tests/it_2/tcl_p13_model/mod.rs",
            "rust/tcl-binding/src/command_binding/source_analysis_entry.rs",
            "rust/tcl-binding/src/command_binding/retained_source.rs",
            "rust/tcl-compiler/src/compilation_unit/optimiser_source_owner.rs",
            "rust/tcl-binding/src/declared_frame_effects.rs",
            "rust/tcl-lsp-server/src/fresh_analysis_cache.rs",
            "rust/tcl-lsp-session/src/proposal_diagnostics.rs",
            "rust/tcl-compiler/src/analyser/",
            "rust/tcl-model/src/input/source_settings.rs",
            "rust/tcl-compiler/src/compilation_unit.rs",
            "rust/tcl-compiler/src/interprocedural.rs",
            "rust/tcl-compiler/src/lowering/",
            "rust/tcl-compiler/src/optimiser/branch_folding.rs",
            "rust/tcl-compiler/src/unit_scope.rs",
            "rust/tcl-lsp-db/src/",
            "rust/tcl-cli/src/commands/diag.rs",
        ],
    },
];

/// Live seam names a retired needle is a prefix of — a hit whose
/// identifier continues past the needle into one of these is the
/// replacement itself, not a reintroduction.
fn identifier_continues(text: &str, hit_end: usize) -> bool {
    text[hit_end..]
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Whether the character *before* a hit continues an identifier — i.e. the
/// needle matched a suffix of a longer name rather than a name of its own.
///
/// Without this, `arg_rows` matches inside `project_arg_rows` and a single
/// retired call is reported twice under two needles. A path separator is
/// not an identifier character, so a qualified spelling such as
/// `cache::registry_for_dialect` still matches on its bare needle.
fn identifier_precedes(text: &str, hit_start: usize) -> bool {
    text[..hit_start]
        .bytes()
        .next_back()
        .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Scan the workspace's Rust sources; exit non-zero listing any offending
/// site. `check` is accepted for CLI symmetry with the other gates — the
/// gate never rewrites anything, so both modes verify.
pub fn run(_check: bool) -> ExitCode {
    let root = crate::util::repo_root();
    let mut files = Vec::new();
    collect_rs_files(&root.join("rust"), &mut files);
    collect_rs_files(&root.join("runtime/rust/src"), &mut files);

    let mut report = String::new();
    let mut hits = 0usize;
    let mut owned_report = String::new();
    let mut owned_hits = 0usize;
    for path in files {
        let relative = path.strip_prefix(&root).unwrap_or(&path);
        // The gate's own docs and fixtures spell the patterns out.
        if relative == Path::new("rust/xtask/src/retired_api_gate.rs") {
            continue;
        }
        let inside_registry = relative.starts_with(Path::new("rust/tcl-registry/src"));
        let rel = relative.to_string_lossy().replace('\\', "/");
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let waivers = crate::util::waivers::Waivers::new(&text);
        for (line_no, needle) in scan(&text, inside_registry) {
            if waivers.attached(line_no, RETIRED_WAIVER).is_some() {
                continue;
            }
            hits += 1;
            let _ = writeln!(report, "  {rel}:{line_no}: `{needle}`");
        }
        for (line_no, needle) in scan_owned(&text, relative) {
            if waivers.attached(line_no, OWNED_WAIVER).is_some() {
                continue;
            }
            owned_hits += 1;
            let _ = writeln!(owned_report, "  {rel}:{line_no}: `{needle}`");
        }
    }

    if hits > 0 {
        eprintln!(
            "retired-api-gate: {hits} use(s) of retired API spellings — resolve \
             through `tcl_registry::model::ingress` (the one dialect-name seam) or \
             `ResolvedContext`'s queries instead, or mark a reviewed exception with \
             `// {RETIRED_WAIVER} <reason>` and a ledger entry \
             (docs/design/registry/dialect-and-package-registry-centralisation.md §3):\n{report}"
        );
    }
    if owned_hits > 0 {
        eprintln!(
            "retired-api-gate (one-oracle, ruling R10): {owned_hits} use(s) of a \
             centralised answer outside the module that owns it — a second \
             existence oracle, availability rule, or binding table starts here. \
             Ask the owner instead, or mark a reviewed exception with \
             `// {OWNED_WAIVER} <reason>` **and** a row in the centralisation \
             ledger's §3 table \
             (docs/design/registry/dialect-and-package-registry-centralisation.md §3):\n\
             {owned_report}"
        );
    }
    if hits == 0 && owned_hits == 0 {
        println!(
            "retired-api-gate: OK (no retired dialect/registry API spellings, and \
             every centralised answer stays with its owner)"
        );
        return ExitCode::SUCCESS;
    }
    ExitCode::FAILURE
}

/// Recursively collect `.rs` files under `dir` (skipping `target/`).
fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Yield `(1-based line, matched needle)` for every retired spelling on a
/// non-comment line. Comment lines (`//`, `///`, `//!`) may cite the
/// retired names as history — the ledger and the seam docs do — so only
/// code lines count.
fn scan(text: &str, inside_registry: bool) -> Vec<(usize, &'static str)> {
    let mut out = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        for pattern in RETIRED {
            if pattern.outside_registry_only && inside_registry {
                continue;
            }
            if find_needle(line, pattern.needle) {
                out.push((idx + 1, pattern.needle));
            }
        }
    }
    out
}

/// The waiver marker for a retired spelling.
const RETIRED_WAIVER: &str = "retired-api-ok:";

/// The waiver marker for an owned answer written outside its owner.
const OWNED_WAIVER: &str = "one-oracle-ok:";

/// Whether `owner` (a directory prefix or one file) covers `rel`. A file
/// owner covers the modules split out of it: `a/b.rs` covers `a/b/…`.
fn owner_covers(owner: &str, rel: &Path) -> bool {
    rel.starts_with(Path::new(owner))
        || owner
            .strip_suffix(".rs")
            .is_some_and(|module| rel.starts_with(Path::new(module)))
}

/// Yield `(1-based line, matched needle)` for every **owned** spelling
/// written in a file that does not own it (ruling R10). Comment lines are
/// exempt for the same reason the retired family exempts them: the ledger
/// and the module docs name the owned answers as prose.
fn scan_owned(text: &str, rel: impl AsRef<Path>) -> Vec<(usize, &'static str)> {
    // A test-only module file is part of the file that declares it.
    let rel = rel.as_ref().to_string_lossy();
    let rel = Path::new(crate::util::test_sources::owning_source(&rel));
    let mut out = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        for pattern in OWNED {
            if pattern.owners.iter().any(|owner| owner_covers(owner, rel)) {
                continue;
            }
            if find_needle(line, pattern.needle) {
                out.push((idx + 1, pattern.needle));
            }
        }
    }
    out
}

/// Whether `line` writes `needle` as a name of its own — an identifier
/// boundary on **both** sides, the property that keeps `arg_rows` from
/// matching inside `project_arg_rows`.
///
/// The boundary is only required at an end the needle *spells* with an
/// identifier character. A needle that already carries its own punctuation
/// — `availability_for_name(`, `command_table_effect(` — has its boundary
/// in the needle, and demanding another one outside it would make the
/// needle match nothing at all.
fn find_needle(line: &str, needle: &str) -> bool {
    let leading_boundary = needle
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
    let trailing_boundary = needle
        .bytes()
        .next_back()
        .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
    let mut from = 0;
    while let Some(off) = line[from..].find(needle) {
        let start = from + off;
        let end = start + needle.len();
        from = end;
        if (leading_boundary && identifier_precedes(line, start))
            || (trailing_boundary && identifier_continues(line, end))
        {
            continue;
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn source_keys_cannot_return_to_the_compiler() {
        for line in [
            "use tcl_compiler::command_binding::SourceNamespaceKey;",
            "let site: tcl_compiler::command_binding::CommandAllocationSite = site;",
            "use tcl_compiler::place::{self, Place};",
            "let frame = tcl_compiler::var_resolve::VariableExecutionFrame::Global;",
            "use tcl_compiler::signature_scan::scope::SignatureNamespaceScope;",
        ] {
            assert!(!super::scan(line, false).is_empty(), "{line}");
        }
        for line in [
            "use tcl_names::command::CommandAllocationSite;",
            "use tcl_binding::place_bridge::PlaceBridge;",
            "use tcl_binding::command_binding::SourceObjectInstanceProof;",
        ] {
            assert!(super::scan(line, false).is_empty(), "{line}");
        }
    }

    #[test]
    fn binding_paths_cannot_return_to_the_compiler() {
        for line in [
            "use tcl_compiler::command_binding::SourceCommandBindings;",
            "use tcl_compiler::registry_invocation::source_structure;",
            "use tcl_compiler::realm::CommandBindingRealm;",
            "use tcl_compiler::alias::CommandAliasMap;",
            "use crate::value_transfer::queries::SourceWord;",
            "use tcl_compiler::shimmer::commit::CommitState;",
            "let hit = crate::memory_ssa::is_clobber(place, other);",
            "use tcl_compiler::analyser::ProcDef;",
        ] {
            assert!(!super::scan(line, false).is_empty(), "{line}");
        }
        for line in [
            "use tcl_binding::command_binding::SourceCommandBindings;",
            "use tcl_binding::registry_invocation::source_structure;",
            "use tcl_model::alias::CommandAliasMap;",
            "use tcl_binding::command_binding::source_word_plans::SourceWord;",
            "use tcl_model::commit_state::CommitState;",
            "let hit = tcl_binding::place_bridge::is_clobber(place, other);",
            "use tcl_compiler::analyser::AnalysisResult;",
            "use tcl_compiler::realm_report::Report;",
        ] {
            assert!(super::scan(line, false).is_empty(), "{line}");
        }
    }

    #[test]
    fn the_value_kernel_cannot_return_to_the_compiler() {
        for line in [
            "use tcl_compiler::tcl_expr_eval::{Env, FoldPolicy};",
            "let v = crate::tcl_expr_eval::eval_tcl_expr(&node, &env);",
            "use tcl_compiler::analyses::LatticeValue;",
            "use tcl_compiler::TclValue;",
            "use tcl_compiler::native_lowering::cells::CellPlace;",
        ] {
            assert_eq!(super::scan(line, false).len(), 1, "{line}");
        }
        for line in [
            "use tcl_values::expr::{Env, FoldPolicy};",
            "use tcl_model::analyses::DeadStore;",
            "use tcl_compiler::native_lowering::cells::ShadowState;",
        ] {
            assert!(super::scan(line, false).is_empty(), "{line}");
        }
    }

    #[test]
    fn the_model_vocabulary_cannot_return_to_the_compiler() {
        for line in [
            "use tcl_compiler::bounded_set::BoundedSet;",
            "use tcl_compiler::completion::CompletionCodeLattice;",
            "use tcl_compiler::CompletionObligations;",
            "use tcl_compiler::analyser::ResolvedAnalysisInput;",
            "use tcl_compiler::command_binding::TrustedSourceModuleLoader;",
            "use tcl_compiler::signature_scan::types::ParamDef;",
            "use tcl_compiler::analyser::MemberSide;",
            "use tcl_compiler::analyser::types::class_member_key;",
            "use tcl_compiler::side_effects::SideEffectTarget;",
            "use tcl_compiler::analyses::DeadStore;",
            "use tcl_compiler::irules_checks::CodeFix;",
            "use tcl_ide_diagnostics::diagnostic_policy::Producer;",
            "use tcl_ide_diagnostics::diagnostic_policy::Fix;",
        ] {
            assert!(!super::scan(line, false).is_empty(), "{line}");
        }
        for line in [
            "use tcl_model::completion::CompletionCodeLattice;",
            "use tcl_model::input::ResolvedAnalysisInput;",
            "use tcl_binding::declarations::ProcDef;",
            "use tcl_binding::declarations::ClassDef;",
            "use tcl_model::class_members::MemberSide;",
            "use tcl_compiler::side_effects::classify_side_effects;",
            "use tcl_binding::declarations::DefinedSymbol;",
            "use tcl_ide_diagnostics::diagnostic_policy::FixSafety;",
            "use tcl_model::diagnostic::Producer;",
            "use crate::completion::CompletionItem;",
        ] {
            assert!(super::scan(line, false).is_empty(), "{line}");
        }
    }

    #[test]
    fn literal_value_algorithms_cannot_return_to_registry() {
        assert_ne!(
            super::scan("pub mod const_fold;", true),
            Vec::<(usize, &str)>::new()
        );
        assert_ne!(
            super::scan("let value = crate::const_fold::fold_llength(args);", true),
            Vec::<(usize, &str)>::new()
        );
        assert_eq!(
            super::scan(
                "spec.const_fold = Some(crate::literal_folds::fold_llength);",
                true
            ),
            Vec::<(usize, &str)>::new()
        );
    }

    use super::*;

    /// The gate must fail on a seeded violation of every retired family.
    ///
    /// Each row is `(line, findings)`. Almost every seeded line carries one
    /// retired spelling and must be flagged exactly once — asserting the
    /// exact count is what catches a needle that has grown broad enough to
    /// match its own neighbours. A line that genuinely contains two retired
    /// spellings says so, rather than the assertion being relaxed for all of
    /// them.
    #[test]
    fn seeded_violations_are_flagged() {
        for (seeded, findings) in [
            (
                "let p = tcl_dialect::DialectProfile::by_name(\"tcl8.6\");",
                1,
            ),
            ("let p = DialectProfile::by_opt_name(dialect);", 1),
            ("let p = DialectProfile::resolve_known(name);", 1),
            // Two retired spellings on one line: the qualified path and the
            // bare call. The row says so rather than the assertion being
            // relaxed.
            ("let mask = DialectProfile::availability_for_name(name);", 2),
            ("let r = tcl_registry::registry_for_dialect(\"tcl8.6\");", 1),
            (
                "let r = tcl_registry::cache::registry_for_dialect(dialect);",
                1,
            ),
            ("let r = registry_handle_for_dialect(dialect);", 1),
            ("let r = tcl_registry::registry_for_profile(profile);", 1),
            ("let r = registry_handle_for_profile(profile);", 1),
            ("use tcl_registry::profile_queries::ProfileQueries;", 1),
            (
                "let mask = tcl_registry::special_vars::resolve_dialect(dialect);",
                1,
            ),
            ("use tcl_compiler::head_identity::HeadWords;", 1),
            ("let map = HeadIdentityMap::none();", 1),
            ("let id = HeadIdentity::Rebound;", 1),
            (
                "let map = command_head_identities(source, dialect, registry);",
                1,
            ),
            // The dead axes.
            ("if spec.traits.contains(Traits::PASSWORD_OPTION) { }", 1),
            (
                "PasswordOption => PASSWORD_OPTION, Security, \"takes a password option\";",
                2,
            ),
            ("if spec.traits.contains(Traits::IRULES_DATA_GETTER) { }", 1),
            (
                "IrulesDataGetter => IRULES_DATA_GETTER, Irules, \"a getter\";",
                2,
            ),
            ("spec.xc_operation = Some(leak_str(&value));", 1),
            ("spec.arg_rows = rows;", 1),
            ("let row = VersionedArgRow { index: 0 };", 1),
            ("let out = ProjectedArgs::default();", 1),
            ("let tables = ArgTables::Stored { roles };", 1),
            ("let tables = spec.arg_tables_at(floor);", 1),
            ("let out = project_arg_rows(rows, None);", 1),
            (
                "let idx = registry.arg_indices_for_role_at(name, args, role, floor);",
                1,
            ),
            (
                "let p = registry.command_prefixes_at(name, args, floor);",
                1,
            ),
            ("requires.init_only = parse_flag(stmt.tail());", 1),
            ("if let Some(want) = requires.capability { }", 1),
            ("let c: &[OptionConstraint] = &[];", 1),
            // The `one-vocabulary` retirements — gap ruling R1.
            ("use tcl_registry::stub_overlay::StubOverlay;", 2),
            ("let mut o = StubOverlay::new();", 1),
            ("let s: StubSig = def.to_stub_sig();", 2),
            ("flags: StubSigFlags::empty(),", 1),
            ("let o = build_stub_overlay(&defs);", 1),
            // The second command-table transition vocabulary. The surviving
            // pack-authoring **field** read is
            // not a hit — only the retired resolver call is, which is what
            // the needle's own parenthesis buys.
            ("let e = registry.command_table_effect(name, sub);", 1),
            ("footprint.legacy().command_table_effects.is_empty()", 1),
            ("if let Some((old, new)) = detect_rename(&args) { }", 1),
            ("let a = detect_interp_alias(&args);", 1),
            ("let d = detect_interp_alias_delete(&args);", 1),
            ("if !is_interp_alias_shape(args) { return; }", 1),
            ("if spec.traits.contains(Traits::PURE) { }", 1),
            ("traits: Traits::PURE | Traits::CSE_CANDIDATE,", 1),
            (
                "crate::variable_observation_names::variable_name_may_be_observed(n)",
                1,
            ),
            ("let k = module_observation_key(name);", 1),
            (
                "fn f(p: VariableProtectionPurpose, w: VariableWriteObservationPurpose) {}",
                2,
            ),
            ("impl VariableObservationNameSet for Names {}", 1),
            ("const T: EscapeFlag = EscapeFlag::TRACED;", 1),
            ("if self.is_traced(&place) { }", 1),
        ] {
            assert_eq!(scan(seeded, false).len(), findings, "{seeded}");
        }
    }

    /// The live seam spellings a retired needle prefixes never match.
    #[test]
    fn seam_replacements_do_not_match() {
        for ok in [
            "let e = tcl_registry::model::ingress::resolve_known_environment(name);",
            "let r = crate::registry_for_dialect_profile(profile);",
            "let r = tcl_spectcl::install::registry_for_dialect_with_packs(d, &packs);",
            "let r = bundled::registry_for_dialect_from(dialect, &packs);",
            "let r = tcl_registry::registry_for_profile_with_overlay(p, key, |_| {});",
            "let g = registry_for_environment_if_built(&def, &id, &keyed, overlay);",
            "if spec.traits.contains(Traits::PURE_EVALUATION) { }",
        ] {
            assert!(scan(ok, false).is_empty(), "{ok}");
        }
    }

    /// Comment lines citing the retired names as history are exempt; the
    /// same spelling in code is not.
    #[test]
    fn comment_citations_are_exempt() {
        let history = "/// The environment-model form of `DialectProfile::by_name(name)`.\n";
        assert_eq!(scan(history, false).len(), 0);
        let code = "let p = DialectProfile::by_name(name);\n";
        assert_eq!(scan(code, false).len(), 1);
    }

    /// The crate-internal survivors are exempt only inside
    /// `rust/tcl-registry/src/`.
    #[test]
    fn registry_internal_survivors_are_scoped() {
        let line = "use crate::profile_queries::ProfileQueries;\n";
        assert_eq!(scan(line, true).len(), 0);
        assert_eq!(scan(line, false).len(), 1);
    }

    /// The one-oracle gate (ruling R10) fails on a seeded second copy of
    /// every owned answer, exactly once per row.
    ///
    /// Asserting the exact count is what catches a needle that has grown
    /// broad enough to match its own neighbours — the same property the
    /// retired family's seeded test pins.
    #[test]
    fn seeded_second_oracles_are_flagged() {
        // A file that owns nothing: every owned answer is a violation there.
        let outsider = "rust/tcl-lsp-server/src/lib.rs";
        for (seeded, findings) in [
            ("let oracle = CommandExistenceOracle::default();", 1),
            ("let o = self.command_existence_oracle(registry);", 1),
            ("let names = self.builtin_command_names();", 1),
            ("let names = self.w123_registry_known_names(registry);", 1),
            ("if registry.has_command_in_this_dialect(head) { }", 1),
            ("let all = all_dialect_command_names();", 1),
            ("let t = registry.command_binding_transitions(words);", 1),
            (
                "let t = command_table_transitions(registry, head, args);",
                1,
            ),
            ("let declared = DeclaredSurface::new();", 1),
            (
                "traits.contains(tcl_registry::Traits::ESTABLISHES_VARIABLE_TRACE)",
                1,
            ),
            ("if traced_commands.contains(command) { }", 1),
        ] {
            assert_eq!(scan_owned(seeded, outsider).len(), findings, "{seeded}");
        }
    }

    /// Trace queries outside their owner and the runtime's own traced-slot
    /// names are not the retired per-consumer checks.
    #[test]
    fn trace_owner_views_do_not_match() {
        for ok in [
            "if interp.var_is_traced(name) { }",
            "let traced = obs.is_traced_at(block, 0, name);",
            "trace_registrations::variable_may_be_traced(names, false, name)",
        ] {
            assert!(scan(ok, false).is_empty(), "{ok}");
        }
        let owner = "rust/tcl-binding/src/command_binding/trace_registrations.rs";
        assert_eq!(
            scan_owned("Traits::ESTABLISHES_VARIABLE_TRACE", owner),
            [] as [(usize, &str); 0]
        );
    }

    /// An owned answer is not a violation in the module that owns it, and
    /// the ownership test is a path **prefix** so a whole directory can own
    /// one.
    #[test]
    fn owned_answers_are_free_in_their_owner() {
        let line = "let names = self.builtin_command_names();\n";
        assert_eq!(
            scan_owned(
                line,
                Path::new("rust/tcl-compiler/src/analyser/diagnostics/unresolved.rs")
            )
            .len(),
            0
        );
        assert_eq!(
            scan_owned(line, Path::new("rust/tcl-ide-assist/src/completion.rs")).len(),
            1
        );
        #[cfg(unix)]
        assert_eq!(
            scan_owned(
                line,
                Path::new(r"rust/tcl-compiler\src\analyser\diagnostics")
            )
            .len(),
            1,
            "POSIX backslashes remain filename data, not owner path separators"
        );

        // One answer may have several owners — the constant folder asks the
        // registry's availability question legitimately.
        let fold = "if registry.has_command_in_this_dialect(head) { }\n";
        assert_eq!(
            scan_owned(fold, Path::new("rust/tcl-codegen/src/codegen/values.rs")).len(),
            0
        );
        assert_eq!(
            scan_owned(fold, Path::new("rust/tcl-registry/src/registry.rs")).len(),
            0
        );
        assert_eq!(
            scan_owned(fold, Path::new("rust/tcl-vm/src/interp.rs")).len(),
            1
        );
    }

    #[test]
    fn declared_transport_owner_does_not_license_binding_consumers() {
        let field = "pub declared_commands: Option<tcl_registry::model::DeclaredSurface>;";
        assert_eq!(
            scan_owned(
                field,
                Path::new("rust/tcl-binding/src/command_binding/source_analysis_entry.rs")
            )
            .len(),
            0
        );
        for consumer in [
            "rust/tcl-binding/src/command_binding.rs",
            "rust/tcl-binding/src/command_binding/conditional_body.rs",
            "rust/tcl-binding/src/registry_invocation.rs",
            "rust/tcl-binding/src/command_binding/source_analysis_entry_consumer.rs",
        ] {
            assert_eq!(scan_owned(field, consumer), [(1, "DeclaredSurface")]);
            assert_eq!(
                scan_owned("DeclaredSurface::iter", consumer),
                [(1, "DeclaredSurface")]
            );
        }
    }

    /// A comment citing an owned answer is exempt; the same spelling in code
    /// is not.
    #[test]
    fn owned_answer_citations_are_exempt() {
        let prose = "/// Answered by `builtin_command_names`, the one oracle.\n";
        assert_eq!(
            scan_owned(prose, Path::new("rust/tcl-ide-assist/src/completion.rs")).len(),
            0
        );
        let code = "let names = self.builtin_command_names();\n";
        assert_eq!(
            scan_owned(code, Path::new("rust/tcl-ide-assist/src/completion.rs")).len(),
            1
        );
    }

    /// The one-oracle waiver is its own marker: a `retired-api-ok:` comment
    /// does not license a second oracle, and vice versa.
    #[test]
    fn the_two_waivers_do_not_substitute_for_each_other() {
        let owned =
            "// one-oracle-ok: ledger §3 row, reviewed\nlet n = self.builtin_command_names();\n";
        let hits = scan_owned(owned, Path::new("rust/tcl-ide-assist/src/completion.rs"));
        assert_eq!(hits.len(), 1);
        assert!(
            crate::util::waivers::Waivers::new(owned)
                .attached(hits[0].0, OWNED_WAIVER)
                .is_some()
        );
        assert!(
            crate::util::waivers::Waivers::new(owned)
                .attached(hits[0].0, RETIRED_WAIVER)
                .is_none()
        );

        let wrong =
            "// retired-api-ok: not the right hatch\nlet n = self.builtin_command_names();\n";
        let hits = scan_owned(wrong, Path::new("rust/tcl-ide-assist/src/completion.rs"));
        assert_eq!(hits.len(), 1);
        assert!(
            crate::util::waivers::Waivers::new(wrong)
                .attached(hits[0].0, OWNED_WAIVER)
                .is_none()
        );
    }

    /// The documented waiver suppresses a hit; an unwaived hit stands.
    #[test]
    fn waiver_comment_suppresses() {
        let src =
            "// retired-api-ok: ledger §3 entry, reviewed\nlet p = DialectProfile::by_name(n);\n";
        let hits = scan(src, false);
        assert_eq!(hits.len(), 1);
        assert!(
            crate::util::waivers::Waivers::new(src)
                .attached(hits[0].0, RETIRED_WAIVER)
                .is_some()
        );
        let bare = "let p = DialectProfile::by_name(n);\n";
        let hits = scan(bare, false);
        assert_eq!(hits.len(), 1);
        assert!(
            crate::util::waivers::Waivers::new(bare)
                .attached(hits[0].0, RETIRED_WAIVER)
                .is_none()
        );
    }
}
