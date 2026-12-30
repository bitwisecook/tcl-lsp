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
    METHOD_INFO_LEGACY_NAMES, METHOD_INFO_MODERN_NAMES, METHOD_INFO_SCOPES,
    NativeTclooMethodInfoProtocol, NativeTclooMethodInfoSelection,
};

use crate::InvocationDialect;
use tcl_cmd_core::error::CmdError;
use tcl_dialect::{TclVersion, model::Family};
use tcl_syntax::native_string::NativeStringProtocol;

/// Which `TclOO` second-level `info` ensemble is being dispatched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoOoEnsembleKind {
    /// `info object subcommand ...`
    Object,
    /// `info class subcommand ...`
    Class,
}

/// The usage of `info object|class subcommand` when `count` operands are wrong
/// for it. Members that read their operands in steps answer for themselves:
/// `isa`, `methods` and `variables`.
#[must_use]
pub fn info_oo_arity_error(
    kind: InfoOoEnsembleKind,
    subcommand: &str,
    count: usize,
) -> Option<&'static str> {
    use InfoOoEnsembleKind::{Class, Object};
    let (accepted, usage) = match (kind, subcommand) {
        (Class, "call") => (2..=2, "info class call className methodName"),
        (Class, "constructor") => (1..=1, "info class constructor className"),
        (Class, "definition") => (2..=2, "info class definition className methodName"),
        (Class, "definitionnamespace") => {
            (1..=2, "info class definitionnamespace className ?kind?")
        }
        (Class, "destructor") => (1..=1, "info class destructor className"),
        (Class, "filters") => (1..=1, "info class filters className"),
        (Class, "forward") => (2..=2, "info class forward className methodName"),
        (Class, "instances") => (1..=2, "info class instances className ?pattern?"),
        (Class, "methodtype") => (2..=2, "info class methodtype className methodName"),
        (Class, "mixins") => (1..=1, "info class mixins className"),
        (Class, "properties") => (
            1..=usize::MAX,
            "info class properties className ?options...?",
        ),
        (Class, "subclasses") => (1..=2, "info class subclasses className ?pattern?"),
        (Class, "superclasses") => (1..=1, "info class superclasses className"),
        (Object, "call") => (2..=2, "info object call objName methodName"),
        (Object, "class") => (1..=2, "info object class objName ?className?"),
        (Object, "creationid") => (1..=1, "info object creationid objName"),
        (Object, "definition") => (2..=2, "info object definition objName methodName"),
        (Object, "filters") => (1..=1, "info object filters objName"),
        (Object, "forward") => (2..=2, "info object forward objName methodName"),
        (Object, "methodtype") => (2..=2, "info object methodtype objName methodName"),
        (Object, "mixins") => (1..=1, "info object mixins objName"),
        (Object, "namespace") => (1..=1, "info object namespace objName"),
        (Object, "properties") => (
            1..=usize::MAX,
            "info object properties objName ?options...?",
        ),
        (Object, "vars") => (1..=2, "info object vars objName ?pattern?"),
        _ => return None,
    };
    (!accepted.contains(&count)).then_some(usage)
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

/// The `info ... properties` option names, in the native table's order.
pub const INFO_PROPERTIES_NAMES: [&str; 3] = ["-all", "-readable", "-writable"];

fn info_properties_option_at(index: usize) -> InfoOoPropertiesOption {
    match index {
        0 => InfoOoPropertiesOption::All,
        1 => InfoOoPropertiesOption::Readable,
        2 => InfoOoPropertiesOption::Writable,
        _ => unreachable!("the registry declares exactly three info properties options"),
    }
}

/// Resolve an executable option through its original object and the static
/// native table. The adapter independently selects native index/cache and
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
    /// A table of canonical operation names in Tcl's listing order.
    #[must_use]
    pub fn from_names(names: Vec<&'static str>) -> Self {
        Self { names }
    }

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
            crate::test_profiles::resolve_environment("jim").unit_profile(),
        );
        assert!(NativeTclooVariableInfoProtocol::select(jim).is_none());
    }
}
