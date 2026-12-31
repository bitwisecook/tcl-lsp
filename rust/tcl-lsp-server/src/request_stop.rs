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

//! Ends a request that computes for long. Dropping its future ends it only at
//! an await, so the computing itself asks here whether to go on.

use std::sync::Arc;

use tokio::sync::watch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// A file that the answer depends on was edited; it is worth another try.
    Edit,
    /// The client doesn't wait for the answer any more.
    Cancelled,
    /// The client asked for the next one.
    Replaced,
    /// It took too long.
    Late,
}

#[derive(Clone)]
pub(crate) struct Stop(Arc<watch::Sender<Option<Why>>>);

impl Stop {
    pub(crate) fn new() -> Self {
        Self(Arc::new(watch::Sender::new(None)))
    }

    /// The first reason stays, but an edit gives way to any other.
    pub(crate) fn ask(&self, why: Why) {
        self.0.send_if_modified(|now| {
            let is_new = matches!(now, None | Some(Why::Edit)) && *now != Some(why);
            if is_new {
                *now = Some(why);
            }
            is_new
        });
    }

    pub(crate) fn why(&self) -> Option<Why> {
        *self.0.borrow()
    }

    pub(crate) async fn asked(&self) -> Why {
        let mut asked = self.0.subscribe();
        loop {
            if let Some(why) = *asked.borrow_and_update() {
                return why;
            }
            if asked.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
        }
    }

    pub(crate) fn forget_edit(&self) {
        self.0
            .send_if_modified(|now| now.take_if(|why| *why == Why::Edit).is_some());
    }

    /// Asks the request to stop when its handler is dropped.
    pub(crate) fn with_the_handler(&self) -> StopOnDrop {
        StopOnDrop(self.clone())
    }

    fn is_shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }
}

pub(crate) struct StopOnDrop(Stop);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.ask(Why::Cancelled);
    }
}

/// The requests of one kind that still run.
#[derive(Default)]
pub(crate) struct Running(std::sync::Mutex<Vec<(Stop, crate::rt::Instant)>>);

impl Running {
    /// A client that sends several at once gets every answer, but one that
    /// asks again after this time has given up the old request.
    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);

    pub(crate) fn start(&self) -> Stop {
        let stop = Stop::new();
        let mut running = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        running.retain(|(other, since)| {
            let is_old = since.elapsed() > Self::PATIENCE;
            if is_old {
                other.ask(Why::Replaced);
            }
            !is_old && other.is_shared()
        });
        running.push((stop.clone(), crate::rt::Instant::now()));
        stop
    }

    #[cfg(test)]
    pub(crate) fn is_any_left(&self) -> bool {
        (self.0.lock().unwrap().iter()).any(|(stop, _)| stop.is_shared())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_reason_to_end_outlives_an_edit() {
        let stop = Stop::new();
        stop.ask(Why::Edit);
        assert_eq!(stop.asked().await, Why::Edit);
        stop.ask(Why::Cancelled);
        stop.ask(Why::Edit);
        stop.forget_edit();
        assert_eq!(stop.why(), Some(Why::Cancelled));
    }

    #[test]
    fn an_edit_is_forgotten_before_the_next_try() {
        let stop = Stop::new();
        stop.ask(Why::Edit);
        stop.forget_edit();
        assert_eq!(stop.why(), None);
    }

    #[test]
    fn a_dropped_handler_ends_its_request() {
        let stop = Stop::new();
        drop(stop.with_the_handler());
        assert_eq!(stop.why(), Some(Why::Cancelled));
    }

    #[tokio::test(start_paused = true)]
    async fn only_an_old_request_ends_for_a_new_one() {
        let running = Running::default();
        let first = running.start();
        let second = running.start();
        assert_eq!(first.why(), None);
        tokio::time::advance(Running::PATIENCE * 2).await;
        let third = running.start();
        assert_eq!(first.why(), Some(Why::Replaced));
        assert_eq!(second.why(), Some(Why::Replaced));
        assert_eq!(third.why(), None);
    }
}
