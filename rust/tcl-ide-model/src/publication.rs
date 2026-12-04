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

//! Typed host stamps carried by readonly source publications.

/// Session-only host publication payload. This stores and compares an actual
/// host-owned typed stamp; it cannot issue semantic/source authority and is
/// never serialised into editor data. Different host stamp types never match.
#[derive(Debug, Clone)]
pub struct LogicalCallHostPublication(std::sync::Arc<dyn HostPublicationValue>);

trait HostPublicationValue: std::fmt::Debug + Send + Sync {
    fn as_any(&self) -> &dyn std::any::Any;
    fn same_value(&self, other: &dyn HostPublicationValue) -> bool;
}

impl<T: std::fmt::Debug + Eq + Send + Sync + 'static> HostPublicationValue for T {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn same_value(&self, other: &dyn HostPublicationValue) -> bool {
        other
            .as_any()
            .downcast_ref::<T>()
            .is_some_and(|other| self == other)
    }
}

impl LogicalCallHostPublication {
    /// Retain a host-owned stamp independently of the source selection. This
    /// constructor checks no host currency; its actual issuer must do so under
    /// the host's publication lease before issuing or resolving a readonly handle.
    #[must_use]
    pub fn retain<T: std::fmt::Debug + Eq + Send + Sync + 'static>(stamp: T) -> Self {
        Self(std::sync::Arc::new(stamp))
    }
}

impl PartialEq for LogicalCallHostPublication {
    fn eq(&self, other: &Self) -> bool {
        self.0.same_value(other.0.as_ref())
    }
}

impl Eq for LogicalCallHostPublication {}

/// A source view's typed host publication stamp. The host must validate its
/// actual physical parent, path, source and publication leases independently.
/// This equality-only payload grants no semantic or Native authority and is
/// never serialized into editor data.
#[derive(Debug, Clone)]
pub struct OriginalSourceViewPublication(std::sync::Arc<dyn HostPublicationValue>);

impl OriginalSourceViewPublication {
    /// Retain a host-owned stamp without asserting that it is current.
    #[must_use]
    pub fn retain<T: std::fmt::Debug + Eq + Send + Sync + 'static>(stamp: T) -> Self {
        Self(std::sync::Arc::new(stamp))
    }

    /// Borrow the typed stamp so its host can revalidate the retained view.
    #[must_use]
    pub fn host_stamp<T: 'static>(&self) -> Option<&T> {
        self.0.as_ref().as_any().downcast_ref::<T>()
    }
}

impl PartialEq for OriginalSourceViewPublication {
    fn eq(&self, other: &Self) -> bool {
        self.0.same_value(other.0.as_ref())
    }
}

impl Eq for OriginalSourceViewPublication {}
