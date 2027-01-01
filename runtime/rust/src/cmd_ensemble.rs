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

//! The commands C ships as ensembles and this runtime implements as one builtin
//! each: their member commands (`::tcl::info::exists`), and the ensemble that
//! replaces the builtin once a script reconfigures it.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use tcl_cmd_core::CmdError;
use tcl_dialect::TclVersion;
use tcl_registry::shipped_ensembles::{shipped_ensemble_map, unsafe_ensemble_members};

use crate::ensemble::EnsembleConfig;
use crate::interp::{new_string, BuiltinFn, Code, Interp};
use crate::obj::{Owned, TclObj};

/// A member command, and what a safe interpreter runs in its place when it
/// hides that member.
struct Member {
    ensemble: &'static str,
    name: &'static str,
    run: BuiltinFn,
    refuse: BuiltinFn,
}

macro_rules! members {
    ($($ensemble:literal $handler:path: $($name:literal)*;)*) => {
        &[$($(Member {
            ensemble: $ensemble,
            name: $name,
            run: |interp, argv| run_member(interp, argv, $handler, $ensemble, $name),
            refuse: |interp, _| {
                interp.report_cmd_error(CmdError::unsafe_ensemble_member($ensemble, $name))
            },
        },)*)*]
    };
}

const MEMBERS: &[Member] = members! {
    "array" crate::cmd_array::array_cmd:
        "anymore" "default" "donesearch" "exists" "for" "get" "names" "nextelement"
        "set" "size" "startsearch" "statistics" "unset";
    "binary" crate::cmd_binary::binary_cmd:
        "format" "scan" "encode" "decode";
    "clock" crate::cmd_clock::clock_cmd:
        "add" "clicks" "format" "microseconds" "milliseconds" "monotonic" "scan"
        "seconds";
    "encoding" crate::cmd_misc::encoding_cmd:
        "convertfrom" "convertto" "dirs" "names" "profiles" "system" "user";
    "file" crate::cmd_fs::file_cmd:
        "atime" "attributes" "channels" "copy" "delete" "dirname" "executable" "exists"
        "extension" "home" "isdirectory" "isfile" "join" "link" "lstat" "mtime" "mkdir"
        "nativename" "normalize" "owned" "pathtype" "readable" "readlink" "rename"
        "rootname" "separator" "size" "split" "stat" "system" "tail" "tempdir"
        "tempfile" "tildeexpand" "type" "volumes" "writable";
    "info" crate::cmd_info::info_cmd:
        "args" "body" "cmdcount" "cmdtype" "commands" "complete" "constant" "consts"
        "coroutine" "default" "errorstack" "exists" "frame" "functions" "globals"
        "hostname" "level" "library" "loaded" "locals" "nameofexecutable" "patchlevel"
        "procs" "script" "sharedlibextension" "tclversion" "vars";
    "info object" crate::cmd_oo::info_object:
        "call" "class" "creationid" "definition" "filters" "forward" "isa" "methods"
        "methodtype" "mixins" "namespace" "properties" "variables" "vars";
    "info class" crate::cmd_oo::info_class:
        "call" "constructor" "definition" "definitionnamespace" "destructor" "filters"
        "forward" "instances" "methods" "methodtype" "mixins" "properties" "subclasses"
        "superclasses" "variables";
    "namespace" crate::cmd_namespace::namespace_cmd:
        "children" "code" "current" "delete" "ensemble" "eval" "exists" "export"
        "forget" "import" "inscope" "origin" "parent" "path" "qualifiers" "tail"
        "unknown" "upvar" "which";
    "string" crate::cmd_string::string_cmd:
        "bytelength" "cat" "compare" "equal" "first" "index" "insert" "is" "last"
        "length" "map" "match" "range" "repeat" "replace" "reverse" "tolower" "toupper"
        "totitle" "trim" "trimleft" "trimright" "wordend" "wordstart";
    "timer" crate::cmd_event::timer_cmd:
        "at" "cancel" "idle" "in" "info" "sleep";
    "zlib" crate::cmd_zlib::zlib_cmd:
        "adler32" "compress" "crc32" "decompress" "deflate" "gunzip" "gzip" "inflate"
        "push" "stream";
};

/// The ensembles C keeps inside `info`, in the namespaces they are named after.
const NESTED: [(&str, &str); 2] = [
    ("info object", "::oo::InfoObject"),
    ("info class", "::oo::InfoClass"),
];

/// Run the ensemble's builtin with the member's word put back, after that of
/// the ensemble inside another it belongs to.
fn run_member(
    interp: &mut Interp,
    argv: &[*mut TclObj],
    run: BuiltinFn,
    ensemble: &str,
    name: &str,
) -> Code {
    let inner = ensemble.split_once(' ').map(|(_, inner)| inner);
    let inserted: Vec<_> = inner
        .into_iter()
        .chain([name])
        .map(|word| Owned::fresh(new_string(word.as_bytes())))
        .collect();
    let mut words = Vec::with_capacity(argv.len() + inserted.len());
    words.push(argv[0]);
    words.extend(inserted.iter().map(Owned::as_ptr));
    words.extend_from_slice(&argv[1..]);
    run(interp, &words)
}

/// Register the member commands no command module registered itself.
pub fn install(interp: &mut Interp) {
    for member in MEMBERS {
        let name = member.command();
        if !interp.command_exists(&name) {
            interp.register_builtin(&name, member.run);
        }
    }
    for (name, namespace) in NESTED {
        let config = EnsembleConfig {
            ns: interp.ensure_global_namespace(namespace.as_bytes()),
            map: None,
            subcommands: None,
            prefixes: true,
            parameters: Vec::new(),
            unknown: Vec::new(),
        };
        interp.register_shipped_ensemble(namespace.as_bytes(), config, name);
    }
}

/// Hide the members `Tcl_MakeSafe` hides, leaving a refusal in their place.
pub(crate) fn hide_unsafe_members(interp: &mut Interp) {
    for (ensemble, name) in unsafe_ensemble_members(interp.runtime_version()) {
        let Some(member) = MEMBERS
            .iter()
            .find(|member| (member.ensemble, member.name) == (ensemble, name))
        else {
            continue;
        };
        let hidden = format!("tcl:{ensemble}:{name}");
        if interp.hide_member_command(&member.command(), hidden.as_bytes()) {
            interp.register_builtin(&member.command(), member.refuse);
        }
    }
}

/// Give `config` the map `release` ships for the ensemble `name`.
pub(crate) fn set_shipped_map(
    config: &mut EnsembleConfig,
    name: &'static str,
    release: TclVersion,
) {
    config.map = shipped_ensemble_map(name, release).map(|map| {
        map.iter()
            .map(|&(member, target)| {
                let words = target.split(' ').map(|word| word.as_bytes().to_vec());
                (member.as_bytes().to_vec(), words.collect())
            })
            .collect()
    });
}

impl Member {
    fn command(&self) -> Vec<u8> {
        let namespace = NESTED
            .iter()
            .find(|(ensemble, _)| *ensemble == self.ensemble)
            .map_or_else(
                || format!("::tcl::{}", self.ensemble),
                |(_, namespace)| (*namespace).to_owned(),
            );
        format!("{namespace}::{}", self.name).into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_member_has_a_command() {
        for ensemble in [
            "array",
            "binary",
            "clock",
            "encoding",
            "file",
            "info",
            "info object",
            "info class",
            "namespace",
            "string",
            "timer",
            "zlib",
        ] {
            for (name, _) in tcl_registry::shipped_ensembles::shipped_ensemble_members(ensemble) {
                assert!(
                    MEMBERS
                        .iter()
                        .any(|member| (member.ensemble, member.name) == (ensemble, name)),
                    "{ensemble} {name}"
                );
            }
        }
    }
}
