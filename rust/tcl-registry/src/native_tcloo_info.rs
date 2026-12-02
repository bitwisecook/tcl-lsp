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

//! Selected `TclOO` introspection argv layouts, independent of target lookup.
//!
//! These pure recipes create no object, method, variable, Index cache or
//! registration receipt. Original getters remain the runtime adapter's job.

mod methods;
pub use methods::{
    METHOD_INFO_OPTIONS, NativeTclooMethodInfoProtocol, NativeTclooMethodInfoSelection,
};

use tcl_cmd_core::error::CmdError;
use tcl_dialect::{TclVersion, model::Family};
use tcl_native_model::InvocationDialect;
use tcl_syntax::native_string::NativeStringProtocol;

/// Which `TclOO` second-level `info` ensemble is being dispatched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoOoEnsembleKind {
    /// `info object subcommand ...`
    Object,
    /// `info class subcommand ...`
    Class,
}

/// C8.6/C9 declared-variable introspection before target lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeTclooVariableInfoProtocol {
    version: TclVersion,
}

impl NativeTclooVariableInfoProtocol {
    /// Select an independently identified C release that provides `TclOO`.
    #[must_use]
    pub fn select(dialect: InvocationDialect) -> Option<Self> {
        let version = dialect.tcl_version?;
        (dialect.family() == Some(Family::Tcl) && version >= TclVersion::V8_6)
            .then_some(Self { version })
    }

    /// Validate post-member argc before reading the optional flag or target.
    #[must_use]
    pub const fn accepts_count(self, count: usize) -> bool {
        count == 1 || (count == 2 && matches!(self.version, TclVersion::V9_0 | TclVersion::V9_1))
    }

    /// The native wrong-arity suffix for the selected ensemble member.
    #[must_use]
    pub const fn usage(self, kind: InfoOoEnsembleKind) -> &'static str {
        match (kind, self.version) {
            (InfoOoEnsembleKind::Object, TclVersion::V9_0 | TclVersion::V9_1) => {
                "info object variables objName ?-private?"
            }
            (InfoOoEnsembleKind::Class, TclVersion::V9_0 | TclVersion::V9_1) => {
                "info class variables className ?-private?"
            }
            (InfoOoEnsembleKind::Object, _) => "info object variables objName",
            (InfoOoEnsembleKind::Class, _) => "info class variables className",
        }
    }

    /// C9 uses exact strcmp, independently of any Index abbreviation/cache.
    /// The original object is already read; only its `CString` view is compared
    /// and used by the native printf diagnostic. Call after `accepts_count`.
    ///
    /// # Errors
    /// The native OO `BAD_ARG` diagnostic for any other option.
    pub fn private_option(self, original: &[u8]) -> Result<bool, CmdError> {
        if self.version < TclVersion::V9_0 {
            return Err(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "TclOO private variable option",
            )
            .into());
        }
        let option = tcl_core_types::c_string_extent(original);
        if option == b"-private" {
            return Ok(true);
        }
        let mut message = b"option \"".to_vec();
        message.extend_from_slice(option);
        message.extend_from_slice(b"\" is not exactly \"-private\"");
        Err(
            CmdError::with_error_code_bytes(message, b"TCL OO BAD_ARG".to_vec())
                .with_native_string_result(NativeStringProtocol::C(self.version)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_info_flags_keep_exact_cstring_and_release_arity_separate() {
        // Source proof: naming.tcloo.variable-info-option-order
        // docs/design/analysis/name-resolution-proofs/variable-info-option-order.md
        for version in TclVersion::ALL {
            let selected =
                NativeTclooVariableInfoProtocol::select(InvocationDialect::for_version(version));
            assert_eq!(selected.is_some(), version >= TclVersion::V8_6);
            let Some(selected) = selected else {
                continue;
            };
            assert!(selected.accepts_count(1));
            assert_eq!(selected.accepts_count(2), version >= TclVersion::V9_0);
            assert!(!selected.accepts_count(0));
            assert!(!selected.accepts_count(3));
            if version >= TclVersion::V9_0 {
                assert!(selected.private_option(b"-private\0\xff").unwrap());
                for option in [b"-priv".as_slice(), b"-private\xc0\x80", b"-private\xff"] {
                    assert!(selected.private_option(option).is_err());
                }
                let error = selected.private_option(b"-bad\xff\0TAIL").unwrap_err();
                assert_eq!(
                    error.message_bytes(),
                    b"option \"-bad\xff\" is not exactly \"-private\""
                );
            }
        }
        let jim = InvocationDialect::of_profile(
            crate::model::ingress::resolve_environment("jim").unit_profile(),
        );
        assert!(NativeTclooVariableInfoProtocol::select(jim).is_none());
    }
}

use crate::hover::OptionSpec;

/// The option descriptors shared by the property getter and command rows.
pub const INFO_PROPERTIES_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-all",
        detail: "Include inherited properties.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-readable",
        detail: "List readable properties (the default).",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-writable",
        detail: "List writable properties.",
        ..OptionSpec::DEFAULT
    },
];

/// One option accepted by Tcl 9.0's `info object properties` and
/// `info class properties` operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoOoPropertiesOption {
    /// Include inherited properties.
    All,
    /// Select readable properties.
    Readable,
    /// Select writable properties.
    Writable,
}

static INFO_PROPERTIES_NAMES: [&str; 3] = [
    INFO_PROPERTIES_OPTIONS[0].name,
    INFO_PROPERTIES_OPTIONS[1].name,
    INFO_PROPERTIES_OPTIONS[2].name,
];

fn info_properties_option_at(index: usize) -> InfoOoPropertiesOption {
    match index {
        0 => InfoOoPropertiesOption::All,
        1 => InfoOoPropertiesOption::Readable,
        2 => InfoOoPropertiesOption::Writable,
        _ => unreachable!("the registry declares exactly three info properties options"),
    }
}

/// Resolve an executable option through its original object and the static
/// Registry table. The adapter independently selects native index/cache and
/// failure-publication protocols; the returned option supplies no OO target.
///
/// # Errors
/// An original getter/index capability refusal or the native option failure.
pub fn resolve_info_oo_properties_option_original<O: tcl_syntax::value::ValueOps>(
    ops: &mut O,
    original: &O::Value,
) -> Result<InfoOoPropertiesOption, tcl_cmd_core::error::CmdError> {
    let table = tcl_cmd_core::prefix::OptionTable::abbreviating("option", &INFO_PROPERTIES_NAMES);
    Ok(info_properties_option_at(
        table.index_of_original(ops, original)?,
    ))
}

/// Resolve an `info ... properties` option through the option rows attached
/// to the registry's `properties` operation.
///
/// # Errors
/// Tcl's byte-exact bad/ambiguous option message.
pub fn resolve_info_oo_properties_option(word: &[u8]) -> Result<InfoOoPropertiesOption, Vec<u8>> {
    let table = tcl_cmd_core::prefix::OptionTable::abbreviating("option", &INFO_PROPERTIES_NAMES);
    Ok(info_properties_option_at(table.index_of(word)?))
}

const fn parent_name(kind: InfoOoEnsembleKind) -> &'static str {
    match kind {
        InfoOoEnsembleKind::Object => "object",
        InfoOoEnsembleKind::Class => "class",
    }
}

/// The registry-derived, release-filtered operation table for one `TclOO`
/// `info` ensemble.
///
/// The registry owns which operations exist; `tcl-cmd-core::ensemble` owns
/// exact/unique-prefix resolution and the ensemble-specific `, or` rendering.
/// Runtime consumers therefore receive one ready-to-dispatch table and never
/// copy either the operation names or the miss-message list.
#[derive(Debug, Clone)]
pub struct InfoOoSubcommands {
    names: Vec<&'static str>,
}

impl InfoOoSubcommands {
    /// Canonical operation names in Tcl's listing order.
    #[must_use]
    pub fn names(&self) -> &[&'static str] {
        &self.names
    }

    /// Resolve an exact name or unique prefix, returning the canonical name.
    ///
    /// # Errors
    /// The Tcl ensemble miss message, including the release-filtered choices.
    pub fn resolve(&self, word: &[u8]) -> Result<&'static str, Vec<u8>> {
        tcl_cmd_core::ensemble::resolve_subcommand(&self.names, word, true)
            .map(|index| self.names[index])
            .ok_or_else(|| {
                tcl_cmd_core::ensemble::unknown_subcommand_message(&self.names, word, true, b"")
            })
    }
}

/// Build the authoritative operation table for `info object` or `info class`
/// at `version`.
///
/// This projects the same [`SubSubCommand`] rows used by diagnostics,
/// completion, and hover. In particular, Tcl 9.0's `creationid`,
/// `definitionnamespace`, and `properties` rows disappear on an 8.6 target
/// before prefix uniqueness or error rendering is decided.
#[must_use]
pub fn info_oo_subcommands(kind: InfoOoEnsembleKind, version: TclVersion) -> InfoOoSubcommands {
    let dialect = Some(
        crate::model::static_document_context_for(version.dialect_profile_name()).authoring_query(),
    );
    let parent = crate::try_installed()
        .and_then(|set| set.surface("tcl"))
        .into_iter()
        .flat_map(crate::Surface::specs)
        .filter(|spec| spec.name == "info")
        .find_map(|spec| {
            spec.subcommands
                .iter()
                .find(|sub| sub.name == parent_name(kind))
        });
    let Some(parent) = parent else {
        return InfoOoSubcommands { names: Vec::new() };
    };
    InfoOoSubcommands {
        names: parent
            .available_sub_subcommands(dialect, None)
            .into_iter()
            .map(|subcommand| subcommand.name)
            .collect(),
    }
}
