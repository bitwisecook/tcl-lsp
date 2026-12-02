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

//! Original native scripted libraries, separate from core registration and lookup.

use crate::InvocationDialect;

/// Independently selected library roster at a source-distribution boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeScriptedLibrary {
    /// Original Jim dictionary procedures.
    Dictionary,
    /// Original Jim namespace-ensemble helper and its ensemble constructor.
    NamespaceEnsemble,
    /// Original Jim namespace-aware info helper, independent of core inventory.
    NamespaceInfo,
    /// Original Jim `nshelper.tcl` procedures, independent of primitive registration.
    NamespaceHelpers,
}

impl NativeScriptedLibrary {
    /// Explicit distribution bootstrap roster; each library retains its own binding owners.
    pub const ALL: &'static [Self] = &[
        Self::Dictionary,
        Self::NamespaceHelpers,
        Self::NamespaceInfo,
        Self::NamespaceEnsemble,
    ];
}

/// Audited declaration source; this supplies no live command-binding authority.
#[derive(Debug, Clone, Copy)]
pub struct NativeScriptedProcedure {
    /// Original command spelling, including multiword names.
    pub command: &'static str,
    /// Original formal declaration, including defaults and reference formals.
    pub parameters: &'static str,
    /// Original body bytes with unchanged indentation and boundary newlines.
    pub body: &'static str,
    /// Selected original namespace declaration; this grants no installed execution authority.
    pub namespace_helper: Option<crate::native_jim_lookup::NativeJimNamespaceHelper>,
}

const JIM_NAMESPACE_INFO: &[NativeScriptedProcedure] = &[NativeScriptedProcedure {
    command: "namespace info",
    parameters: "cmd {pattern *}",
    body: crate::native_jim_lookup::JIM_NAMESPACE_INFO_BODY,
    namespace_helper: None,
}];

const JIM_NAMESPACE_ENSEMBLE: &[NativeScriptedProcedure] = &[
    NativeScriptedProcedure {
        command: "ensemble",
        parameters: "command args",
        body: include_str!("native_scripts/jim_ensemble.tcl"),
        namespace_helper: None,
    },
    NativeScriptedProcedure {
        command: "namespace ensemble",
        parameters: "subcommand args",
        body: crate::native_jim_lookup::JIM_NAMESPACE_ENSEMBLE_BODY,
        namespace_helper: None,
    },
];

/// Select original source for explicit library bootstrap. Core construction
/// remains independent; an invocation must resolve the current binding.
pub fn procedures(
    dialect: InvocationDialect,
    library: NativeScriptedLibrary,
) -> impl Iterator<Item = NativeScriptedProcedure> {
    let dictionary = if library == NativeScriptedLibrary::Dictionary {
        stock_scripted_wrappers(dialect)
    } else {
        &[]
    };
    let namespace = if library == NativeScriptedLibrary::NamespaceEnsemble
        && dialect
            .native_name_protocol()
            .is_some_and(tcl_syntax::naming::NativeNameProtocol::is_jim084)
    {
        JIM_NAMESPACE_ENSEMBLE
    } else {
        &[]
    };
    let namespace_info = if matches!(
        library,
        NativeScriptedLibrary::NamespaceInfo | NativeScriptedLibrary::NamespaceEnsemble
    ) && dialect
        .native_name_protocol()
        .is_some_and(tcl_syntax::naming::NativeNameProtocol::is_jim084)
    {
        JIM_NAMESPACE_INFO
    } else {
        &[]
    };
    dictionary
        .iter()
        .map(|procedure| NativeScriptedProcedure {
            command: procedure.command,
            parameters: procedure.parameters,
            body: procedure.body,
            namespace_helper: None,
        })
        .chain(namespace_info.iter().copied())
        .chain(namespace.iter().copied())
        .chain(
            crate::native_jim_lookup::NativeJimNamespaceHelperKind::ALL
                .into_iter()
                .filter(move |_| library == NativeScriptedLibrary::NamespaceHelpers)
                .filter_map(move |kind| dialect.native_jim_namespace_helper(kind))
                .map(|helper| NativeScriptedProcedure {
                    command: helper.name(),
                    parameters: helper.parameters(),
                    body: helper.static_extension_source().body(),
                    namespace_helper: Some(helper),
                }),
        )
}

impl InvocationDialect {
    /// Jim's namespace extension forms a literal helper name from the original
    /// selector's native C-string extent. It does not substitute the canonical
    /// table entry or grant a C ensemble-configuration protocol.
    #[must_use]
    pub fn native_namespace_scripted_helper(self, selector: &[u8]) -> Option<Vec<u8>> {
        let protocol = self.native_name_protocol()?;
        if !protocol.is_jim084() {
            return None;
        }
        let projection = protocol.namespace_subcommand_input(selector);
        let mut command = b"namespace ".to_vec();
        command.extend_from_slice(projection.selected());
        Some(command)
    }
}

/// Audited stock scripted implementation installed by the selected native distribution.
/// Command lookup remains mutable after bootstrap; consumers must not replace
/// calls to this procedure with a primitive based on its public name.
#[derive(Debug, Clone, Copy)]
pub struct ScriptedDictionaryWrapper {
    /// Tcl command name, including spaces when the distribution uses a multiword command.
    pub command: &'static str,
    /// Core dictionary selector whose native worker delegates to this procedure.
    pub subcommand: &'static str,
    /// Native formal parameter declaration.
    pub parameters: &'static str,
    /// Exact audited implementation script.
    pub body: &'static str,
    minimum_arguments: usize,
    maximum_arguments: Option<usize>,
    usage: &'static str,
}

/// Jim's scripted `dict update` wrapper.
pub const JIM_DICT_UPDATE: ScriptedDictionaryWrapper = ScriptedDictionaryWrapper {
    command: "dict update",
    subcommand: "update",
    parameters: "&varName args script",
    body: include_str!("native_scripts/jim_dict_update.tcl"),
    minimum_arguments: 2,
    maximum_arguments: None,
    usage: "varName ?arg ...? script",
};

const JIM_REPLACE: ScriptedDictionaryWrapper = ScriptedDictionaryWrapper {
    command: "dict replace",
    subcommand: "replace",
    parameters: "dictionary {args {key value}}",
    body: include_str!("native_scripts/jim_dict_replace.tcl"),
    minimum_arguments: 1,
    maximum_arguments: None,
    usage: "dictionary ?key value ...?",
};

const JIM_LAPPEND: ScriptedDictionaryWrapper = ScriptedDictionaryWrapper {
    command: "dict lappend",
    subcommand: "lappend",
    parameters: "varName key {args value}",
    body: include_str!("native_scripts/jim_dict_lappend.tcl"),
    minimum_arguments: 2,
    maximum_arguments: None,
    usage: "varName key ?value ...?",
};

const JIM_APPEND: ScriptedDictionaryWrapper = ScriptedDictionaryWrapper {
    command: "dict append",
    subcommand: "append",
    parameters: "varName key {args value}",
    body: include_str!("native_scripts/jim_dict_append.tcl"),
    minimum_arguments: 2,
    maximum_arguments: None,
    usage: "varName key ?value ...?",
};

const JIM_INCR: ScriptedDictionaryWrapper = ScriptedDictionaryWrapper {
    command: "dict incr",
    subcommand: "incr",
    parameters: "varName key {increment 1}",
    body: include_str!("native_scripts/jim_dict_incr.tcl"),
    minimum_arguments: 2,
    maximum_arguments: Some(3),
    usage: "varName key ?increment?",
};

const JIM_REMOVE: ScriptedDictionaryWrapper = ScriptedDictionaryWrapper {
    command: "dict remove",
    subcommand: "remove",
    parameters: "dictionary {args key}",
    body: include_str!("native_scripts/jim_dict_remove.tcl"),
    minimum_arguments: 1,
    maximum_arguments: None,
    usage: "dictionary ?key ...?",
};

const JIM_FOR: ScriptedDictionaryWrapper = ScriptedDictionaryWrapper {
    command: "dict for",
    subcommand: "for",
    parameters: "vars dictionary script",
    body: include_str!("native_scripts/jim_dict_for.tcl"),
    minimum_arguments: 3,
    maximum_arguments: Some(3),
    usage: "vars dictionary script",
};

/// Wrappers bundled with the exact audited Jim distribution. This metadata
/// authorises native bootstrap only, never a source compiler stock-handler proof.
#[must_use]
pub fn stock_scripted_wrappers(dialect: InvocationDialect) -> &'static [ScriptedDictionaryWrapper] {
    if dialect
        .native_name_protocol()
        .is_some_and(tcl_syntax::naming::NativeNameProtocol::is_jim084)
    {
        &[
            JIM_DICT_UPDATE,
            JIM_REPLACE,
            JIM_LAPPEND,
            JIM_APPEND,
            JIM_INCR,
            JIM_REMOVE,
            JIM_FOR,
        ]
    } else {
        &[]
    }
}

/// Actual Jim dictionary core forwarding, independent of the wrapper's live binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptedDictionaryDispatch {
    command: Vec<u8>,
    arguments: Option<usize>,
    usage: Vec<u8>,
}

impl ScriptedDictionaryDispatch {
    /// Original subcommand `CString` appended to the core's literal ensemble prefix.
    #[must_use]
    pub fn command(&self) -> &[u8] {
        &self.command
    }
    /// Number of original arguments forwarded; absence is core arity rejection.
    #[must_use]
    pub const fn arguments(&self) -> Option<usize> {
        self.arguments
    }
    /// Core usage for rejected argv, retaining the original selector spelling.
    #[must_use]
    pub fn usage(&self) -> &[u8] {
        &self.usage
    }
}

/// Select the native scripted worker schedule. A selected wrapper is metadata;
/// callers must resolve the generated command against the current command table.
#[must_use]
pub fn scripted_dictionary_dispatch(
    dialect: InvocationDialect,
    selected: &str,
    original: &[u8],
    count: usize,
) -> Option<ScriptedDictionaryDispatch> {
    let wrapper = stock_scripted_wrappers(dialect)
        .iter()
        .find(|wrapper| wrapper.subcommand == selected)?;
    // Jim_EvalEnsemble receives Jim_String(argv[1]) as a const char*.
    let original = &original[..original
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(original.len())];
    let mut command = b"dict ".to_vec();
    command.extend_from_slice(original);
    let mut usage = command.clone();
    usage.push(b' ');
    usage.extend_from_slice(wrapper.usage.as_bytes());
    let arguments = if count < wrapper.minimum_arguments
        || wrapper
            .maximum_arguments
            .is_some_and(|maximum| count > maximum)
    {
        None
    } else if selected == "update" && (count < 4 || !count.is_multiple_of(2)) {
        Some(0)
    } else {
        Some(count)
    };
    Some(ScriptedDictionaryDispatch {
        command,
        arguments,
        usage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::{
        TclVersion,
        model::{DialectPoint, Release},
    };

    #[test]
    fn namespace_helper_library_uses_the_original_descriptor_roster() {
        let dialect = InvocationDialect::of_point(DialectPoint::canonical(Release::JIM_0_84));
        let roster: Vec<_> = procedures(dialect, NativeScriptedLibrary::NamespaceHelpers).collect();
        let originals: Vec<_> = crate::native_jim_lookup::NativeJimNamespaceHelperKind::ALL
            .into_iter()
            .map(|kind| dialect.native_jim_namespace_helper(kind).unwrap())
            .collect();
        assert_eq!(roster.len(), 9);
        for (actual, original) in roster.iter().zip(originals) {
            assert_eq!(actual.command, original.name());
            assert_eq!(actual.parameters, original.parameters());
            assert_eq!(actual.body, original.static_extension_source().body());
            assert_eq!(actual.namespace_helper.unwrap().kind(), original.kind());
        }
        for version in TclVersion::ALL {
            assert_eq!(
                procedures(
                    InvocationDialect::for_version(version),
                    NativeScriptedLibrary::NamespaceHelpers
                )
                .count(),
                0
            );
        }
    }

    #[test]
    fn original_namespace_info_library_matches_public_declaration() {
        // Native proof: naming.info.original-namespace-helper-declaration-and-current-forwarding
        // docs/design/analysis/name-resolution-proofs/info-original-namespace-helper-declaration-and-current-forwarding.md
        let captured = include_str!(
            "../../tcl-registry/tests/data/native_jim_info_helper_forwarding258/jim/original-helper-formals-and-body/stdout"
        );
        let fields: Vec<_> = captured
            .lines()
            .find(|line| line.starts_with("ORIGINAL|"))
            .unwrap()
            .split('|')
            .collect();
        assert_eq!(fields[1], "0");
        let bytes: Vec<_> = fields[2]
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        let observed = tcl_syntax::list::split_native_list_bytes(
            &bytes,
            tcl_syntax::native_string::NativeStringProtocol::Jim084,
        )
        .unwrap();
        let dialect = InvocationDialect::of_point(DialectPoint::canonical(Release::JIM_0_84));
        assert_eq!(observed.len(), 2);
        let roster: Vec<_> = procedures(dialect, NativeScriptedLibrary::NamespaceInfo).collect();
        assert_eq!(roster.len(), 1);
        assert_eq!(roster[0].command, "namespace info");
        assert_eq!(roster[0].parameters.as_bytes(), observed[0].as_ref());
        assert_eq!(roster[0].body.as_bytes(), observed[1].as_ref());
        for version in TclVersion::ALL {
            assert_eq!(
                procedures(
                    InvocationDialect::for_version(version),
                    NativeScriptedLibrary::NamespaceInfo
                )
                .count(),
                0
            );
        }
    }

    #[test]
    fn original_namespace_library_metadata_matches_public_formals_and_bodies() {
        // Native proof: naming.namespace.jim-original-scripted-helper-availability-and-forwarding
        // docs/design/analysis/name-resolution-proofs/namespace-jim-original-scripted-helper-availability-and-forwarding.md
        // The exact public declarations establish source assets, not their
        // continued live binding or native core/compiler capabilities.
        let stdout = include_str!(
            "../../tcl-registry/tests/data/native_jim_namespace_distribution236/jim/original-library-formals-and-bodies/stdout"
        );
        let fields: Vec<_> = stdout
            .lines()
            .find(|row| row.starts_with("ORIGINAL|"))
            .unwrap()
            .split('|')
            .collect();
        assert_eq!(fields[1], "0");
        let tuple: Vec<_> = fields[2]
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        let observed = tcl_syntax::list::split_native_list_bytes(
            &tuple,
            tcl_syntax::native_string::NativeStringProtocol::Jim084,
        )
        .unwrap();
        assert_eq!(observed.len(), 4);
        let dialect = InvocationDialect::of_point(DialectPoint::canonical(Release::JIM_0_84));
        let roster: Vec<_> =
            procedures(dialect, NativeScriptedLibrary::NamespaceEnsemble).collect();
        for (ordinal, command) in ["namespace ensemble", "ensemble"].into_iter().enumerate() {
            let procedure = roster
                .iter()
                .find(|procedure| procedure.command == command)
                .unwrap();
            assert_eq!(
                procedure.parameters.as_bytes(),
                observed[ordinal * 2].as_ref()
            );
            assert_eq!(
                procedure.body.as_bytes(),
                observed[ordinal * 2 + 1].as_ref()
            );
        }
        for version in TclVersion::ALL {
            assert_eq!(
                procedures(
                    InvocationDialect::for_version(version),
                    NativeScriptedLibrary::NamespaceEnsemble
                )
                .count(),
                0
            );
        }
        let unknown = InvocationDialect::of_point(DialectPoint::canonical(Release::JIM_0_79));
        assert_eq!(
            procedures(unknown, NativeScriptedLibrary::NamespaceEnsemble).count(),
            0
        );
        assert!(
            unknown
                .native_namespace_scripted_helper(b"ensemble")
                .is_none()
        );
    }
}

#[cfg(test)]
mod scripted_tests {
    use super::*;

    fn jim() -> InvocationDialect {
        InvocationDialect::of_profile(
            crate::test_profiles::resolve_environment("jim").unit_profile(),
        )
    }

    #[test]
    fn scripted_workers_require_actual_jim_and_preserve_native_forwarding() {
        assert_eq!(stock_scripted_wrappers(jim()).len(), 7);
        for profile in ["tcl8.4", "tcl8.6", "tcl9.0", "f5"] {
            let profile = crate::test_profiles::resolve_environment(profile).unit_profile();
            assert!(stock_scripted_wrappers(InvocationDialect::of_profile(profile)).is_empty());
        }
        let abbreviated = scripted_dictionary_dispatch(jim(), "update", b"up", 4).unwrap();
        assert_eq!(abbreviated.command(), b"dict up");
        assert_eq!(abbreviated.arguments(), Some(4));
        let cstring = scripted_dictionary_dispatch(jim(), "update", b"update\0suffix", 4).unwrap();
        assert_eq!(cstring.command(), b"dict update");
        for count in [2, 3, 5] {
            assert_eq!(
                scripted_dictionary_dispatch(jim(), "update", b"update", count)
                    .unwrap()
                    .arguments(),
                Some(0)
            );
        }
        assert_eq!(
            scripted_dictionary_dispatch(jim(), "update", b"update", 1)
                .unwrap()
                .arguments(),
            None
        );
        assert_eq!(
            scripted_dictionary_dispatch(jim(), "incr", b"incr", 4)
                .unwrap()
                .arguments(),
            None
        );
        assert!(scripted_dictionary_dispatch(jim(), "with", b"with", 2).is_none());
    }
}
