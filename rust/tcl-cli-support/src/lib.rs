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

//! Shared CLI plumbing for the native `tcl` / `f5` Rust CLIs.
//!
//! Provides input-document resolution (files / directories / inline
//! `--source` / stdin), the
//! source-combining rule the verbs share, output writers (with faithful
//! tab expansion), and the per-dialect [`CommandRegistry`] cache.
//!
//! Behaviour here is asserted against the captured golden output, so the
//! discovery order, supported-extension set, skip-directory set, and the
//! `"\n\n".join(rstrip)` combine rule all match the captured behaviour exactly.

#![forbid(unsafe_code)]

pub mod chrome;
pub mod diagnostics;
pub mod difflib;
pub mod environment;
pub mod graphs;
mod highlight;
mod input;
pub mod minify;
pub mod optimise;
mod output;
pub mod prompt;
pub mod secret_input;
pub mod sink;
pub mod spec_import;
pub mod tk_preview;
pub mod worker;

pub use highlight::{highlight_ansi, highlight_html};
pub use input::{
    CliError, InputDocument, combine_sources, combine_texts, combined_effective_dialect,
    read_input_documents, read_input_documents_as, resolve_dialect,
};
pub use output::{
    OutputTarget, encode_source_output, ensure_ascii, expand_tabs, resolve_use_colour,
    write_binary_output, write_highlighted_output, write_text_output,
};
/// The command registry for `dialect`, with project, user, and shipped
/// `.tclspec` loadables installed.
///
/// A CLI invocation treats its current directory as its workspace root. That
/// gives a project the same automatic `.tcl-lsp/` and `tclpkg.tcl`-adjacent
/// discovery the language server performs, while retaining the user and
/// bundled tiers. The set is loaded once because a CLI process has one stable
/// working directory and exits after its verb completes.
///
/// An owning handle, because the pack-carrying entry it names is refcounted
/// and retirable. A CLI verb resolves its packs once and runs to exit, so in
/// practice the handle simply lives as long as the process — but it is the
/// binding that keeps it alive, not the type.
#[must_use]
pub fn registry_for_dialect(
    dialect: &str,
) -> std::sync::Arc<tcl_registry::registry::CommandRegistry> {
    tcl_spectcl::install::registry_for_dialect_with_packs(dialect, &cli_packs(dialect))
}

/// The discovered loadables' content identity, for
/// [`Analyser::with_pack_overlay`](tcl_compiler::analyser::Analyser::with_pack_overlay).
///
/// The analyser resolves its own registry from its `DialectProfile`, so it
/// needs this number to reach the same pack-carrying entry
/// [`registry_for_dialect`] returns. Without it an EDA document's every
/// command reads as unknown, because the vendor libraries are `.tclspec` packs
/// now and nothing compiled-in answers for them.
///
/// This builds the dialect overlay before returning its key. The analyser's
/// overlay lookup is intentionally read-only, so returning a key without
/// installing the corresponding `(profile, key)` entry would silently fall
/// back to the plain profile.
#[must_use]
pub fn spec_pack_key(dialect: &str) -> u64 {
    let packs = cli_packs(dialect);
    let _registry = tcl_spectcl::install::registry_for_dialect_with_packs(dialect, &packs);
    let store = tcl_registry::model::store_profile_for_environment(dialect);
    let _store = tcl_spectcl::install::registry_with_packs(store, &packs);
    packs.key
}

/// The CLI process's packs, discovered from its current directory, with every
/// bundled pack a dialect asked for so far evaluated in full.
///
/// A bundled vendor library loads manifest-only until a document needs it
/// ([`tcl_spectcl::demand`]), so the set is reloaded when `dialect` widens the
/// demand; a pack already evaluated comes back from the snapshot memo.
fn cli_packs(dialect: &str) -> std::sync::Arc<tcl_spectcl::PackSet> {
    type Loaded = (
        u64,
        Option<std::path::PathBuf>,
        std::sync::Arc<tcl_spectcl::PackSet>,
    );
    static PACKS: std::sync::Mutex<Option<Loaded>> = std::sync::Mutex::new(None);
    tcl_spectcl::demand::enable();
    tcl_spectcl::demand::note_dialect(dialect);
    let generation = tcl_spectcl::demand::generation();
    // Discovery starts from the current directory, which a reused CLI process
    // (`worker`) changes between invocations.
    let cwd = std::env::current_dir().ok();
    let mut held = PACKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((loaded, root, packs)) = held.as_ref()
        && *loaded == generation
        && *root == cwd
    {
        return std::sync::Arc::clone(packs);
    }
    let workspace_roots = cwd.iter().cloned().collect();
    let files = tcl_spectcl::discover(&tcl_spectcl::DiscoveryOptions {
        workspace_roots,
        ..tcl_spectcl::DiscoveryOptions::default()
    });
    let packs = std::sync::Arc::new(tcl_spectcl::bundled::load_discovered(&files));
    // Pack commands and their typed behaviour are one publication. Hook
    // dispatch consults the process-wide plan, while explorer consumers
    // consult the active pack set; publish both before exposing `packs`.
    tcl_spectcl::hooks::publish(&packs);
    tcl_spectcl::bundled::set_active(Some(std::sync::Arc::clone(&packs)));
    *held = Some((generation, cwd, std::sync::Arc::clone(&packs)));
    packs
}

/// Result alias for fallible CLI-support operations.
pub type Result<T> = std::result::Result<T, CliError>;

fn analyse_source(
    source: &str,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> tcl_compiler::analyser::AnalysisResult {
    tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, input.analyser_profile().name)
}
