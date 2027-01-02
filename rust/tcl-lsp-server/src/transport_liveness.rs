// tcl-lsp -- a language server and toolchain for Tcl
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

//! Keeps the LSP stdin reader independent of handler progress.
//!
//! `tower-lsp-server` 0.23 places a 100-item channel in front of
//! `buffer_unordered(max_concurrency)`. Its sole stdin reader awaits a send to
//! that channel. When every handler slot is pending, the channel fills and the
//! reader stops routing input, including responses needed by those handlers.
//!
//! Production uses [`UNBOUNDED_TRANSPORT_CONCURRENCY`] for the transport's
//! `buffer_unordered` limit, so it always absorbs the bounded channel into its
//! own pending-future set. [`DeferredConcurrency`] separately admits only four
//! ordinary request-handler futures at a time, while every JSON-RPC
//! notification bypasses that limit. A notification is protocol progress or
//! state, not work a later request may overtake: in particular, a queued
//! `didChange` must be polled soon enough to draw its [`crate::EditOrder`]
//! ticket before a following read snapshots that barrier. Input routing is
//! effectively unbounded, while ordinary request work retains the upstream
//! default concurrency. A request that outlasts [`ORDINARY_TURN`] moves to a
//! larger set of places, so a few slow ones don't keep the short ones waiting.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use tokio::sync::Semaphore;
use tower::Service;
use tower_lsp_server::jsonrpc::Request;

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
tokio::task_local! {
    static REQUEST_ADMISSION: std::cell::RefCell<Option<RequestAdmission>>;
}

/// How long a request may keep one of the [`DEFAULT_HANDLER_CONCURRENCY`]
/// places.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
const ORDINARY_TURN: std::time::Duration = std::time::Duration::from_millis(20);

/// The places for requests that outlast their ordinary turn. Each can occupy a
/// blocking thread, of which Tokio has 512.
pub const SLOW_REQUEST_CONCURRENCY: usize = 128;

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
struct RequestAdmission {
    /// Where `permit` comes from: the ordinary places, or those for slow
    /// requests once it has moved.
    permits: Arc<Semaphore>,
    permit: Option<tokio::sync::OwnedSemaphorePermit>,
}

/// Await a dependency that does not consume request work capacity.
///
/// A same-document publication wait can otherwise occupy every ordinary
/// request permit and stop an unrelated request from starting. The caller
/// gives its permit back while parked and reacquires one before resuming its
/// handler. Calls outside the production admission scope behave like a plain
/// await, which keeps direct backend tests and notification handlers simple.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
pub(crate) async fn await_outside_request_admission<F: Future>(future: F) -> F::Output {
    let had_permit = REQUEST_ADMISSION
        .try_with(|state| {
            let mut state = state.borrow_mut();
            state.as_mut().and_then(|state| state.permit.take())
        })
        .ok()
        .flatten()
        .is_some();
    let output = future.await;
    if had_permit {
        take_a_place_again().await;
    }
    output
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
async fn take_a_place_again() {
    loop {
        let permits = with_admission(|state| Arc::clone(&state.permits));
        let permit = Arc::clone(&permits)
            .acquire_owned()
            .await
            .expect("handler semaphore is owned by the queued futures");
        let is_current = with_admission(|state| {
            // It may have become a slow request meanwhile.
            let is_current = Arc::ptr_eq(&permits, &state.permits);
            if is_current {
                state.permit = Some(permit);
            }
            is_current
        });
        if is_current {
            return;
        }
    }
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn with_admission<T>(use_it: impl FnOnce(&mut RequestAdmission) -> T) -> T {
    REQUEST_ADMISSION.with(|state| {
        let mut state = state.borrow_mut();
        use_it((state.as_mut()).expect("request admission remains scoped to the handler"))
    })
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(crate) async fn await_outside_request_admission<F: Future>(future: F) -> F::Output {
    future.await
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
async fn run_with_request_admission<F: Future>(
    permits: Arc<Semaphore>,
    permit: tokio::sync::OwnedSemaphorePermit,
    slow: Option<Arc<Semaphore>>,
    future: F,
) -> F::Output {
    REQUEST_ADMISSION
        .scope(
            std::cell::RefCell::new(Some(RequestAdmission {
                permits,
                permit: Some(permit),
            })),
            async move {
                tokio::pin!(future);
                if let Some(slow) = slow {
                    tokio::select! {
                        biased;
                        output = &mut future => return output,
                        () = move_to(slow) => {}
                    }
                }
                future.await
            },
        )
        .await
}

/// Gives the ordinary place of a slow request to the next one. While `slow` is
/// full, the request keeps it.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
async fn move_to(slow: Arc<Semaphore>) {
    crate::rt::sleep(ORDINARY_TURN).await;
    let permit = Arc::clone(&slow)
        .acquire_owned()
        .await
        .expect("handler semaphore is owned by the queued futures");
    with_admission(|state| {
        state.permits = slow;
        // None while the handler waits outside admission.
        if state.permit.is_some() {
            state.permit = Some(permit);
        }
    });
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
async fn run_with_request_admission<F: Future>(
    _permits: Arc<Semaphore>,
    _permit: tokio::sync::OwnedSemaphorePermit,
    _slow: Option<Arc<Semaphore>>,
    future: F,
) -> F::Output {
    // The browser driver owns its request queue and does not use this native
    // transport wrapper. Keep the shared server library runtime-free here.
    future.await
}

/// Makes `buffer_unordered` absorb every queued future rather than waiting for
/// a handler to complete before it reads another item from the input queue.
///
/// `FuturesUnordered` does not allocate this capacity up front. In practice
/// the only bound is the number of messages received from the local editor,
/// which is deliberately not finite: any finite threshold recreates the same
/// liveness cycle at a different queue length.
pub const UNBOUNDED_TRANSPORT_CONCURRENCY: usize = usize::MAX;

/// The ordinary request-handler concurrency retained from
/// `tower-lsp-server`'s default transport configuration. JSON-RPC
/// notifications do not consume these permits.
pub const DEFAULT_HANDLER_CONCURRENCY: usize = 4;

/// A service wrapper which keeps ordinary LSP requests at `limit` concurrent
/// while admitting every notification immediately.
///
/// The inner service's `poll_ready` and `call` run at the same points as they do
/// in the upstream transport. That eager `call` is important: `LspService`
/// registers cancellable request IDs and applies notification setup
/// synchronously. Only polling the returned request future waits for a permit.
/// Every message with no JSON-RPC id bypasses that wait: document-sync
/// notifications need to draw their ordering ticket before a later request
/// observes the edit barrier, and `exit` / `$/cancelRequest` still need to
/// stop work already in progress.
///
/// This intentionally permits an unbounded burst of notification futures, just
/// as the surrounding transport intentionally keeps an unbounded pending set
/// so stdin cannot wedge. The local editor is the only producer. Document-sync
/// mutations serialise through [`crate::EditOrder`]; other notification paths
/// must coalesce or bound their own expensive follow-on work rather than relying
/// on this transport admission limit.
#[derive(Debug)]
pub struct DeferredConcurrency<S> {
    inner: S,
    permits: Arc<Semaphore>,
    slow: Option<Arc<Semaphore>>,
    #[cfg(not(target_family = "wasm"))]
    index_activity: Option<Arc<crate::IndexActivity>>,
}

impl<S> DeferredConcurrency<S> {
    /// Wrap `inner`, polling at most `limit` returned futures concurrently.
    ///
    /// # Panics
    ///
    /// Panics when `limit` is zero, because no ordinary handler could ever
    /// make progress.
    #[must_use]
    pub fn new(inner: S, limit: usize) -> Self {
        assert!(limit > 0, "handler concurrency must be non-zero");
        Self {
            inner,
            permits: Arc::new(Semaphore::new(limit)),
            slow: None,
            #[cfg(not(target_family = "wasm"))]
            index_activity: None,
        }
    }

    /// Let up to `limit` requests that outlast [`ORDINARY_TURN`] give their
    /// place to the next one.
    #[must_use]
    pub fn with_room_for_slow_requests(mut self, limit: usize) -> Self {
        self.slow = Some(Arc::new(Semaphore::new(limit)));
        self
    }

    /// Enable foreground activity tracking for idle index persistence.
    #[cfg(not(target_family = "wasm"))]
    #[must_use]
    pub fn with_index_activity(mut self, activity: Arc<crate::IndexActivity>) -> Self {
        self.index_activity = Some(activity);
        self
    }
}

impl<S> Service<Request> for DeferredConcurrency<S>
where
    S: Service<Request>,
    S::Future: Send + 'static,
    S::Response: 'static,
    S::Error: 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future =
        Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send + 'static>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request) -> Self::Future {
        let permits = Arc::clone(&self.permits);
        let slow = self.slow.clone();
        // JSON-RPC identifies notifications by the absence of an id. Do not
        // name individual document methods here: every notification is protocol
        // progress/state and must be able to begin before a later request takes
        // its edit-order barrier snapshot. `exit` and `$/cancelRequest` are
        // covered by the same protocol rule.
        let is_notification = request.id().is_none();
        // Construct eagerly, before admission. Besides matching Tower's
        // readiness contract, this lets LspService register a request with its
        // cancellation map before a later `$/cancelRequest` is read.
        #[cfg(not(target_family = "wasm"))]
        let activity = self
            .index_activity
            .as_ref()
            .map(crate::index_persistence::IndexActivity::enter);
        let future = self.inner.call(request);
        Box::pin(async move {
            #[cfg(not(target_family = "wasm"))]
            let _activity = activity;
            let permit = if is_notification {
                None
            } else {
                Some(
                    Arc::clone(&permits)
                        .acquire_owned()
                        .await
                        .expect("handler semaphore is owned by the queued futures"),
                )
            };
            if let Some(permit) = permit {
                run_with_request_admission(permits, permit, slow, future).await
            } else {
                future.await
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt as _;
    use std::convert::Infallible;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;
    use tower_lsp_server::ls_types::{
        DidChangeTextDocumentParams, Hover, HoverParams, InitializeParams, InitializeResult,
    };
    use tower_lsp_server::{LanguageServer, LspService};

    #[derive(Clone)]
    struct PeakService {
        active: Arc<AtomicUsize>,
        peak: Arc<AtomicUsize>,
    }

    struct InitiallyPendingService {
        readiness_polls: Arc<AtomicUsize>,
        calls: Arc<AtomicUsize>,
    }

    struct ControlAwareService {
        ordinary_started: Arc<AtomicUsize>,
        controls_called: Arc<AtomicUsize>,
    }

    struct PendingHoverServer {
        hover_polls: Arc<AtomicUsize>,
        changes: Arc<AtomicUsize>,
        reads_observed_change: Arc<AtomicBool>,
    }

    #[derive(Clone)]
    struct PublicationWaitService {
        calls: Arc<AtomicUsize>,
        first_started: Arc<tokio::sync::Notify>,
        release_first: Arc<tokio::sync::Notify>,
    }

    impl Service<Request> for PublicationWaitService {
        type Response = ();
        type Error = Infallible;
        type Future = Pin<Box<dyn Future<Output = Result<(), Infallible>> + Send>>;

        fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn call(&mut self, _request: Request) -> Self::Future {
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            let first_started = Arc::clone(&self.first_started);
            let release_first = Arc::clone(&self.release_first);
            Box::pin(async move {
                if call == 0 {
                    first_started.notify_one();
                    await_outside_request_admission(release_first.notified()).await;
                }
                Ok(())
            })
        }
    }

    impl LanguageServer for PendingHoverServer {
        fn initialize(
            &self,
            _params: InitializeParams,
        ) -> impl Future<Output = tower_lsp_server::jsonrpc::Result<InitializeResult>> {
            std::future::ready(Ok(InitializeResult::default()))
        }

        fn shutdown(&self) -> impl Future<Output = tower_lsp_server::jsonrpc::Result<()>> {
            std::future::ready(Ok(()))
        }

        async fn hover(
            &self,
            _params: HoverParams,
        ) -> tower_lsp_server::jsonrpc::Result<Option<Hover>> {
            self.hover_polls.fetch_add(1, Ordering::SeqCst);
            if self.changes.load(Ordering::SeqCst) != 0 {
                self.reads_observed_change.store(true, Ordering::SeqCst);
                return Ok(None);
            }
            std::future::pending().await
        }

        async fn did_change(&self, _params: DidChangeTextDocumentParams) {
            self.changes.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn request(method: &'static str) -> Request {
        Request::build(method).id(0).finish()
    }

    fn notification(method: &'static str) -> Request {
        Request::build(method).finish()
    }

    /// A request waiting for the matching live publication must return its
    /// admission permit, or four providers for one cold document can stop an
    /// unrelated request from starting.
    #[tokio::test]
    async fn publication_wait_does_not_occupy_request_admission_1854() {
        let calls = Arc::new(AtomicUsize::new(0));
        let first_started = Arc::new(tokio::sync::Notify::new());
        let release_first = Arc::new(tokio::sync::Notify::new());
        let started = first_started.notified();
        tokio::pin!(started);
        started.as_mut().enable();
        let mut service = DeferredConcurrency::new(
            PublicationWaitService {
                calls: Arc::clone(&calls),
                first_started: Arc::clone(&first_started),
                release_first: Arc::clone(&release_first),
            },
            1,
        );

        let waiting = tokio::spawn(service.call(request("waiting")));
        started.await;
        tokio::time::timeout(
            Duration::from_millis(100),
            service.call(request("unrelated")),
        )
        .await
        .expect("an unrelated request was stranded behind a publication waiter")
        .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        release_first.notify_one();
        waiting.await.expect("waiting request panicked").unwrap();
    }

    impl Service<Request> for InitiallyPendingService {
        type Response = ();
        type Error = Infallible;
        type Future = std::future::Ready<Result<(), Infallible>>;

        fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            let poll = self.readiness_polls.fetch_add(1, Ordering::SeqCst);
            if poll == 0 {
                cx.waker().wake_by_ref();
                Poll::Pending
            } else {
                Poll::Ready(Ok(()))
            }
        }

        fn call(&mut self, _request: Request) -> Self::Future {
            self.calls.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Ok(()))
        }
    }

    impl Service<Request> for PeakService {
        type Response = ();
        type Error = Infallible;
        type Future = Pin<Box<dyn Future<Output = Result<(), Infallible>> + Send>>;

        fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn call(&mut self, _request: Request) -> Self::Future {
            let active = Arc::clone(&self.active);
            let peak = Arc::clone(&self.peak);
            Box::pin(async move {
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(20)).await;
                active.fetch_sub(1, Ordering::SeqCst);
                Ok(())
            })
        }
    }

    impl Service<Request> for ControlAwareService {
        type Response = ();
        type Error = Infallible;
        type Future = Pin<Box<dyn Future<Output = Result<(), Infallible>> + Send>>;

        fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn call(&mut self, request: Request) -> Self::Future {
            if matches!(request.method(), "exit" | "$/cancelRequest") {
                self.controls_called.fetch_add(1, Ordering::SeqCst);
                Box::pin(std::future::ready(Ok(())))
            } else {
                let ordinary_started = Arc::clone(&self.ordinary_started);
                Box::pin(async move {
                    ordinary_started.fetch_add(1, Ordering::SeqCst);
                    std::future::pending().await
                })
            }
        }
    }

    #[tokio::test]
    async fn limits_polling_without_limiting_admission() {
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let mut service = DeferredConcurrency::new(
            PeakService {
                active: Arc::clone(&active),
                peak: Arc::clone(&peak),
            },
            2,
        );
        let mut futures = Vec::new();
        for _ in 0..12 {
            std::future::poll_fn(|cx| service.poll_ready(cx))
                .await
                .unwrap();
            futures.push(service.call(request("test")));
        }
        futures_util::future::join_all(futures).await;
        assert_eq!(peak.load(Ordering::SeqCst), 2);
        assert_eq!(active.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn forwards_inner_readiness_before_call() {
        let readiness_polls = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(AtomicUsize::new(0));
        let mut service = DeferredConcurrency::new(
            InitiallyPendingService {
                readiness_polls: Arc::clone(&readiness_polls),
                calls: Arc::clone(&calls),
            },
            1,
        );

        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        service.call(request("test")).await.unwrap();
        assert_eq!(readiness_polls.load(Ordering::SeqCst), 2);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn transport_controls_bypass_saturated_handlers() {
        let ordinary_started = Arc::new(AtomicUsize::new(0));
        let controls_called = Arc::new(AtomicUsize::new(0));
        let mut service = DeferredConcurrency::new(
            ControlAwareService {
                ordinary_started: Arc::clone(&ordinary_started),
                controls_called: Arc::clone(&controls_called),
            },
            2,
        );

        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        let first = tokio::spawn(service.call(request("ordinary/one")));
        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        let second = tokio::spawn(service.call(request("ordinary/two")));
        while ordinary_started.load(Ordering::SeqCst) != 2 {
            tokio::task::yield_now().await;
        }

        for method in ["$/cancelRequest", "exit"] {
            std::future::poll_fn(|cx| service.poll_ready(cx))
                .await
                .unwrap();
            tokio::time::timeout(
                Duration::from_millis(100),
                service.call(notification(method)),
            )
            .await
            .expect("transport control was queued behind saturated handlers")
            .unwrap();
        }
        assert_eq!(controls_called.load(Ordering::SeqCst), 2);

        first.abort();
        second.abort();
    }

    /// Requests that wait for the analysis of a large file must not keep the
    /// others from starting, whatever they wait for.
    #[tokio::test]
    async fn slow_requests_give_their_place_to_the_next_3859() {
        let started = Arc::new(AtomicUsize::new(0));
        let mut service = DeferredConcurrency::new(
            ControlAwareService {
                ordinary_started: Arc::clone(&started),
                controls_called: Arc::new(AtomicUsize::new(0)),
            },
            1,
        )
        .with_room_for_slow_requests(2);
        let slow: Vec<_> = (0..4)
            .map(|_| tokio::spawn(service.call(request("slow"))))
            .collect();
        let reach = |count| {
            let started = Arc::clone(&started);
            tokio::time::timeout(Duration::from_secs(10), async move {
                while started.load(Ordering::SeqCst) < count {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            })
        };
        reach(3).await.expect("a slow request kept its place");
        tokio::time::sleep(ORDINARY_TURN * 3).await;
        assert_eq!(started.load(Ordering::SeqCst), 3, "both limits hold");

        slow[0].abort();
        slow[1].abort();
        reach(4).await.expect("an ended request kept its place");
        slow.iter().for_each(tokio::task::JoinHandle::abort);
    }

    /// A request that moved while it waited for a publication comes back to
    /// the places for slow ones.
    #[tokio::test]
    async fn a_publication_wait_ends_among_the_slow_requests_3859() {
        let first_started = Arc::new(tokio::sync::Notify::new());
        let release_first = Arc::new(tokio::sync::Notify::new());
        let mut service = DeferredConcurrency::new(
            PublicationWaitService {
                calls: Arc::new(AtomicUsize::new(0)),
                first_started: Arc::clone(&first_started),
                release_first: Arc::clone(&release_first),
            },
            1,
        )
        .with_room_for_slow_requests(1);
        let waiting = tokio::spawn(service.call(request("waiting")));
        first_started.notified().await;
        tokio::time::sleep(ORDINARY_TURN * 3).await;
        let _ordinary = Arc::clone(&service.permits).acquire_owned().await.unwrap();
        release_first.notify_one();
        tokio::time::timeout(Duration::from_secs(10), waiting)
            .await
            .expect("it waited for an ordinary place")
            .unwrap()
            .unwrap();
    }

    /// The same when its turn ends while it waits for an ordinary place.
    #[tokio::test]
    async fn a_request_that_comes_back_late_keeps_no_ordinary_place_3859() {
        let (ordinary, slow) = (Arc::new(Semaphore::new(1)), Arc::new(Semaphore::new(1)));
        let permit = Arc::clone(&ordinary).acquire_owned().await.unwrap();
        let [left, taken, is_back] = std::array::from_fn(|_| tokio::sync::Notify::new());
        let handler = async {
            await_outside_request_admission(async {
                left.notify_one();
                taken.notified().await;
            })
            .await;
            is_back.notify_one();
            std::future::pending::<()>().await;
        };
        let request = run_with_request_admission(
            Arc::clone(&ordinary),
            permit,
            Some(Arc::clone(&slow)),
            handler,
        );
        let other = async {
            left.notified().await;
            let other = ordinary.acquire().await.unwrap();
            taken.notify_one();
            tokio::time::sleep(ORDINARY_TURN * 3).await;
            drop(other);
            is_back.notified().await;
            assert_eq!(ordinary.available_permits(), 1);
            assert_eq!(slow.available_permits(), 0);
        };
        tokio::select! {
            () = request => unreachable!("the handler never ends"),
            () = tokio::time::timeout(Duration::from_secs(10), other).map(Result::unwrap) => {}
        }
    }

    #[tokio::test]
    async fn notifications_bypass_saturated_requests() {
        let ordinary_started = Arc::new(AtomicUsize::new(0));
        let controls_called = Arc::new(AtomicUsize::new(0));
        let mut service = DeferredConcurrency::new(
            ControlAwareService {
                ordinary_started: Arc::clone(&ordinary_started),
                controls_called,
            },
            2,
        );

        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        let first = tokio::spawn(service.call(request("ordinary/one")));
        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        let second = tokio::spawn(service.call(request("ordinary/two")));
        while ordinary_started.load(Ordering::SeqCst) != 2 {
            tokio::task::yield_now().await;
        }

        // Generic JSON-RPC notification, deliberately not one of the former
        // `exit` / `$/cancelRequest` method-name exceptions. It must poll its
        // inner future despite every request permit being occupied.
        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        let state_update = tokio::spawn(service.call(notification("textDocument/didChange")));
        while ordinary_started.load(Ordering::SeqCst) != 3 {
            tokio::task::yield_now().await;
        }

        first.abort();
        second.abort();
        state_update.abort();
    }

    #[tokio::test]
    async fn cancellation_reaches_a_request_queued_for_a_permit() {
        let hover_polls = Arc::new(AtomicUsize::new(0));
        let changes = Arc::new(AtomicUsize::new(0));
        let reads_observed_change = Arc::new(AtomicBool::new(false));
        let (inner, _socket) = LspService::new(|_client| PendingHoverServer {
            hover_polls: Arc::clone(&hover_polls),
            changes: Arc::clone(&changes),
            reads_observed_change: Arc::clone(&reads_observed_change),
        });
        let mut service = DeferredConcurrency::new(inner, 1);

        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        let initialize = Request::build("initialize")
            .id(0)
            .params(serde_json::json!({ "capabilities": {} }))
            .finish();
        service.call(initialize).await.unwrap();

        let hover_params = serde_json::json!({
            "textDocument": { "uri": "file:///queued-cancel.tcl" },
            "position": { "line": 0, "character": 0 }
        });
        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        let first = tokio::spawn(
            service.call(
                Request::build("textDocument/hover")
                    .id(1)
                    .params(hover_params.clone())
                    .finish(),
            ),
        );
        while hover_polls.load(Ordering::SeqCst) != 1 {
            tokio::task::yield_now().await;
        }

        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        let queued = tokio::spawn(
            service.call(
                Request::build("textDocument/hover")
                    .id(2)
                    .params(hover_params)
                    .finish(),
            ),
        );
        tokio::task::yield_now().await;
        assert_eq!(
            hover_polls.load(Ordering::SeqCst),
            1,
            "the queued request must not be polled before a permit is free"
        );

        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        service
            .call(
                Request::build("$/cancelRequest")
                    .params(serde_json::json!({ "id": 2 }))
                    .finish(),
            )
            .await
            .unwrap();
        first.abort();

        let response = tokio::time::timeout(Duration::from_secs(1), queued)
            .await
            .expect("queued cancellation did not resolve")
            .expect("queued handler task panicked")
            .expect("LSP service exited while cancelling queued request")
            .expect("cancelled request must return an error response");
        let response = serde_json::to_value(response).unwrap();
        assert_eq!(response["error"]["code"], -32800);
        assert_eq!(
            hover_polls.load(Ordering::SeqCst),
            1,
            "a request cancelled while queued must never poll its handler"
        );
    }

    #[tokio::test]
    async fn did_change_notification_precedes_a_read_after_request_saturation() {
        let hover_polls = Arc::new(AtomicUsize::new(0));
        let changes = Arc::new(AtomicUsize::new(0));
        let reads_observed_change = Arc::new(AtomicBool::new(false));
        let (inner, _socket) = LspService::new(|_client| PendingHoverServer {
            hover_polls: Arc::clone(&hover_polls),
            changes: Arc::clone(&changes),
            reads_observed_change: Arc::clone(&reads_observed_change),
        });
        let mut service = DeferredConcurrency::new(inner, 1);

        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        service
            .call(
                Request::build("initialize")
                    .id(0)
                    .params(serde_json::json!({ "capabilities": {} }))
                    .finish(),
            )
            .await
            .unwrap();

        let hover_params = serde_json::json!({
            "textDocument": { "uri": "file:///notification-order.tcl" },
            "position": { "line": 0, "character": 0 }
        });
        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        let blocked_read = tokio::spawn(
            service.call(
                Request::build("textDocument/hover")
                    .id(1)
                    .params(hover_params.clone())
                    .finish(),
            ),
        );
        while hover_polls.load(Ordering::SeqCst) != 1 {
            tokio::task::yield_now().await;
        }

        // This is the protocol shape from the edit-stress regression: a
        // document-sync notification arrives while request permits are full,
        // then a reader follows it. The notification has no id, and must update
        // state before the next read is admitted.
        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        tokio::time::timeout(
            Duration::from_millis(100),
            service.call(
                Request::build("textDocument/didChange")
                    .params(serde_json::json!({
                        "textDocument": {
                            "uri": "file:///notification-order.tcl",
                            "version": 2
                        },
                        "contentChanges": [{ "text": "set current 1\n" }]
                    }))
                    .finish(),
            ),
        )
        .await
        .expect("didChange was queued behind a saturated request")
        .unwrap();
        assert_eq!(changes.load(Ordering::SeqCst), 1);

        blocked_read.abort();
        std::future::poll_fn(|cx| service.poll_ready(cx))
            .await
            .unwrap();
        tokio::time::timeout(
            Duration::from_secs(1),
            service.call(
                Request::build("textDocument/hover")
                    .id(2)
                    .params(hover_params)
                    .finish(),
            ),
        )
        .await
        .expect("read stayed queued after the saturated request was cancelled")
        .expect("LSP service returned an exit error")
        .expect("read request did not receive a response");
        assert!(
            reads_observed_change.load(Ordering::SeqCst),
            "the post-change read did not observe the notification's state"
        );
    }
}
