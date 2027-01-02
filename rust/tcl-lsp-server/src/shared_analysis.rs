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

//! One analysis for all requests that ask the same about a file.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, Shared, WeakShared};
use tcl_compiler::analyser::AnalysisResult;
use tower_lsp_server::ls_types::Uri;

type Analysis = BoxFuture<'static, Arc<AnalysisResult>>;

/// The analyses that requests wait for now, each with the inputs `K` that it
/// is made from.
///
/// The waiting requests own them: one that is cancelled leaves the analysis to
/// the others, and the last one ends it.
pub(crate) struct SharedAnalyses<K> {
    running: Mutex<HashMap<Uri, (K, WeakShared<Analysis>)>>,
}

impl<K> Default for SharedAnalyses<K> {
    fn default() -> Self {
        Self {
            running: Mutex::default(),
        }
    }
}

impl<K: PartialEq> SharedAnalyses<K> {
    pub fn join(&self, uri: &Uri, inputs: K, begin: impl FnOnce() -> Analysis) -> Shared<Analysis> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((same, analysis)) = running.get(uri)
            && *same == inputs
            && let Some(analysis) = analysis.upgrade()
        {
            return analysis;
        }
        running.retain(|_, (_, analysis)| analysis.upgrade().is_some());
        let analysis = begin().shared();
        if let Some(weak) = analysis.downgrade() {
            running.insert(uri.clone(), (inputs, weak));
        }
        analysis
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr as _;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;

    #[tokio::test]
    async fn requests_share_an_analysis_until_its_inputs_change_3859() {
        let uri = Uri::from_str("file:///shared.tcl").unwrap();
        let analyses = SharedAnalyses::default();
        let count = Arc::new(AtomicUsize::new(0));
        let end = Arc::new(Notify::new());
        let begin = || {
            let (count, end) = (Arc::clone(&count), Arc::clone(&end));
            async move {
                count.fetch_add(1, Ordering::SeqCst);
                end.notified().await;
                Arc::default()
            }
            .boxed()
        };
        let mut first = analyses.join(&uri, 1, begin);
        assert!((&mut first).now_or_never().is_none());
        let mut second = analyses.join(&uri, 1, begin);
        let mut other = analyses.join(&uri, 2, begin);
        assert!((&mut second).now_or_never().is_none());
        assert!((&mut other).now_or_never().is_none());
        assert_eq!(count.load(Ordering::SeqCst), 2);

        // A cancelled request leaves the analysis to the others.
        drop((first, other));
        end.notify_one();
        second.await;
        assert_eq!(count.load(Ordering::SeqCst), 2);

        // Nobody has the result any more.
        end.notify_one();
        analyses.join(&uri, 1, begin).await;
        assert_eq!(count.load(Ordering::SeqCst), 3);
    }
}
