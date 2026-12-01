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

//! A host that mounts one vendor pack still gets the shipped loadables.

use std::path::PathBuf;

use tcl_dialect::model::WorkspaceTrust;
use tcl_spectcl::discovery::{DiscoveryOptions, VIRTUAL_PACK_MOUNT, discover_in};

#[test]
fn a_host_mount_pack_does_not_displace_the_shipped_loadables() {
    crate::install_surfaces();
    // `load_discovered_in`'s embedded fallback keys on a *shipped
    // directory*, not on the bundled tier being empty, so a host that
    // upserts one vendor pack still gets the EDA libraries.
    let store = tcl_lsp_core::vfs::MemoryStore::new();
    store.upsert(
        PathBuf::from(VIRTUAL_PACK_MOUNT).join("vendor.tclspec"),
        b"speclib hostvendor 1 {}\n".to_vec(),
    );
    let found = discover_in(
        &store,
        &DiscoveryOptions {
            skip_user_tier: true,
            ..DiscoveryOptions::default()
        },
    );
    let loaded = tcl_spectcl::bundled::load_discovered_in(&store, &found, WorkspaceTrust::Trusted);
    let names: Vec<&str> = loaded.packs.iter().map(|p| p.name.as_str()).collect();
    assert!(names.contains(&"hostvendor"), "{names:?}");
    assert!(
        names.len() > 1,
        "the shipped loadables must survive: {names:?}"
    );
}
