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

//! Literal validators for the Tcl channel command descriptors.

use super::{CHANNEL_OPTIONS, CONFIGURE_OPTIONS, ChannelKind};
use tcl_dialect::TclVersion;
use tcl_registry::InvocationArguments;
use tcl_registry::channel_options::ChannelValueValidation;
use tcl_registry::literal_validation::{
    LiteralArgumentIssue, LiteralArgumentIssueReason, LiteralArgumentValidation,
    LiteralValidationDecline,
};

fn read_list(
    value: &str,
    version: Option<TclVersion>,
) -> Result<Option<Vec<String>>, tcl_syntax::list::ListError> {
    tcl_registry::channel_options::read_channel_list(value, version)
}

fn issue(index: usize, subject: &'static str, reason: &'static str) -> LiteralArgumentValidation {
    LiteralArgumentValidation::Invalid(LiteralArgumentIssue {
        argument_index: index,
        subject,
        reason: LiteralArgumentIssueReason::InvalidValue(reason),
        allowed_values: &[],
        replacement_value: None,
    })
}

fn validate_configuration(
    arguments: InvocationArguments<'_>,
    first_option: usize,
) -> LiteralArgumentValidation {
    let Some(count) = arguments.exact_argv_len() else {
        return LiteralArgumentValidation::Abstain(LiteralValidationDecline::IncompleteInvocation);
    };
    if count == first_option || count == first_option + 1 {
        return LiteralArgumentValidation::Valid;
    }
    if count < first_option || !(count - first_option).is_multiple_of(2) {
        return LiteralArgumentValidation::Abstain(LiteralValidationDecline::IncompleteInvocation);
    }
    let version = arguments.dialect().and_then(|dialect| dialect.tcl_version);
    let mut unknown = false;
    for index in (first_option..count).step_by(2) {
        let Some(name) = arguments.literal_at(index) else {
            return LiteralArgumentValidation::Abstain(
                LiteralValidationDecline::NonLiteralArgument,
            );
        };
        let Some(option) = tcl_registry::spec::resolve_option_prefix(CONFIGURE_OPTIONS, name)
        else {
            return LiteralArgumentValidation::Abstain(
                LiteralValidationDecline::InvalidDiscriminator,
            );
        };
        let row = CHANNEL_OPTIONS
            .iter()
            .find(|row| row.option.name == option.name)
            .expect("selected channel option belongs to its authored table");
        // An unavailable option is owned by the availability diagnostic.
        if let Some(version) = version {
            let query = tcl_dialect::model::SurfaceQuery::core(
                tcl_dialect::model::Family::Tcl,
                version.version_string(),
            );
            if !row
                .option
                .supports_dialect(Some(query), Some(tcl_dialect::model::SpecSurface::ALL_TCL))
            {
                return LiteralArgumentValidation::Abstain(
                    LiteralValidationDecline::InvalidDiscriminator,
                );
            }
        }
        if !row.kinds.contains(&ChannelKind::Generic) {
            // A reflected driver may supply a custom setter with this spelling.
            unknown = true;
            continue;
        }
        let Some(value) = arguments.literal_at(index + 1) else {
            unknown = true;
            continue;
        };
        match row.grammar.validate(value, version) {
            ChannelValueValidation::Valid => {}
            ChannelValueValidation::Unknown => unknown = true,
            ChannelValueValidation::Invalid(reason) => {
                return issue(index + 1, "channel option value", reason);
            }
        }
    }
    if unknown {
        LiteralArgumentValidation::Abstain(LiteralValidationDecline::NonLiteralArgument)
    } else {
        LiteralArgumentValidation::Valid
    }
}

/// Validate the standalone channel configuration spelling.
#[must_use]
pub fn validate_fconfigure_configuration(
    arguments: InvocationArguments<'_>,
) -> LiteralArgumentValidation {
    validate_configuration(arguments, 1)
}

/// Validate the ensemble spelling, retaining the selecting word's offset.
#[must_use]
pub fn validate_chan_configuration(
    arguments: InvocationArguments<'_>,
) -> LiteralArgumentValidation {
    validate_configuration(arguments, 2)
}

fn validate_modes(
    arguments: InvocationArguments<'_>,
    index: usize,
    empty_since: Option<TclVersion>,
) -> LiteralArgumentValidation {
    if arguments.exact_argv_len() != Some(3) {
        return LiteralArgumentValidation::Abstain(LiteralValidationDecline::IncompleteInvocation);
    }
    let Some(value) = arguments.literal_at(index) else {
        return LiteralArgumentValidation::Abstain(LiteralValidationDecline::NonLiteralArgument);
    };
    let version = arguments.dialect().and_then(|dialect| dialect.tcl_version);
    let modes = match read_list(value, version) {
        Ok(Some(modes)) => modes,
        Ok(None) => {
            return LiteralArgumentValidation::Abstain(LiteralValidationDecline::UnselectedGrammar);
        }
        Err(_) => {
            return issue(
                index,
                "channel mode list",
                "expected a well-formed Tcl list",
            );
        }
    };
    if modes.is_empty() {
        if version == Some(TclVersion::V8_4) {
            return LiteralArgumentValidation::Abstain(
                LiteralValidationDecline::InvalidDiscriminator,
            );
        }
        if let Some(since) = empty_since {
            let Some(version) = version else {
                return LiteralArgumentValidation::Abstain(
                    LiteralValidationDecline::UnselectedGrammar,
                );
            };
            if version >= since {
                return LiteralArgumentValidation::Valid;
            }
        }
        return issue(
            index,
            "channel mode list",
            "expected at least one channel mode",
        );
    }
    let invalid: Vec<_> = modes
        .into_iter()
        .filter(|mode| {
            mode.is_empty()
                || ["read", "write"]
                    .iter()
                    .filter(|word| word.starts_with(mode))
                    .count()
                    != 1
        })
        .collect();
    if invalid.is_empty() {
        LiteralArgumentValidation::Valid
    } else {
        LiteralArgumentValidation::Invalid(LiteralArgumentIssue {
            argument_index: index,
            subject: "channel mode list",
            reason: LiteralArgumentIssueReason::InvalidMembers(invalid),
            allowed_values: &["read", "write"],
            replacement_value: None,
        })
    }
}

/// `chan create` permits unique read/write prefixes and, since Tcl 8.6, empty lists.
#[must_use]
pub fn validate_create_modes(arguments: InvocationArguments<'_>) -> LiteralArgumentValidation {
    validate_modes(arguments, 1, Some(TclVersion::V8_6))
}

/// `chan postevent` requires a nonempty reflected-channel event-mask list.
#[must_use]
pub fn validate_postevent_modes(arguments: InvocationArguments<'_>) -> LiteralArgumentValidation {
    validate_modes(arguments, 2, None)
}
