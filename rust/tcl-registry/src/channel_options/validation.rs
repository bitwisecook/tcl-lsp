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

//! Source-aware projections of the channel value grammars.

use super::ChannelValueGrammar;
use tcl_dialect::TclVersion;

/// A value grammar's answer, independent of channel existence or handler entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelValueValidation {
    /// The value is in the declared grammar.
    Valid,
    /// The value violates a release-independent or selected-release grammar.
    Invalid(&'static str),
    /// Release, channel direction or external catalogue information is missing.
    Unknown,
}

impl ChannelValueGrammar {
    /// Check a Tcl value under an explicitly selected release. Custom encoding
    /// names remain unknown because an encoding search path may supply them.
    #[must_use]
    pub fn validate(self, value: &str, version: Option<TclVersion>) -> ChannelValueValidation {
        use ChannelValueValidation::{Invalid, Unknown, Valid};
        match self {
            Self::DriverValue => Unknown,
            Self::Boolean => {
                if tcl_syntax::boolean::parse_boolean_strict(value).is_some() {
                    Valid
                } else {
                    Invalid("expected a strict Tcl boolean")
                }
            }
            Self::Integer => {
                let Some(version) = version else {
                    return Unknown;
                };
                let number =
                    tcl_syntax::number::Numbers::Target(version.number_syntax()).parse_wide(value);
                if number.is_some() {
                    Valid
                } else {
                    Invalid("expected a Tcl wide integer")
                }
            }
            Self::Buffering => {
                let values = super::BUFFERING;
                if !value.is_empty()
                    && values.iter().filter(|word| word.starts_with(value)).count() == 1
                {
                    Valid
                } else {
                    Invalid("expected a unique prefix of a declared option value")
                }
            }
            Self::Profile | Self::InputMode | Self::Handshake => {
                let values = match self {
                    Self::Profile => super::PROFILES,
                    Self::InputMode => super::INPUT_MODES,
                    _ => super::HANDSHAKES,
                };
                if values.contains(&value) {
                    Valid
                } else {
                    Invalid("expected a declared option value")
                }
            }
            Self::Translation => validate_translation(value, version),
            Self::EofChar => validate_eofchar(value, version),
            Self::Encoding => {
                let Some(version) = version else {
                    return Unknown;
                };
                if version.removed_encoding_names().contains(&value) {
                    return Invalid(
                        "not an encoding from Tcl 9.0; use `-translation binary` or `-encoding iso8859-1`",
                    );
                }
                if version.release_facts().encodings.contains(&value)
                    || (value == "binary" && version < TclVersion::V9_0)
                {
                    Valid
                } else {
                    Unknown
                }
            }
        }
    }
}

/// Decode a channel option list with the selected Tcl list grammar.
///
/// # Errors
/// Reports a malformed list when the release is known.
pub fn read_channel_list(
    value: &str,
    version: Option<TclVersion>,
) -> Result<Option<Vec<String>>, tcl_syntax::list::ListError> {
    version.map_or_else(
        || Ok(crate::literal_folds::split_list(value)),
        |version| {
            tcl_native_model::InvocationDialect::for_version(version)
                .read_list(value)
                .map(|rows| Some(rows.into_iter().map(std::borrow::Cow::into_owned).collect()))
        },
    )
}

fn validate_translation(value: &str, version: Option<TclVersion>) -> ChannelValueValidation {
    use ChannelValueValidation::{Invalid, Unknown, Valid};
    let elements = match read_channel_list(value, version) {
        Ok(Some(elements)) => elements,
        Ok(None) => return Unknown,
        Err(_) => return Invalid("expected a well-formed translation list"),
    };
    if !(1..=2).contains(&elements.len()) {
        return Invalid("expected one translation mode or an input/output pair");
    }
    if elements.iter().all(|element| {
        ["", "auto", "binary", "cr", "lf", "crlf", "platform"].contains(&element.as_str())
    }) {
        Valid
    } else {
        // Reflected channels may have no I/O direction and ignore both members.
        Unknown
    }
}

fn validate_eofchar(value: &str, version: Option<TclVersion>) -> ChannelValueValidation {
    use ChannelValueValidation::{Invalid, Unknown, Valid};
    let Some(version) = version else {
        return Unknown;
    };
    if version >= TclVersion::V9_0 {
        let bytes = value.as_bytes();
        if bytes.is_empty()
            || (bytes[0].is_ascii() && bytes[0] != 0 && (bytes.len() == 1 || &bytes[1..] == b" {}"))
        {
            Valid
        } else {
            Invalid("expected an empty value or a non-NUL ASCII EOF character")
        }
    } else {
        let elements = match read_channel_list(value, Some(version)) {
            Ok(Some(elements)) => elements,
            Ok(None) => return Unknown,
            Err(_) => return Invalid("expected a well-formed EOF-character list"),
        };
        if elements.len() > 2 {
            return Invalid("expected zero, one or two EOF characters");
        }
        // Tcl 8 uses the first byte of each list member, even if it has more
        // characters. NUL is encoded differently by Tcl and is not ASCII here.
        if elements.iter().all(|element| {
            element
                .as_bytes()
                .first()
                .is_none_or(|byte| byte.is_ascii() && *byte != 0)
        }) {
            Valid
        } else {
            Invalid("expected non-NUL ASCII EOF characters")
        }
    }
}
