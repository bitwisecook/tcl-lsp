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

//! PEM model projection from `553b71b6dd:dialects/f5/bigip/model/_pem.py`.
//!
//! The annotations select schema properties in the model's field order.
//! `Model` records compatibility fields supplied by the parser or header
//! that have no matching property descriptor.

use super::Field::{Model, Property};
use super::Record;

pub(super) const RECORDS: &[Record] = &[
    Record {
        kind: Some("pem_forwarding_endpoint"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["pool"]),
            Property(&["snat-pool"]),
            Model("source_ip", "String"),
            Model("destination_ip", "String"),
            Property(&["persistence", "type"]),
            Property(&["persistence"]),
            Property(&["translate-address"]),
            Property(&["translate-service"]),
            Property(&["persistence", "fallback"]),
        ],
    },
    Record {
        kind: Some("pem_interception_endpoint"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Property(&["pool"]),
            Property(&["persistence"]),
        ],
    },
    Record {
        kind: Some("pem_listener"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["profile-spm"]),
            Property(&["profile-subscriber-mgmt"]),
            Property(&["virtual-servers"]),
        ],
    },
    Record {
        kind: Some("pem_policy"),
        name: None,
        embedded: false,
        fields: &[Property(&["description"]), Property(&["rules"])],
    },
    Record {
        // A representative profile with both of the model's shared properties.
        kind: Some("pem_profile_radius_aaa"),
        name: Some("BigipPemProfile"),
        embedded: false,
        fields: &[
            Model("profile_type", "String"),
            Property(&["defaults-from"]),
            Property(&["description"]),
        ],
    },
    Record {
        kind: Some("pem_quota_mgmt_rating_group"),
        name: Some("BigipPemRatingGroup"),
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["rating-group-id"]),
            Property(&["default-quota"]),
            Property(&["default-quota-holding-time"]),
            Property(&["default-validity-time"]),
            Property(&["default-threshold"]),
            Property(&["volume", "total-octets"]),
            Property(&["volume", "input-octets"]),
            Property(&["volume", "output-octets"]),
            Property(&["default-quota", "time"]),
            Property(&["time", "consumption-time"]),
            Property(&["time", "usage-time"]),
            Property(&["default-quota", "volume"]),
        ],
    },
    Record {
        kind: Some("pem_irule"),
        name: Some("BigipPemRule"),
        embedded: false,
        fields: &[Model("source", "String"), Model("description", "String")],
    },
    Record {
        kind: Some("pem_service_chain_endpoint"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Property(&["service-endpoints"]),
            Property(&["service-endpoints", "steering-policy"]),
        ],
    },
];
