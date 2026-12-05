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

//! Semantic-token cache and refresh state shared by server handlers.

use std::collections::HashMap;
use std::sync::Arc;

use ls_types::Uri;
use tokio::sync::Mutex;

/// Latest packed semantic tokens and result identifier by document URI.
pub type SemanticTokensCache = Arc<Mutex<HashMap<Uri, (String, Vec<u32>)>>>;

/// The enriched token stream already requested by the client, hashed by URI.
pub type EnrichedRefreshAsked = Arc<Mutex<HashMap<Uri, u64>>>;

/// Pending convergence requests and their coalescing flags by URI.
pub(crate) type ConvergenceInFlight = Arc<std::sync::Mutex<HashMap<Uri, bool>>>;

/// Token results, convergence claims and refresh accounting for one session.
#[derive(Default)]
pub struct TokenState {
    /// Per-URI cache of the last semantic-token stream we served — its
    /// `resultId` and the packed integer data.  Lets
    /// `textDocument/semanticTokens/full/delta` answer with a minimal
    /// token-aligned `core_semantic_tokens::diff` edit instead of resending
    /// the whole stream, the incremental behaviour rust-analyzer / clangd use.
    /// Every editor that speaks `full/delta` (`VS Code`, Zed, Neovim, eglot, …)
    /// benefits: a keystroke transmits a few changed tokens rather than the
    /// entire document, which keeps the client's token round-trip — and, for
    /// eglot, its stale-repaint window — small on large files.
    /// Keyed by URI; the entry is refreshed on every `full` / `full/delta`
    /// response and evicted on `did_close`.  `Arc` so the detached
    /// semantic-tokens background continuation (see
    /// `Backend::semantic_tokens_core_data`) can compare the enriched result
    /// it lands against what was last served, without borrowing `Backend`.
    pub last_semantic_tokens: SemanticTokensCache,

    /// Per-URI hash of the enriched token stream a convergence continuation has
    /// already asked the client to re-pull — the termination bound on the
    /// converge → refresh → re-request cycle.  See `EnrichedRefreshAsked`.
    pub semantic_tokens_refresh_asked: EnrichedRefreshAsked,

    /// Set while a debounced `workspace/semanticTokens/refresh` fire is
    /// scheduled (see [`crate::token_refresh::SemanticTokensRefreshCtx::request_refresh_coalesced`]).
    /// The refresh carries no data — a client that receives it simply
    /// re-pulls current tokens for every document it has open — so any
    /// number of enriched results landing while a fire is already scheduled
    /// ride along with it; there is nothing to lose by not scheduling a
    /// second one. Without this, many cold large tabs finishing their
    /// enriched computation around the same time (e.g. on startup) would
    /// each fire their own workspace-wide refresh, and a client that does
    /// not coalesce them itself (`VS Code` does; eglot may not) would re-pull
    /// every open document once per refresh.
    pub(crate) semantic_tokens_refresh_pending: Arc<std::sync::atomic::AtomicU8>,

    /// URIs with a detached semantic-token convergence continuation in flight.
    /// `semantic_tokens_refresh_pending` above coalesces the resulting
    /// *notification*; this bounds the **work**, which is what holds a document
    /// copy and a queued blocking job.  Shared by the `range` and `full` timeout
    /// paths, since both settle into the same workspace-scoped refresh — see
    /// [`crate::token_refresh::ConvergenceGuard`].
    pub(crate) semantic_tokens_convergence: ConvergenceInFlight,
}

impl TokenState {
    /// Borrow the token maps cleared by document retirement. A running
    /// convergence claim releases itself when its continuation finishes.
    #[must_use]
    pub fn retirement_caches(&self) -> (&SemanticTokensCache, &EnrichedRefreshAsked) {
        let Self {
            last_semantic_tokens,
            semantic_tokens_refresh_asked,
            semantic_tokens_convergence: _,
            semantic_tokens_refresh_pending: _,
        } = self;
        (last_semantic_tokens, semantic_tokens_refresh_asked)
    }
}
