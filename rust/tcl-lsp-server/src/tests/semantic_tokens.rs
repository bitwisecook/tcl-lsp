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

//! Semantic tokens: tiers, convergence claims and refresh requests.

use std::future::{Future, ready};
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use ls_types::{
    DidOpenTextDocumentParams, InitializeParams, InitializeResult, PartialResultParams,
    SemanticTokensDeltaParams, SemanticTokensFullDeltaResult, SemanticTokensParams,
    SemanticTokensResult, TextDocumentIdentifier, TextDocumentItem, WorkDoneProgressParams,
};
use serde_json::{Value, json};
use tcl_lsp_session::token_refresh::{
    EnrichedDelivery, SemanticTokensRefreshReason, refresh_if_coalesced,
};
use tcl_lsp_session::token_state::TokenState;
use tower::{Service as _, ServiceExt as _};
use tower_lsp_server::jsonrpc::{self, Request, Response};
use tower_lsp_server::{ClientSocket, LanguageServer, LspService};

use super::*;

struct RefreshService(Backend);

impl LanguageServer for RefreshService {
    fn initialize(
        &self,
        _: InitializeParams,
    ) -> impl Future<Output = jsonrpc::Result<InitializeResult>> {
        ready(Ok(InitializeResult::default()))
    }

    fn shutdown(&self) -> impl Future<Output = jsonrpc::Result<()>> {
        ready(Ok(()))
    }
}

async fn refresh_client() -> (Backend, ClientSocket) {
    let (mut service, socket) = LspService::new(|client| RefreshService(Backend::new(client)));
    let initialize = Request::build("initialize")
        .id(0)
        .params(json!({ "capabilities": {} }))
        .finish();
    let initialized = service.ready().await.unwrap().call(initialize).await;
    assert!(initialized.unwrap().unwrap().is_ok());
    (service.inner().0.clone(), socket)
}

async fn next_refresh_message(socket: &mut ClientSocket) -> Request {
    crate::rt::timeout(Duration::from_secs(1), socket.next())
        .await
        .expect("refresh sends a message")
        .expect("editor connection stays open")
}

async fn expect_refresh(socket: &mut ClientSocket, reasons: &str) {
    let marker = next_refresh_message(socket).await;
    assert_eq!(marker.method(), "window/logMessage");
    assert_eq!(
        marker.params(),
        Some(&json!({
            "type": 4,
            "message": format!("[timing] semantic_tokens.refresh.fired (reason={reasons})"),
        })),
    );
    let refresh = next_refresh_message(socket).await;
    assert_eq!(refresh.method(), "workspace/semanticTokens/refresh");
    let (_, id, _) = refresh.into_parts();
    socket
        .send(Response::from_parts(id.unwrap(), Ok(Value::Null)))
        .await
        .unwrap();
}

/// Detached refreshes leave the last served token stream available as a
/// `semanticTokens/full/delta` baseline.
#[tokio::test]
async fn semantic_tokens_refresh_ctx_never_mutates_the_cache() {
    tcl_catalogue::install_with!(&tcl_spectcl::core_surfaces::JIM)
        .expect("install the server's command surfaces");
    let backend = test_backend();
    let uri = Uri::from_str("file:///refresh-ctx.tcl").unwrap();
    let ctx = backend
        .session
        .tokens
        .refresh_context(&backend.session.client);

    let detached = [0, 0, 1, 0, 0];
    assert_eq!(
        ctx.deliver_if_changed(&uri, &detached).await,
        EnrichedDelivery::RefreshRequested,
        "a missing served entry must request a refresh",
    );
    assert_eq!(
        ctx.deliver_if_changed(&uri, &detached).await,
        EnrichedDelivery::RefreshSuppressed,
        "the first detached computation did not serve tokens",
    );

    backend
        .did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem::new(
                uri.clone(),
                "tcl".to_owned(),
                1,
                "set value 1\n".to_owned(),
            ),
        })
        .await;
    let document = TextDocumentIdentifier { uri: uri.clone() };
    let Some(SemanticTokensResult::Tokens(served)) = backend
        .semantic_tokens_full(SemanticTokensParams {
            text_document: document.clone(),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("full tokens request succeeds")
    else {
        panic!("the opened document must serve full tokens");
    };
    let packed = served
        .data
        .iter()
        .flat_map(|token| {
            [
                token.delta_line,
                token.delta_start,
                token.length,
                token.token_type,
                token.token_modifiers_bitset,
            ]
        })
        .collect::<Vec<_>>();
    assert_eq!(
        ctx.deliver_if_changed(&uri, &packed).await,
        EnrichedDelivery::ComparedEqual,
        "a matching detached stream must be reported distinctly",
    );

    let mut changed = packed.clone();
    changed.extend_from_slice(&[1, 0, 1, 0, 0]);
    assert_eq!(
        ctx.deliver_if_changed(&uri, &changed).await,
        EnrichedDelivery::RefreshRequested,
        "a changed stream must report its refresh request",
    );
    assert_eq!(
        ctx.deliver_if_changed(&uri, &packed).await,
        EnrichedDelivery::ComparedEqual,
        "a detached computation must leave the served stream in place",
    );
    let delta = backend
        .semantic_tokens_full_delta(SemanticTokensDeltaParams {
            text_document: document,
            previous_result_id: served.result_id.expect("full tokens have a result id"),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("delta tokens request succeeds");
    assert!(matches!(
        delta,
        Some(SemanticTokensFullDeltaResult::TokensDelta(_))
    ));
}

/// The converge → refresh → re-request cycle must terminate.
///
/// A request that overruns the fast-path budget serves the coarse tier and
/// caches *that*, so the continuation's enriched stream differs and asks
/// for a refresh.  If the client's re-request also overruns the budget —
/// which a loaded machine does even on a warm memo — the coarse tier is
/// served and cached again, and the identical enriched stream asks for the
/// identical refresh.  Left unbounded the server fires a workspace-wide
/// `workspace/semanticTokens/refresh` every debounce window forever,
/// cancelling and re-issuing the editor's in-flight token request each
/// time, so a `provideDocumentSemanticTokens` call never settles.  The
/// second ask for the same enriched bytes must be dropped; a genuinely
/// different enriched stream must still get through.
#[tokio::test]
async fn a_repeated_identical_enriched_stream_asks_for_one_refresh_only() {
    let backend = test_backend();
    let uri = Uri::from_str("file:///storm.tcl").unwrap();
    let other = Uri::from_str("file:///storm-other.tcl").unwrap();
    let ctx = backend
        .session
        .tokens
        .refresh_context(&backend.session.client);
    // Round 1: the coarse tier was served and cached; the enriched stream
    // differs, so the client is asked to re-pull.
    let coarse = ("coarse".to_owned(), vec![0, 0, 3, 1, 0]);
    let enriched = vec![0, 0, 3, 7, 0];
    backend
        .session
        .tokens
        .last_semantic_tokens
        .lock()
        .await
        .insert(uri.clone(), coarse.clone());
    assert_eq!(
        ctx.deliver_if_changed(&uri, &enriched).await,
        EnrichedDelivery::RefreshRequested,
        "the first enriched stream that differs must ask for a refresh",
    );
    // Round 2: the re-request overran the budget again, so the same coarse
    // stream is cached and the same enriched stream lands. Asking again
    // could only repeat what the client has already been told.
    backend
        .session
        .tokens
        .last_semantic_tokens
        .lock()
        .await
        .insert(uri.clone(), coarse.clone());
    assert_eq!(
        ctx.deliver_if_changed(&uri, &enriched).await,
        EnrichedDelivery::RefreshSuppressed,
        "a repeat ask for the identical enriched stream must be dropped",
    );
    // A genuinely different enriched stream (an edit landed, a cross-file
    // class resolved) re-arms the ask.
    assert_eq!(
        ctx.deliver_if_changed(&uri, &[0, 0, 3, 9, 0]).await,
        EnrichedDelivery::RefreshRequested,
        "a changed enriched stream must ask again",
    );
    // The bound is per URI, not global.
    backend
        .session
        .tokens
        .last_semantic_tokens
        .lock()
        .await
        .insert(other.clone(), coarse);
    assert_eq!(
        ctx.deliver_if_changed(&other, &enriched).await,
        EnrichedDelivery::RefreshRequested,
        "another document's identical stream must ask on its own account",
    );
}

/// The full-token settled marker is a test-client contract: only these
/// three outcomes permit a caller to accept the response it already has.
/// In particular, a repeat-suppressed stream still differs from that
/// response even though the server correctly declines to issue another
/// workspace-wide refresh.
#[test]
fn full_settle_outcomes_keep_final_and_retryable_states_distinct() {
    assert_eq!(
        FullSettleOutcome::ServedEnriched.as_str(),
        "served-enriched"
    );
    assert_eq!(FullSettleOutcome::ComparedEqual.as_str(), "compared-equal");
    assert_eq!(FullSettleOutcome::NoAnalysis.as_str(), "no-analysis");
    assert_eq!(
        FullSettleOutcome::RefreshRequested.as_str(),
        "refresh-requested"
    );
    assert_eq!(
        FullSettleOutcome::RefreshSuppressed.as_str(),
        "refresh-suppressed"
    );
    assert_eq!(FullSettleOutcome::Cancelled.as_str(), "cancelled");
    assert_eq!(FullSettleOutcome::Coalesced.as_str(), "coalesced");
}

/// Range convergence must expose the same distinction as the full-token
/// path. In particular, `refresh-suppressed` is not `compared-equal`: the
/// bytes still differ even though the bounded repeat ask correctly did not
/// schedule another workspace refresh.
#[test]
fn range_settle_outcomes_keep_equal_and_suppressed_states_distinct() {
    assert_eq!(
        RangeSettleOutcome::ServedEnriched.as_str(),
        "served-enriched"
    );
    assert_eq!(RangeSettleOutcome::ComparedEqual.as_str(), "compared-equal");
    assert_eq!(
        RangeSettleOutcome::RefreshRequested.as_str(),
        "refresh-requested"
    );
    assert_eq!(
        RangeSettleOutcome::RefreshSuppressed.as_str(),
        "refresh-suppressed"
    );
    assert_eq!(RangeSettleOutcome::Cancelled.as_str(), "cancelled");
    assert_eq!(RangeSettleOutcome::NoAnalysis.as_str(), "no-analysis");
    assert_eq!(RangeSettleOutcome::Coalesced.as_str(), "coalesced");
}

/// A coalesced fire names every reason that rode along, never just the one
/// that happened to schedule it.
///
/// The whole point of the attribution is that an observer can
/// tell its own refresh from another subsystem's. If a convergence ask
/// riding along on a pack-reload-owned fire were reported as `pack-reload`
/// alone, a test counting convergence refreshes would miss a real one — the
/// attribution would be worse than none.
#[tokio::test(start_paused = true)]
async fn a_coalesced_refresh_names_every_reason_that_rode_along() {
    let (backend, mut socket) = refresh_client().await;
    backend.request_semantic_tokens_retry(SemanticTokensRefreshReason::Convergence);
    expect_refresh(&mut socket, "convergence").await;
    backend.request_semantic_tokens_retry(SemanticTokensRefreshReason::PackReload);
    expect_refresh(&mut socket, "pack-reload").await;

    // Pack reload schedules the fire, but the marker lists both reasons in
    // their defined order.
    backend.request_semantic_tokens_retry(SemanticTokensRefreshReason::PackReload);
    backend.request_semantic_tokens_retry(SemanticTokensRefreshReason::Convergence);
    expect_refresh(&mut socket, "convergence+pack-reload").await;
}

/// A registry-wide reload's refresh is not the convergence path's.
#[tokio::test(start_paused = true)]
async fn a_pack_reload_refresh_is_not_attributed_to_convergence() {
    let (backend, mut socket) = refresh_client().await;
    backend.request_semantic_tokens_retry(SemanticTokensRefreshReason::PackReload);
    expect_refresh(&mut socket, "pack-reload").await;
}

/// A cancelled pair of Salsa enrichment reads
/// is not a terminal coarse result. It schedules the same bounded,
/// workspace-wide re-pull used by detached convergence.
#[tokio::test(start_paused = true)]
async fn cancelled_range_enrichment_schedules_retry_1854() {
    let (backend, mut socket) = refresh_client().await;
    assert!(backend.retry_cancelled_range(RangeSettleOutcome::Cancelled));
    expect_refresh(&mut socket, "convergence").await;
}

/// A fire already scheduled must absorb a second request rather than
/// scheduling a duplicate: the `workspace/semanticTokens/refresh`
/// notification carries no data, so a client that receives it re-pulls
/// current tokens for every open document — any other document's
/// enriched result landing during the debounce window rides along with
/// the fire already scheduled. Guards against the "many cold large tabs
/// finish around the same time" thundering-herd case.
#[tokio::test(start_paused = true)]
async fn semantic_tokens_refresh_ctx_dedupes_concurrent_refreshes() {
    let (backend, mut socket) = refresh_client().await;
    let uri = Uri::from_str("file:///refresh-dedup.tcl").unwrap();
    let other = Uri::from_str("file:///refresh-dedup-other.tcl").unwrap();
    let ctx = backend
        .session
        .tokens
        .refresh_context(&backend.session.client);

    ctx.deliver_if_changed(&uri, &[1, 2, 3]).await;
    ctx.deliver_if_changed(&other, &[4, 5, 6]).await;
    assert!(
        crate::rt::timeout(Duration::from_millis(49), socket.next())
            .await
            .is_err(),
        "the refresh must wait for its 50 ms debounce window",
    );
    expect_refresh(&mut socket, "convergence").await;
    assert!(
        crate::rt::timeout(Duration::from_millis(100), socket.next())
            .await
            .is_err(),
        "the second changed stream must ride along with the scheduled fire",
    );

    ctx.deliver_if_changed(&uri, &[7, 8, 9]).await;
    expect_refresh(&mut socket, "convergence").await;
}

/// Only the first of several concurrent convergence attempts on one
/// URI may detach a continuation, and the claim is released once it
/// finishes, so the next request converges normally. Other URIs are
/// independent.
#[test]
fn convergence_guard_admits_one_continuation_per_uri() {
    let tokens = TokenState::default();
    let uri = Uri::from_str("file:///cold.tcl").unwrap();
    let other = Uri::from_str("file:///warm.tcl").unwrap();

    let first = tokens
        .claim_convergence(&uri)
        .expect("the first attempt detaches");
    assert!(
        tokens.claim_convergence(&uri).is_none(),
        "a second attempt on the same URI must not detach a redundant continuation",
    );
    let sibling = tokens
        .claim_convergence(&other)
        .expect("a different URI is unaffected");

    drop(first);
    let again = tokens
        .claim_convergence(&uri)
        .expect("a completed continuation releases its URI");
    drop(again);
    drop(sibling);
    assert!(tokens.claim_convergence(&uri).is_some());
    assert!(tokens.claim_convergence(&other).is_some());
}

/// A claim reports whether anything was
/// coalesced onto it, and `refresh_if_coalesced` turns that into a refresh
/// exactly when the claim holder itself decided against one.
///
/// Without this a skipped viewport is stranded: it detached no
/// continuation of its own on the strength of this claim's refresh, but
/// the claim only refreshes when *its* comparison found a difference.
#[tokio::test(start_paused = true)]
async fn coalesced_claim_refreshes_even_when_the_holder_found_no_difference() {
    let (backend, mut socket) = refresh_client().await;
    let tokens = &backend.session.tokens;
    let refresh_ctx = tokens.refresh_context(&backend.session.client);
    let uri = Uri::from_str("file:///coalesced.tcl").unwrap();

    let mut lone = tokens.claim_convergence(&uri).expect("claimed");
    assert!(
        !refresh_if_coalesced(&refresh_ctx, &mut lone, false),
        "a solitary claim that found no difference must not refresh",
    );
    assert!(
        crate::rt::timeout(Duration::from_millis(100), socket.next())
            .await
            .is_err(),
        "no refresh may have been scheduled",
    );

    let mut held = tokens
        .claim_convergence(&uri)
        .expect("re-claimed after release");
    assert!(
        tokens.claim_convergence(&uri).is_none(),
        "the second request coalesces onto the held claim",
    );
    assert!(
        refresh_if_coalesced(&refresh_ctx, &mut held, false),
        "a coalesced claim must refresh on behalf of the requests it absorbed",
    );
    expect_refresh(&mut socket, "convergence").await;
    assert!(
        tokens.claim_convergence(&uri).is_some(),
        "releasing must drop the claim so the next request converges normally",
    );
}

/// The cancelled/error arm of the same rule: the claim holder's reads dying
/// must not swallow the coalesced requests' only chance at a refresh.
#[tokio::test]
async fn a_released_claims_coalesced_flag_survives_a_cancelled_holder() {
    let backend = test_backend();
    let tokens = &backend.session.tokens;
    let refresh_ctx = tokens.refresh_context(&backend.session.client);
    let uri = Uri::from_str("file:///cancelled.tcl").unwrap();
    let mut held = tokens.claim_convergence(&uri).expect("claimed");
    assert!(tokens.claim_convergence(&uri).is_none());
    assert!(tokens.claim_convergence(&uri).is_none());
    assert!(
        refresh_if_coalesced(&refresh_ctx, &mut held, false),
        "two coalesced requests must be reported to the holder",
    );
    // A second release and then dropping the guard must preserve a later
    // request's claim.
    let later = tokens.claim_convergence(&uri).expect("re-claimed");
    assert!(!refresh_if_coalesced(&refresh_ctx, &mut held, false));
    drop(held);
    assert!(
        tokens.claim_convergence(&uri).is_none(),
        "the released guard must not evict the later claim",
    );
    drop(later);
}

/// The claim is a guard, not a flag, so a continuation that is
/// aborted mid-flight (or panics) still releases its URI — a stuck marker
/// would silence convergence for that document for the session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn convergence_guard_releases_on_cancellation() {
    let tokens = TokenState::default();
    let uri = Uri::from_str("file:///aborted.tcl").unwrap();
    let guard = tokens.claim_convergence(&uri).expect("claimed");

    let task = crate::rt::spawn(async move {
        // Never completes; the abort below drops the future — and the guard
        // it owns — instead.
        crate::rt::sleep(std::time::Duration::from_hours(1)).await;
        drop(guard);
    });
    task.abort();
    assert!(task.await.is_err(), "the continuation was cancelled");

    assert!(
        tokens.claim_convergence(&uri).is_some(),
        "a cancelled continuation must release its URI",
    );
}
