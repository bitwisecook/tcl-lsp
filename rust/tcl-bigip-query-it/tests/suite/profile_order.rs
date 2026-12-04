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

//! Profile traffic ordering against the installed catalogue.

use std::collections::HashMap;
use tcl_bigip_query::builtins::f5profile::{
    order_profiles_by_traffic, order_profiles_with_types, profile_traffic_rank,
};

#[test]
fn ranks_transport_before_application() {
    crate::install();
    assert!(profile_traffic_rank("TCP") < profile_traffic_rank("HTTP"));
    // Engine underscore spelling still resolves through the registry.
    assert!(profile_traffic_rank("CLIENT_SSL") < profile_traffic_rank("HTTP"));
    assert!(profile_traffic_rank("TCP") < profile_traffic_rank("CLIENT_SSL"));
    assert!(profile_traffic_rank("ProfileType.SERVER_SSL") < profile_traffic_rank("HTTP"));
}

#[test]
fn orders_default_profiles_by_name() {
    crate::install();
    let refs = vec!["/Common/http".to_owned(), "/Common/tcp".to_owned()];
    let out = order_profiles_by_traffic(&refs, |_| None);
    assert_eq!(
        out,
        vec!["/Common/tcp".to_owned(), "/Common/http".to_owned()]
    );
}

#[test]
fn relative_refs_resolve_by_leaf_against_full_path_inventory() {
    crate::install();
    // Virtual attaches partition-relative names; inventory is full-path
    // keyed. Leaf matching still types them, so a custom HTTP profile is
    // ordered after the transport profile.
    let mut types = HashMap::new();
    types.insert("/Common/my_http".to_owned(), "HTTP".to_owned());
    types.insert("/Common/my_tcp".to_owned(), "TCP".to_owned());
    let refs = vec!["my_http".to_owned(), "my_tcp".to_owned()];
    let out = order_profiles_with_types(&refs, &types);
    assert_eq!(out, vec!["my_tcp".to_owned(), "my_http".to_owned()]);
}

#[test]
fn resolver_types_win_over_name_inference() {
    crate::install();
    // A custom-named HTTP profile is ordered after TCP via the resolver.
    let refs = vec!["/Common/weird_name".to_owned(), "/Common/tcp".to_owned()];
    let out = order_profiles_by_traffic(&refs, |r| {
        (r == "/Common/weird_name").then(|| "HTTP".to_owned())
    });
    assert_eq!(
        out,
        vec!["/Common/tcp".to_owned(), "/Common/weird_name".to_owned()]
    );
}
