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

//! The option descriptors and release-filtered operation tables of `TclOO`
//! introspection, read from the installed registry. The argv layouts are
//! [`tcl_native_model::native_tcloo_info`].

pub use tcl_native_model::native_tcloo_info::*;

use crate::prelude::{ArgValue, OptionValue};
use tcl_dialect::TclVersion;

use crate::hover::OptionSpec;

/// The option descriptors shared by the property getter and command rows.
pub const INFO_PROPERTIES_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: INFO_PROPERTIES_NAMES[0],
        detail: "Include inherited properties.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: INFO_PROPERTIES_NAMES[1],
        detail: "List readable properties (the default).",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: INFO_PROPERTIES_NAMES[2],
        detail: "List writable properties.",
        ..OptionSpec::DEFAULT
    },
];

const SCOPE_VALUES: [ArgValue; 3] = [
    ArgValue {
        value: METHOD_INFO_SCOPES[0],
        detail: "Only true-private local methods.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: METHOD_INFO_SCOPES[1],
        detail: "Only exported local methods.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: METHOD_INFO_SCOPES[2],
        detail: "Only ordinary unexported local methods.",
        ..ArgValue::DEFAULT
    },
];

/// The same release-filtered catalogue used by the native option table.
pub const METHOD_INFO_OPTIONS: [OptionSpec; 4] = [
    OptionSpec {
        name: METHOD_INFO_MODERN_NAMES[0],
        detail: "Include inherited methods unless an explicit scope is selected.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: METHOD_INFO_MODERN_NAMES[1],
        detail: "Select the native direct-instance private method flag.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: METHOD_INFO_MODERN_NAMES[2],
        detail: "Include unexported methods; this does not expose true-private methods.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: METHOD_INFO_MODERN_NAMES[3],
        value: OptionValue::enumerated(&SCOPE_VALUES, true, "scope"),
        detail: "Select exactly one local method visibility class.",
        surface: Some(tcl_dialect::model::SpecSurface::TCL90_PLUS),
        ..OptionSpec::DEFAULT
    },
];
const fn parent_name(kind: InfoOoEnsembleKind) -> &'static str {
    match kind {
        InfoOoEnsembleKind::Object => "object",
        InfoOoEnsembleKind::Class => "class",
    }
}

/// The `info object isa` categories (`InfoObjectIsACmd`, tclOOInfo.c, the same
/// table on 8.6.18 and 9.0.4) with whether each takes a class-name word.
pub const INFO_OBJECT_ISA_CATEGORIES: &[(&str, bool)] = &[
    ("class", false),
    ("metaclass", false),
    ("mixin", true),
    ("object", false),
    ("typeof", true),
];

/// Which ensemble `info WORD` runs, when it is one of the two about `TclOO`.
#[must_use]
pub fn info_oo_ensemble(command: &crate::CommandSpec, word: &str) -> Option<InfoOoEnsembleKind> {
    if command.name != "info" {
        return None;
    }
    let row = command.resolve_subcommand(word)?;
    [InfoOoEnsembleKind::Object, InfoOoEnsembleKind::Class]
        .into_iter()
        .find(|kind| parent_name(*kind) == row.name)
}

/// Whether the word after `info ENSEMBLE SUBCOMMAND` is one of
/// [`INFO_OBJECT_ISA_CATEGORIES`].
#[must_use]
pub fn takes_object_category(
    command: &crate::CommandSpec,
    ensemble: &str,
    subcommand: &str,
) -> bool {
    subcommand == "isa" && info_oo_ensemble(command, ensemble) == Some(InfoOoEnsembleKind::Object)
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
        return InfoOoSubcommands::from_names(Vec::new());
    };
    InfoOoSubcommands::from_names(
        parent
            .available_sub_subcommands(dialect, None)
            .into_iter()
            .map(|subcommand| subcommand.name)
            .collect(),
    )
}
