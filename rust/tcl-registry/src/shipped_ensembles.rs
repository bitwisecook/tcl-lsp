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

//! The built-in commands C Tcl ships as `namespace ensemble`s: from which
//! release, with which `-map`, and which members a safe interpreter hides.
//!
//! Member order is C's, which `namespace ensemble configure … -map` shows.

use std::collections::HashMap;
use std::sync::LazyLock;

use tcl_dialect::TclVersion;

use crate::commands::tcl::{InfoOoEnsembleKind, info_oo_subcommands};
use crate::registry::{core_spec, release_has_subcommand};

/// A member's subcommand word and its `-map` target.
pub type Member = (&'static str, &'static str);

struct Shipped {
    name: &'static str,
    since: TclVersion,
    members: &'static [Member],
}

macro_rules! members {
    (in $namespace:literal: $($member:literal)*) => {
        &[$(($member, concat!($namespace, "::", $member))),*]
    };
    ($ensemble:literal: $($member:literal)*) => {
        &[$(($member, concat!("::tcl::", $ensemble, "::", $member))),*]
    };
    ($ensemble:literal: $($member:literal)* => $($other:literal $target:literal),*) => {
        &[
            $(($member, concat!("::tcl::", $ensemble, "::", $member)),)*
            $(($other, $target)),*
        ]
    };
}

const SHIPPED: &[Shipped] = &[
    Shipped {
        name: "array",
        since: TclVersion::V8_6,
        members: members!("array": "anymore" "default" "donesearch" "exists" "for" "get" "names"
            "nextelement" "set" "size" "startsearch" "statistics" "unset"),
    },
    Shipped {
        name: "binary",
        since: TclVersion::V8_6,
        members: members!("binary": "format" "scan" "encode" "decode"),
    },
    Shipped {
        name: "chan",
        since: TclVersion::V8_5,
        members: members!("chan": "blocked" "close" "copy" "create" "eof" "event" "flush" "gets"
            "isbinary" "names" "pending" "pipe" "pop" "postevent" "push" "puts" "read" "seek"
            "tell" "truncate" => "configure" "::fconfigure"),
    },
    Shipped {
        name: "clock",
        since: TclVersion::V8_6,
        members: members!("clock": "add" "clicks" "format" "microseconds" "milliseconds"
            "monotonic" "scan" "seconds"),
    },
    Shipped {
        name: "encoding",
        since: TclVersion::V8_6,
        members: members!("encoding": "convertfrom" "convertto" "dirs" "names" "profiles"
            "system" "user"),
    },
    Shipped {
        name: "file",
        since: TclVersion::V8_6,
        members: members!("file": "atime" "attributes" "channels" "copy" "delete" "dirname"
            "executable" "exists" "extension" "home" "isdirectory" "isfile" "join" "link" "lstat"
            "mtime" "mkdir" "nativename" "normalize" "owned" "pathtype" "readable" "readlink"
            "rename" "rootname" "separator" "size" "split" "stat" "system" "tail" "tempdir"
            "tempfile" "tildeexpand" "type" "volumes" "writable"),
    },
    Shipped {
        name: "info",
        since: TclVersion::V8_5,
        members: members!("info": "args" "body" "cmdcount" "cmdtype" "commands" "complete"
            "constant" "consts" "coroutine" "default" "errorstack" "exists" "frame" "functions"
            "globals" "hostname" "level" "library" "loaded" "locals" "nameofexecutable"
            "patchlevel" "procs" "script" "sharedlibextension" "tclversion" "vars"
            => "object" "::oo::InfoObject", "class" "::oo::InfoClass"),
    },
    Shipped {
        name: "info object",
        since: TclVersion::V8_6,
        members: members!(in "::oo::InfoObject": "call" "class" "creationid" "definition"
            "filters" "forward" "isa" "methods" "methodtype" "mixins" "namespace" "properties"
            "variables" "vars"),
    },
    Shipped {
        name: "info class",
        since: TclVersion::V8_6,
        members: members!(in "::oo::InfoClass": "call" "constructor" "definition"
            "definitionnamespace" "destructor" "filters" "forward" "instances" "methods"
            "methodtype" "mixins" "properties" "subclasses" "superclasses" "variables"),
    },
    Shipped {
        name: "namespace",
        since: TclVersion::V8_6,
        members: members!("namespace": "children" "code" "current" "delete" "ensemble" "eval"
            "exists" "export" "forget" "import" "inscope" "origin" "parent" "path" "qualifiers"
            "tail" "unknown" "upvar" "which"),
    },
    Shipped {
        name: "string",
        since: TclVersion::V8_5,
        members: members!("string": "bytelength" "cat" "compare" "equal" "first" "index" "insert"
            "is" "last" "length" "map" "match" "range" "repeat" "replace" "reverse" "tolower"
            "toupper" "totitle" "trim" "trimleft" "trimright" "wordend" "wordstart"),
    },
    Shipped {
        name: "timer",
        since: TclVersion::V9_1,
        members: members!("timer": "at" "in" "cancel" "idle" "info" "sleep"),
    },
    Shipped {
        name: "zlib",
        since: TclVersion::V9_0,
        members: members!("zlib": "adler32" "compress" "crc32" "decompress" "deflate" "gunzip"
            "gzip" "inflate" "push" "stream"),
    },
];

/// C's `unsafeEnsembleCommands` rows for these ensembles, and the release that
/// added each.
const UNSAFE: &[(&str, TclVersion, &[&str])] = &[
    ("clock", TclVersion::V9_1, &["add", "format", "scan"]),
    ("encoding", TclVersion::V8_6, &["dirs"]),
    ("encoding", TclVersion::V9_0, &["system"]),
    (
        "file",
        TclVersion::V8_6,
        &[
            "atime",
            "attributes",
            "copy",
            "delete",
            "dirname",
            "executable",
            "exists",
            "extension",
            "home",
            "isdirectory",
            "isfile",
            "link",
            "lstat",
            "mkdir",
            "mtime",
            "nativename",
            "normalize",
            "owned",
            "readable",
            "readlink",
            "rename",
            "rootname",
            "size",
            "stat",
            "tail",
            "tempdir",
            "tempfile",
            "tildeexpand",
            "type",
            "volumes",
            "writable",
        ],
    ),
    ("info", TclVersion::V9_0, &["cmdtype", "nameofexecutable"]),
];

type Maps = HashMap<&'static str, [Option<Vec<Member>>; TclVersion::ALL.len()]>;

static MAPS: LazyLock<Maps> = LazyLock::new(|| {
    SHIPPED
        .iter()
        .map(|shipped| {
            let nested = InfoOoEnsembleKind::of_command(shipped.name);
            let head = shipped.name.split(' ').next().unwrap_or_default();
            let spec = core_spec(head).expect("a registered command");
            let maps = TclVersion::ALL.map(|release| {
                (release >= shipped.since).then(|| {
                    let nested = nested.map(|kind| info_oo_subcommands(kind, release));
                    shipped
                        .members
                        .iter()
                        .copied()
                        .filter(|(name, _)| match &nested {
                            Some(nested) => nested.names().contains(name),
                            None => spec
                                .subcommand(name)
                                .is_some_and(|sub| release_has_subcommand(release, spec, sub)),
                        })
                        .map(|(name, target)| {
                            // 8.5's `chan names` borrows `file channels`.
                            if release == TclVersion::V8_5 && target == "::tcl::chan::names" {
                                (name, "::file channels")
                            } else {
                                (name, target)
                            }
                        })
                        .collect()
                })
            });
            (shipped.name, maps)
        })
        .collect()
});

/// The initial `-map` of the ensemble `release` ships as `name`, `None` where
/// that command is no ensemble. A target is a Tcl list.
#[must_use]
pub fn shipped_ensemble_map(name: &str, release: TclVersion) -> Option<&'static [Member]> {
    if name == "dict" {
        return (release >= TclVersion::V8_5)
            .then(|| crate::commands::tcl::dict_ensemble_map(release));
    }
    MAPS.get(name)?[release as usize].as_deref()
}

/// The names of the commands that some release ships as an ensemble.
pub fn shipped_ensemble_names() -> impl Iterator<Item = &'static str> {
    SHIPPED.iter().map(|shipped| shipped.name)
}

/// The registry's own spelling of the shipped ensemble `name`.
#[must_use]
pub fn shipped_ensemble_name(name: &str) -> Option<&'static str> {
    SHIPPED
        .iter()
        .find(|shipped| shipped.name == name)
        .map(|shipped| shipped.name)
}

/// The subcommand word a call of `command` picks its member by, where
/// `command` is a shipped ensemble and the first of `args` is literal.
#[must_use]
pub fn literal_member_word<'a>(command: &str, args: &[&'a str]) -> Option<&'a str> {
    let word = *args.first()?;
    let ensemble = command == "dict" || shipped_ensemble_name(command).is_some();
    (ensemble && !tcl_syntax::naming::word_is_dynamic(word, false)).then_some(word)
}

/// Every member any release's ensemble `name` maps to a command of its own.
pub fn shipped_ensemble_members(name: &str) -> impl Iterator<Item = Member> {
    SHIPPED
        .iter()
        .filter(move |shipped| shipped.name == name)
        .flat_map(|shipped| shipped.members.iter().copied())
        .filter(|(member, target)| target.rsplit("::").next() == Some(*member))
}

/// Split the member command `::tcl::info::exists` into `info` and `exists`, and
/// `::oo::InfoObject::isa` into `info object` and `isa`.
#[must_use]
pub fn split_member_command(command: &str) -> Option<(&'static str, &'static str)> {
    let rest = command.strip_prefix("::").unwrap_or(command);
    let (ensemble, member) = if let Some(rest) = rest.strip_prefix("tcl::") {
        rest.split_once("::")?
    } else {
        let (namespace, member) = rest.rsplit_once("::")?;
        (nested_ensemble(namespace)?, member)
    };
    let shipped = SHIPPED.iter().find(|shipped| shipped.name == ensemble)?;
    let (member, _) = shipped.members.iter().find(|(name, _)| *name == member)?;
    Some((shipped.name, member))
}

/// The ensemble C keeps in the command `written`, as `info` spells it:
/// `info object` for `::oo::InfoObject`.
fn nested_ensemble(written: &str) -> Option<&'static str> {
    match written.strip_prefix("::").unwrap_or(written) {
        "oo::InfoObject" => Some("info object"),
        "oo::InfoClass" => Some("info class"),
        _ => None,
    }
}

/// Whether the procedure `body` at `command` is the Tcl library's: one of the
/// loaders of `clock.tcl` that 8.6's `init.tcl` puts at three members of `clock`,
/// or that file's own member. They need parts of C Tcl, so a runtime keeps its
/// own members there.
#[must_use]
pub fn is_clock_library_member(command: &str, body: &str) -> bool {
    matches!(
        split_member_command(command),
        Some(("clock", "add" | "format" | "scan"))
    ) && ["clock.tcl", "GetSystemTimeZone"]
        .iter()
        .any(|used| body.contains(used))
}

/// Whether the procedure `body` is the one that Tcl 8.5's `init.tcl` puts at
/// `::clock`: it makes an ensemble of procedures that load `clock.tcl`. A
/// runtime keeps its own `clock` there, as with [`is_clock_library_member`].
#[must_use]
pub fn makes_clock_loaders(body: &str) -> bool {
    body.contains("::tcl::clock") && body.contains("clock.tcl")
}

/// Whether `release` has `command`, where that names a member of a shipped
/// ensemble or an ensemble inside one; any other command answers true.
#[must_use]
pub fn member_command_exists(command: &str, release: TclVersion) -> bool {
    let Some((ensemble, member)) = split_member_command(command) else {
        let nested = nested_ensemble(command).unwrap_or(command);
        return InfoOoEnsembleKind::of_command(nested).is_none()
            || shipped_ensemble_map(nested, release).is_some();
    };
    match shipped_ensemble_map(ensemble, release) {
        // A member can run a command from elsewhere, as 8.5's `chan names` does.
        Some(map) => map.iter().any(|(name, target)| {
            *name == member && target.trim_start_matches("::") == command.trim_start_matches("::")
        }),
        // 8.5 has the C half of `clock` without the ensemble.
        None => {
            ensemble == "clock"
                && release == TclVersion::V8_5
                && !matches!(member, "add" | "format" | "scan" | "monotonic")
        }
    }
}

/// The namespaces of built-in commands that some release lacks, with the first
/// release that has them. The ensembles' own are in [`SHIPPED`].
const NAMESPACES: &[(&str, TclVersion)] = &[
    ("tcl::Pkg", TclVersion::V9_0),
    ("tcl::dict", TclVersion::V8_5),
    ("tcl::mathfunc", TclVersion::V8_5),
    ("tcl::mathop", TclVersion::V8_5),
    ("tcl::prefix", TclVersion::V8_6),
    ("tcl::process", TclVersion::V9_0),
    ("tcl::unicode", TclVersion::V9_1),
    ("tcl::unsupported", TclVersion::V8_5),
    ("tcl::unsupported::clock", TclVersion::V9_0),
    ("tcl::zipfs", TclVersion::V9_0),
    ("tcl::zlib", TclVersion::V8_6),
    ("zlib", TclVersion::V8_6),
    ("oo", TclVersion::V8_6),
    ("oo::configurable", TclVersion::V9_0),
    ("oo::configuresupport", TclVersion::V9_0),
];

/// Whether `release` has the built-in namespace `name`, written without the
/// leading `::`. True for a name that is no built-in namespace, and one below
/// an absent namespace is not looked at.
#[must_use]
pub fn builtin_namespace_exists(name: &str, release: TclVersion) -> bool {
    // 8.5 has the C half of `clock` in its namespace.
    if name == "tcl::clock" {
        return release >= TclVersion::V8_5;
    }
    if let Some((_, since)) = NAMESPACES.iter().find(|(namespace, _)| *namespace == name) {
        return release >= *since;
    }
    name.strip_prefix("tcl::")
        .and_then(|ensemble| SHIPPED.iter().find(|shipped| shipped.name == ensemble))
        .is_none_or(|shipped| release >= shipped.since)
}

/// The built-in namespaces directly in `::tcl` that `release` has, and
/// `::zlib`, whether or not a runtime binds a command in them.
pub fn builtin_tcl_namespaces(release: TclVersion) -> impl Iterator<Item = String> {
    NAMESPACES
        .iter()
        .filter_map(|(name, _)| name.strip_prefix("tcl::"))
        .filter(|tail| !tail.contains("::"))
        .chain(
            shipped_ensemble_names().filter(|name| InfoOoEnsembleKind::of_command(name).is_none()),
        )
        .map(|tail| format!("tcl::{tail}"))
        .chain(["zlib".to_owned()])
        .filter(move |name| builtin_namespace_exists(name, release))
}

/// The members a safe interpreter hides, as `(ensemble, member)`. The hidden
/// command is named `tcl:ensemble:member`.
pub fn unsafe_ensemble_members(
    release: TclVersion,
) -> impl Iterator<Item = (&'static str, &'static str)> {
    UNSAFE
        .iter()
        .filter(move |(_, since, _)| release >= *since)
        .flat_map(|(ensemble, _, members)| members.iter().map(|member| (*ensemble, *member)))
        .filter(move |(ensemble, member)| {
            shipped_ensemble_map(ensemble, release)
                .is_some_and(|map| map.iter().any(|(name, _)| name == member))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_release_ships_its_own_ensembles() {
        let names = |release| {
            SHIPPED
                .iter()
                .map(|shipped| shipped.name)
                .filter(|name| shipped_ensemble_map(name, release).is_some())
                .collect::<Vec<_>>()
        };
        assert!(names(TclVersion::V8_4).is_empty());
        assert_eq!(names(TclVersion::V8_5), ["chan", "info", "string"]);
        assert_eq!(names(TclVersion::V8_6).len(), SHIPPED.len() - 2);
        assert!(!names(TclVersion::V9_0).contains(&"timer"));
        assert_eq!(names(TclVersion::V9_1).len(), SHIPPED.len());
    }

    #[test]
    fn the_clock_members_of_the_library_are_told_from_a_replacement() {
        let stub = "variable TclLibDir\nsource [file join $TclLibDir clock.tcl]";
        assert!(is_clock_library_member("::tcl::clock::format", stub));
        assert!(is_clock_library_member(
            "tcl::clock::scan",
            "set timezone [GetSystemTimeZone]"
        ));
        assert!(!is_clock_library_member(
            "::tcl::clock::format",
            "return mine"
        ));
        assert!(!is_clock_library_member("::tcl::clock::seconds", stub));
        assert!(!is_clock_library_member("::tcl::string::length", stub));
        assert!(makes_clock_loaders(
            "foreach cmd {format} {proc ::tcl::clock::$cmd args {source clock.tcl}}"
        ));
        assert!(!makes_clock_loaders("return mine"));
    }

    #[test]
    fn members_follow_the_release() {
        let has = |ensemble, member, release| {
            shipped_ensemble_map(ensemble, release)
                .unwrap()
                .iter()
                .any(|(name, _)| *name == member)
        };
        assert!(!has("info", "coroutine", TclVersion::V8_5));
        assert!(has("info", "coroutine", TclVersion::V8_6));
        assert!(has("string", "bytelength", TclVersion::V8_6));
        assert!(!has("string", "bytelength", TclVersion::V9_0));
        assert!(has("clock", "monotonic", TclVersion::V9_1));
        assert!(!has("clock", "monotonic", TclVersion::V9_0));
        assert!(!has("info object", "creationid", TclVersion::V8_6));
        assert!(has("info object", "creationid", TclVersion::V9_0));
    }

    #[test]
    fn member_commands_split() {
        assert_eq!(
            split_member_command("tcl::info::exists"),
            Some(("info", "exists"))
        );
        assert_eq!(split_member_command("::tcl::info::nosuch"), None);
        assert_eq!(split_member_command("::info::exists"), None);
        assert_eq!(
            split_member_command("::oo::InfoObject::isa"),
            Some(("info object", "isa"))
        );
    }

    #[test]
    fn a_nested_ensemble_has_no_namespace_below_tcl() {
        for release in TclVersion::ALL {
            assert!(builtin_tcl_namespaces(release).all(|name| !name.contains(' ')));
        }
    }

    #[test]
    fn nested_ensembles_follow_the_release() {
        for command in ["::oo::InfoObject", "oo::InfoClass", "oo::InfoClass::call"] {
            assert!(
                !member_command_exists(command, TclVersion::V8_5),
                "{command}"
            );
            assert!(
                member_command_exists(command, TclVersion::V8_6),
                "{command}"
            );
        }
        assert!(!member_command_exists(
            "oo::InfoClass::properties",
            TclVersion::V8_6
        ));
        for (kind, name) in [
            (InfoOoEnsembleKind::Object, "info object"),
            (InfoOoEnsembleKind::Class, "info class"),
        ] {
            let listed = info_oo_subcommands(kind, TclVersion::V9_1);
            let map = shipped_ensemble_map(name, TclVersion::V9_1).unwrap();
            assert_eq!(map.len(), listed.names().len(), "{name}");
        }
    }

    #[test]
    fn unsafe_members_follow_the_release() {
        let count = |release| unsafe_ensemble_members(release).count();
        assert_eq!(count(TclVersion::V8_5), 0);
        assert_eq!(count(TclVersion::V8_6), 29);
        assert_eq!(count(TclVersion::V9_0), 35);
        assert_eq!(count(TclVersion::V9_1), 38);
    }
}
