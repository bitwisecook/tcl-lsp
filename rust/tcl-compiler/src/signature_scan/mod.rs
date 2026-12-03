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

//! Signature-only scan for background-indexed Tcl files.
//!
//! Walks
//! the segmented command stream of a Tcl source and extracts a
//! lightweight [`SignatureScanResult`] subset — proc / class
//! definitions, package requires, source targets, command aliases,
//! namespace imports, auto-path entries, and a flat command-invocation
//! list — without running the full analyser pipeline.
//!
//! Used by cross-file LSP features (workspace symbols, `package
//! require` resolution, command-usage counts) on every non-OPEN
//! document; the full analyser still runs on `didOpen` /
//! `didChange` so OPEN files are unaffected.
//!
//! The walker stays at the segmenter level (not the IR level) — the
//! whole point of this module is to be fast for background-indexed
//! files, so it deliberately avoids the lowering pass.
//!
//! Module layout:
//!
//! - [`types`] — public record types ([`SignatureScanResult`] +
//!   per-collection records) plus [`ParamDef`].
//! - [`arity`] — [`arity::arity_of`], the canonical parameter-list →
//!   argument-count-arity computation shared by every consumer of
//!   [`ParamDef`] (same-file, cross-file, and `TclOO` method arity
//!   checks).
//! - [`params`] — `parse_param_list` for the proc parameter-list arg.
//! - `ctx` (private) — internal scan state ([`ScanCtx`],
//!   `FactoryCandidate`, `ProcBodyInfo`, `FACTORY_SKIP_NONCOMMAND_HEADS`).
//! - `handlers` (private) — registry-dispatched semantic handlers
//!   (`handle_proc`, `handle_namespace_eval`, `handle_package_require`, …).
//! - `walker` (private) — top-level `scan` plus the body-recursion
//!   helpers (`maybe_recurse_body`, `handle_if` / `handle_catch` /
//!   `handle_try`) and the factory-body sub-walker
//!   (`scan_factory_candidates` / `scan_factory_structural`).
//! - `factory` (private) — second-pass factory-wrapper resolver
//!   (`is_factory_body`, `lookup_factory`, `resolve_factory_defs`).
//!
//! The public entry point is [`extract_signatures`].
//!
//! [`ParamDef`]: types::ParamDef

pub mod arity;
pub(crate) mod command_prefix;
mod ctx;
mod factory;
pub mod formal_count;
pub mod formal_parameters;
mod handlers;
pub(crate) mod name_value;
pub mod original_name;
pub mod params;
pub mod receipts;
pub mod scope;
pub mod symbol_name;
pub mod types;
pub mod variable_name;
pub mod variable_symbol;
pub mod vendor_name;
pub mod vendor_variable;
mod walker;

use tcl_registry::facts::FactView;

use ctx::ScanCtx;
pub use types::SignatureScanResult;

/// Extract a lightweight [`SignatureScanResult`] for an independently supplied
/// complete Tcl document, selecting file grammar from the actual Registry.
/// Configured scripts use [`extract_signatures_with_config`]; retained source
/// queries use [`extract_signatures_with_original_bindings`].
///
/// The complete-document entry point for the signature scanner. Runs the main
/// walker (with segmenter-level error recovery seeded from the
/// registry's command names), then resolves factory-wrapper
/// synthetic procs.
#[must_use]
pub fn extract_signatures(source: &str, registry: FactView<'_>) -> SignatureScanResult {
    let grammar = registry
        .profile()
        .map_or_else(tcl_dialect::LexerGrammar::default, |profile| {
            profile.grammar
        });
    extract_signatures_in(
        source,
        tcl_lexer::LexerConfig::for_file_grammar(grammar),
        registry,
        None,
    )
}

/// Scan under the caller's complete source configuration without issuing
/// command bindings, an entry receipt or a native execution premise.
#[must_use]
pub fn extract_signatures_with_config(
    source: &str,
    config: tcl_lexer::LexerConfig,
    registry: FactView<'_>,
) -> SignatureScanResult {
    extract_signatures_in(source, config, registry, None)
}

/// Scan with an independently retained source binding inventory. Exact source
/// bytes, channel and complete lexer configuration must match before callback
/// lookup coordinates can be borrowed. A mismatched inventory is ignored.
/// This entry point never runs source binding analysis or enters a callback.
#[must_use]
pub fn extract_signatures_with_original_bindings(
    source: &str,
    config: tcl_lexer::LexerConfig,
    registry: FactView<'_>,
    bindings: &crate::command_binding::SourceCommandBindings,
) -> SignatureScanResult {
    let image = tcl_lexer::SourceImage::document(source);
    let original = bindings
        .matches_original_source_image(&image, config)
        .then_some(bindings);
    extract_signatures_in(source, config, registry, original)
}

fn extract_signatures_in(
    source: &str,
    config: tcl_lexer::LexerConfig,
    registry: FactView<'_>,
    bindings: Option<&crate::command_binding::SourceCommandBindings>,
) -> SignatureScanResult {
    let known_commands: std::collections::HashSet<&str> = registry.command_names().collect();
    // The caller's full configuration governs every word and body. The
    // standalone entry point above separately selects its registry profile.
    let mut ctx = ScanCtx {
        registry: Some(registry),
        original_bindings: bindings,
        original_image: Some(tcl_lexer::SourceImage::document(source)),
        rules: tcl_syntax::word_rules::WordValueRules::from_config(&config),
        config,
        ..ScanCtx::default()
    };
    // Heads that match the factory-wrapper token shape but are not
    // factories: registry commands carrying `NOT_PROC_FACTORY` (using
    // any-spec semantics so a dialect-shadowed core head still counts)
    // plus the unregistered non-command heads.
    ctx.skip_heads = known_commands
        .iter()
        .filter(|name| registry.is_not_proc_factory(name))
        .map(|name| (*name).to_owned())
        .chain(
            ctx::FACTORY_SKIP_NONCOMMAND_HEADS
                .iter()
                .map(|h| (*h).to_owned()),
        )
        .collect();
    let root = tcl_names::namespace::SignatureNamespaceScope::root(ctx.name_policy());
    walker::scan_in_context(source, None, &root, false, &known_commands, &mut ctx);
    factory::resolve_factory_defs(&mut ctx);
    ctx.result
}
