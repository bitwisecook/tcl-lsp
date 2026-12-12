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

//! Guardrails shared by estate apply, compensation and retirement.

mod fence;

pub use fence::{CooperativeFence, FenceError};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tcl_bigip::value::{ObjectMutation, ObjectTransition};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Monitor,
    Pool,
    Rule,
    Virtual,
    Profile,
    FirewallPolicy,
    WafPolicy,
    DnsServerVirtual,
    DnsPool,
    WideIp,
}

/// A native object ID within one configuration authority, distinct from a device ID.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct ObjectId {
    pub authority: String,
    pub partition: String,
    pub kind: Kind,
    pub name: String,
}

impl ObjectId {
    pub(crate) fn qualified_in_partition(&self) -> bool {
        self.name
            .strip_prefix('/')
            .and_then(|path| path.split_once('/'))
            .is_some_and(|(partition, name)| {
                partition == self.partition
                    && name
                        .split('/')
                        .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
            })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Observation {
    /// Absence independently verified by the authority's supported mechanism.
    Absent,
    /// Absence with an authoritative lifecycle revision that advances on
    /// recreation and deletion. An inventory timestamp is only freshness.
    VersionedAbsent {
        revision: String,
    },
    Present {
        revision: String,
        owner: Option<String>,
        value: Value,
        restorable: bool,
    },
    Unknown,
}

impl Observation {
    #[must_use]
    pub fn is_absent(&self) -> bool {
        matches!(self, Self::Absent | Self::VersionedAbsent { .. })
    }

    pub(crate) fn matches(&self, desired: &Value) -> bool {
        matches!(self, Self::Present { value, .. } if value == desired)
    }

    pub(crate) fn owned_by(&self, owner: &str) -> bool {
        matches!(self, Self::Present { owner: Some(actual), .. } if actual == owner)
    }

    pub(crate) fn usable(&self) -> bool {
        match self {
            Self::Present { revision, .. } | Self::VersionedAbsent { revision } => {
                !revision.trim().is_empty()
            }
            Self::Absent => true,
            Self::Unknown => false,
        }
    }

    pub(crate) fn reversible(&self, owner: &str) -> bool {
        self.usable()
            && match self {
                Self::Absent | Self::VersionedAbsent { .. } => true,
                Self::Present { restorable, .. } => *restorable && self.owned_by(owner),
                Self::Unknown => false,
            }
    }

    pub(crate) fn same_object(&self, other: &Self) -> bool {
        match (self, other) {
            (left, right) if left.is_absent() && right.is_absent() => true,
            (
                Self::Present { value, owner, .. },
                Self::Present {
                    value: other_value,
                    owner: other_owner,
                    ..
                },
            ) => value == other_value && owner == other_owner,
            _ => false,
        }
    }
}

/// A checked write carries the exact observation on which the operation depends.
#[derive(Clone, Copy, Debug)]
pub struct CheckedChange<'a> {
    pub object: &'a ObjectId,
    pub expected: &'a Observation,
    pub owner: &'a str,
    pub change: Change<'a>,
}

impl CheckedChange<'_> {
    /// Resolve the forward operation and its inverse from the observed state.
    /// The adapter must still qualify both operations and the before-image.
    /// Unknown state and deletion of an absent object yield no transition.
    #[must_use]
    pub fn operations(&self) -> Option<ObjectTransition<&Value>> {
        use ObjectMutation::{Create, Delete, Update};

        let current = match self.expected {
            Observation::Present { value, .. } => Some(value),
            Observation::Absent | Observation::VersionedAbsent { .. } => None,
            Observation::Unknown => return None,
        };
        let desired = match self.change {
            Change::Ensure(value) | Change::Restore(Observation::Present { value, .. }) => {
                Some(value)
            }
            Change::Restore(Observation::Unknown) => return None,
            Change::Restore(_) | Change::Delete => None,
        };
        let (forward, inverse) = match (current, desired) {
            (None, Some(after)) => (Create(after), Delete),
            (Some(before), None) => (Delete, Create(before)),
            (Some(before), Some(after)) => (Update(after), Update(before)),
            (None, None) => return None,
        };
        Some(ObjectTransition { forward, inverse })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Change<'a> {
    Ensure(&'a Value),
    Restore(&'a Observation),
    Delete,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WriteResult {
    Applied,
    Refused(String),
    Uncertain(String),
}
