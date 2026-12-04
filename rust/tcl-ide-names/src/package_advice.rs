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

//! Package name and version advice retained by IDE consumers.

use tcl_dialect::PackagePrefer;

/// Package advice identity with an explicit source/metadata boundary.
/// Unowned source text cannot manufacture a native database key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PackageRequirementAdviceKey {
    /// Independently retained source operand projected by the package purpose.
    Original(tcl_registry::native_package::NativePackageNameKey),
    /// Explicit ASCII catalogue/dependency metadata, without source authority.
    AuthoredMetadata(String),
    /// Computed or missing source identity, including non-ASCII report labels.
    Unknown,
}

impl PackageRequirementAdviceKey {
    /// Retain the authentic package operand; a missing receipt remains unknown
    /// even when the report happens to contain a readable package name.
    #[must_use]
    pub fn from_source_requirement(
        requirement: &tcl_compiler::signature_scan::types::SignaturePackageRequire,
    ) -> Self {
        Self::from_original_name(requirement.original_name.as_ref())
    }

    /// Transport the shared source package receipt across analyser and
    /// signature metadata. Missing original input remains unknown.
    #[must_use]
    pub fn from_original_name(
        name: Option<&tcl_compiler::signature_scan::original_name::SourcePackageName>,
    ) -> Self {
        name.map_or(Self::Unknown, |name| Self::Original(name.key().clone()))
    }

    /// Explicit unowned catalogue metadata. This supplies no source-name
    /// producer and never converts a Unicode report into native units.
    #[must_use]
    pub fn authored_metadata(name: &str) -> Self {
        if name.is_ascii() && !name.as_bytes().contains(&0) {
            Self::AuthoredMetadata(name.to_owned())
        } else {
            Self::Unknown
        }
    }

    /// Compare a fixed ASCII Registry package fact using its metadata purpose,
    /// without claiming that this fact was a source-produced package operand.
    #[must_use]
    pub fn matches_ascii_metadata(&self, name: &str) -> bool {
        match self {
            Self::Original(key) => key.matches_ascii(name),
            Self::AuthoredMetadata(metadata) => name.is_ascii() && metadata == name,
            Self::Unknown => false,
        }
    }

    /// Retained native package purpose, independently of its reporting label.
    #[must_use]
    pub const fn original(&self) -> Option<&tcl_registry::native_package::NativePackageNameKey> {
        match self {
            Self::Original(key) => Some(key),
            _ => None,
        }
    }
}

/// One package requirement's identity and independent version-selection facts.
/// The caller supplies the preference selected at this requirement's source
/// point; a dependency keeps its own constraints and preference when inherited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRequirementAdvice {
    key: PackageRequirementAdviceKey,
    requirements: Vec<String>,
    exact: bool,
    prefer: PackagePrefer,
}

impl std::hash::Hash for PackageRequirementAdvice {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&self.key, state);
        std::hash::Hash::hash(&self.requirements, state);
        std::hash::Hash::hash(&self.exact, state);
        std::hash::Hash::hash(&matches!(self.prefer, PackagePrefer::Latest), state);
    }
}

impl PackageRequirementAdvice {
    /// Retain a source requirement's authentic name and all alternative version
    /// words. `prefer` is an independently selected caller-point fact.
    #[must_use]
    pub fn from_source_requirement(
        requirement: &tcl_compiler::signature_scan::types::SignaturePackageRequire,
        prefer: PackagePrefer,
    ) -> Self {
        Self::new(
            PackageRequirementAdviceKey::from_source_requirement(requirement),
            requirement.requirements.clone(),
            requirement.exact,
            prefer,
        )
    }

    /// Couple existing name advice with version metadata. This constructor
    /// cannot mint a source name, source point or package execution receipt.
    #[must_use]
    pub fn new(
        key: PackageRequirementAdviceKey,
        requirements: Vec<String>,
        exact: bool,
        prefer: PackagePrefer,
    ) -> Self {
        Self {
            key,
            requirements,
            exact,
            prefer,
        }
    }

    /// Explicit unconstrained catalogue advice, with no source operand grant.
    #[must_use]
    pub fn authored_metadata(name: &str, prefer: PackagePrefer) -> Self {
        Self::new(
            PackageRequirementAdviceKey::authored_metadata(name),
            Vec::new(),
            false,
            prefer,
        )
    }

    /// Take the retained package key without copying its source units.
    #[must_use]
    pub fn into_key(self) -> PackageRequirementAdviceKey {
        self.key
    }

    /// Independently retained package name identity.
    #[must_use]
    pub const fn key(&self) -> &PackageRequirementAdviceKey {
        &self.key
    }
    /// All version alternatives, in the order supplied by this requirement.
    #[must_use]
    pub fn requirements(&self) -> &[String] {
        &self.requirements
    }
    /// Whether the source selected exact version matching.
    #[must_use]
    pub const fn exact(&self) -> bool {
        self.exact
    }
    /// Preference selected at this requirement, without inheriting another
    /// requirement's source timeline or package-name policy.
    #[must_use]
    pub const fn prefer(&self) -> PackagePrefer {
        self.prefer
    }

    /// Discard the name receipt after a policy mismatch while retaining the
    /// independent version constraints.
    #[must_use]
    pub fn without_source_identity(mut self) -> Self {
        self.key = PackageRequirementAdviceKey::Unknown;
        self
    }
}
