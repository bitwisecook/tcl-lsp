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

//! Conditional source option relationships, independent of channel state.

use crate::{AuthoredSourceOptionBoundary, AuthoredSourceOptionScan};

/// Closed descriptor vocabulary for existing channel-configuration advice.
/// Declaring it supplies no channel, handler acceptance or runtime value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelConfigurationSpec {
    /// Compare original encoding and translation values in a closed option run.
    EncodingTranslation,
}

impl ChannelConfigurationSpec {
    /// Complete `SpecTcl` and Studio authoring vocabulary.
    pub const ALL: &'static [Self] = &[Self::EncodingTranslation];

    pub(crate) fn project(
        self,
        scan: AuthoredSourceOptionScan<'_>,
    ) -> Option<AuthoredSourceChannelConfiguration> {
        if scan.boundary != AuthoredSourceOptionBoundary::End {
            return None;
        }
        let mut encoding = None;
        let mut translation = None;
        for option in scan.options {
            if !option.available {
                return None;
            }
            let values = option.values?;
            if values.len() != 1 {
                return None;
            }
            match self {
                Self::EncodingTranslation => match option.option.name {
                    "-encoding" => encoding = Some(values.start),
                    "-translation" => translation = Some(values.start),
                    _ => {}
                },
            }
        }
        Some(AuthoredSourceChannelConfiguration {
            encoding: encoding?,
            translation: translation?,
            binary_value: "binary",
        })
    }
}

/// Final original source values selected by one admitted option topology.
/// Effective ordinals retain captures; runtime configuration stays unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthoredSourceChannelConfiguration {
    /// Effective post-head encoding-value ordinal.
    pub encoding: usize,
    /// Effective post-head translation-value ordinal.
    pub translation: usize,
    /// Descriptor-owned value spelling used by the existing source advice.
    pub binary_value: &'static str,
}
