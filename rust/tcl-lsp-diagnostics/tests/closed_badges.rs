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

//! Retention and eviction through the closed-badge API.

use std::collections::HashMap;

use ls_types::Uri;
use tcl_lsp_diagnostics::closed_badges::ClosedDiagnosticBadges;
use tokio::sync::Mutex;

const BADGE_CAP: usize = 512;

#[tokio::test]
async fn closed_diag_badge_cache_is_capped() {
    let badges = ClosedDiagnosticBadges::default();
    let cache = Mutex::new(HashMap::new());
    let overflow = 64;
    let uris = (0..BADGE_CAP + overflow)
        .map(|i| format!("file:///browse/f{i}.tcl").parse::<Uri>().unwrap())
        .collect::<Vec<_>>();
    let mut generations = Vec::new();

    for (index, uri) in uris.iter().enumerate() {
        generations.push(badges.next_generation(uri).await);
        cache.lock().await.insert(uri.clone(), index);

        let evicted = badges.mark_recent(uri).await;
        if let Some(oldest) = index.checked_sub(BADGE_CAP) {
            assert_eq!(evicted.as_slice(), std::slice::from_ref(&uris[oldest]));
            badges.evict(&evicted, &cache, |_| false).await;
        } else {
            assert!(evicted.is_empty(), "no eviction within capacity");
        }
    }

    {
        let cache = cache.lock().await;
        assert_eq!(cache.len(), BADGE_CAP);
        for (index, uri) in uris.iter().enumerate() {
            let expected = (index >= overflow).then_some(index);
            assert_eq!(cache.get(uri).copied(), expected, "cache entry for {uri:?}");
        }
    }

    for (index, (uri, generation)) in uris.iter().zip(generations).enumerate() {
        assert_eq!(
            badges.is_current(uri, generation).await,
            index >= overflow,
            "closed-run generations share the lifetime of the badge record for {uri:?}",
        );
    }
}

#[tokio::test]
async fn closed_diag_badge_cap_spares_reopened_documents() {
    let badges = ClosedDiagnosticBadges::default();
    let reopened: Uri = "file:///browse/reopened.tcl".parse().unwrap();
    let cache = Mutex::new(HashMap::from([(reopened.clone(), "last report")]));
    let generation = badges.next_generation(&reopened).await;
    assert_eq!(badges.mark_recent(&reopened).await, Vec::<Uri>::new());

    for index in 0..BADGE_CAP - 1 {
        let uri = format!("file:///browse/g{index}.tcl").parse().unwrap();
        assert_eq!(badges.mark_recent(&uri).await, Vec::<Uri>::new());
    }
    let latest = "file:///browse/latest.tcl".parse().unwrap();
    let evicted = badges.mark_recent(&latest).await;
    assert_eq!(evicted.as_slice(), std::slice::from_ref(&reopened));
    badges.evict(&evicted, &cache, |uri| uri == &reopened).await;

    assert_eq!(
        cache.lock().await.get(&reopened).copied(),
        Some("last report"),
        "an open document's cache entry survives the eviction sweep",
    );
    assert!(badges.is_current(&reopened, generation).await);
}
