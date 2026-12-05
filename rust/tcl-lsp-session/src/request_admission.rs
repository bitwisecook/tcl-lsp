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

//! Handler work permits shared with requests waiting on session publication.

use std::{future::Future, sync::Arc};

use tokio::sync::Semaphore;

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
tokio::task_local! {
    static REQUEST_ADMISSION: std::cell::RefCell<Option<RequestAdmission>>;
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
struct RequestAdmission {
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
pub async fn await_outside_request_admission<F: Future>(future: F) -> F::Output {
    let admission = REQUEST_ADMISSION
        .try_with(|state| {
            let mut state = state.borrow_mut();
            state.as_mut().and_then(|state| {
                let permit = state.permit.take()?;
                let permits = Arc::clone(&state.permits);
                drop(permit);
                Some(permits)
            })
        })
        .ok()
        .flatten();
    let output = future.await;
    if let Some(permits) = admission {
        let permit = permits.acquire_owned().await;
        debug_assert!(permit.is_ok(), "the handler semaphore remains open");
        let restored = REQUEST_ADMISSION.try_with(|state| {
            let mut state = state.borrow_mut();
            debug_assert!(
                state.is_some(),
                "the handler remains in its admission scope"
            );
            if let Some(state) = state.as_mut() {
                state.permit = permit.ok();
            }
        });
        debug_assert!(
            restored.is_ok(),
            "request admission remains scoped to the handler"
        );
    }
    output
}

/// Await work on the browser host, which manages request admission itself.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub async fn await_outside_request_admission<F: Future>(future: F) -> F::Output {
    future.await
}

/// Scope the host's handler permit so shared services can give it back while waiting.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
pub async fn run_with_request_admission<F: Future>(
    permits: Arc<Semaphore>,
    permit: tokio::sync::OwnedSemaphorePermit,
    future: F,
) -> F::Output {
    REQUEST_ADMISSION
        .scope(
            std::cell::RefCell::new(Some(RequestAdmission {
                permits,
                permit: Some(permit),
            })),
            future,
        )
        .await
}

/// Run the browser handler under its host-managed admission.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub async fn run_with_request_admission<F: Future>(
    _permits: Arc<Semaphore>,
    _permit: tokio::sync::OwnedSemaphorePermit,
    future: F,
) -> F::Output {
    // The browser driver owns its request queue and does not use this native
    // transport wrapper. Keep the shared server library runtime-free here.
    future.await
}
