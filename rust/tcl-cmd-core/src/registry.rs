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

//! `tcl::registry` of Tcl 9.1 (`win/tclWinReg.c`): the keys and values of the
//! Windows registry.

use tcl_dialect::TclVersion;
use tcl_platform::registry::{
    Registry, RegistryError, RegistryFailure, RegistryKey, RegistryRoot, RegistryView,
};
use tcl_syntax::value::ValueOps;

use crate::error::CmdError;
use crate::prefix::OptionTable;
use crate::string::glob_match_bytes;

const ROOTS: &[(&str, RegistryRoot)] = &[
    ("HKEY_LOCAL_MACHINE", RegistryRoot::LocalMachine),
    ("HKEY_USERS", RegistryRoot::Users),
    ("HKEY_CLASSES_ROOT", RegistryRoot::ClassesRoot),
    ("HKEY_CURRENT_USER", RegistryRoot::CurrentUser),
    ("HKEY_CURRENT_CONFIG", RegistryRoot::CurrentConfig),
    ("HKEY_PERFORMANCE_DATA", RegistryRoot::PerformanceData),
    ("HKEY_DYN_DATA", RegistryRoot::DynData),
];

/// The value types, each at the number Windows gives it.
const TYPES: &[&str] = &[
    "none",
    "sz",
    "expand_sz",
    "binary",
    "dword",
    "dword_big_endian",
    "link",
    "multi_sz",
    "resource_list",
];
const SZ: u32 = 1;
const EXPAND_SZ: u32 = 2;
const DWORD: u32 = 4;
const DWORD_BIG_ENDIAN: u32 = 5;
const MULTI_SZ: u32 = 7;

const FILE_NOT_FOUND: u32 = 2;

const SUBCOMMANDS: &[&str] = &[
    "broadcast",
    "delete",
    "get",
    "keys",
    "set",
    "type",
    "values",
];

/// `registry ?-32bit|-64bit? option ?arg ...?`, with the words after the
/// command, which `command` names in a message.
///
/// # Errors
/// A misuse, or what Windows refused.
pub fn registry<O: ValueOps>(
    ops: &mut O,
    registry: &dyn Registry,
    command: &str,
    words: &[O::Value],
    release: TclVersion,
) -> Result<O::Value, CmdError> {
    let usage = || CmdError::wrong_args(&format!("{command} ?-32bit|-64bit? option ?arg ...?"));
    let mut texts = Vec::with_capacity(words.len());
    for word in words {
        texts.push(ops.try_as_str(word)?);
    }
    let mut rest = &texts[..];
    let mut view = RegistryView::Own;
    let mut said = command.to_owned();
    if let [mode, after @ ..] = rest
        && mode.starts_with('-')
    {
        let at = OptionTable::abbreviating("mode", &["-32bit", "-64bit"]).index_of_str(mode)?;
        view = [RegistryView::Bits32, RegistryView::Bits64][at];
        said = format!("{said} {mode}");
        rest = after;
    }
    let [subcommand, names @ ..] = rest else {
        return Err(usage());
    };
    let at = OptionTable::abbreviating("option", SUBCOMMANDS).index_of_str(subcommand)?;
    let misuse = |takes: &str| CmdError::wrong_args(&format!("{said} {subcommand} {takes}"));
    let operands = &words[words.len() - names.len()..];

    match (SUBCOMMANDS[at], names) {
        ("broadcast", [name]) => Ok(broadcast(ops, registry, name, 3000)),
        ("broadcast", [name, option, _])
            if option.len() > 1 && "-timeout".starts_with(&**option) =>
        {
            let timeout = ops.as_c_int(&operands[2])?;
            Ok(broadcast(ops, registry, name, timeout.cast_unsigned()))
        }
        ("broadcast", _) => Err(misuse("keyName ?-timeout milliseconds?")),
        ("delete", [name]) => {
            Key::parse(name, view)?.delete(registry)?;
            Ok(ops.empty())
        }
        ("delete", [name, value]) => {
            registry
                .delete_value(Key::parse(name, view)?.named(), value)
                .map_err(|failure| {
                    refused(
                        &failure,
                        &format!("unable to delete value \"{value}\" from key \"{name}\": "),
                    )
                })?;
            Ok(ops.empty())
        }
        ("delete", _) => Err(misuse("keyName ?valueName?")),
        ("get" | "type", [name, value]) => {
            let is_get = SUBCOMMANDS[at] == "get";
            let wanted = if is_get { "value" } else { "type of value" };
            let (kind, data) = registry
                .value(Key::parse(name, view)?.named(), value)
                .map_err(|failure| {
                    refused(
                        &failure,
                        &format!("unable to get {wanted} \"{value}\" from key \"{name}\": "),
                    )
                })?;
            Ok(if is_get {
                from_data(ops, kind, &data)
            } else {
                type_name(ops, kind)
            })
        }
        ("get" | "type", _) => Err(misuse("keyName valueName")),
        ("keys", [name] | [name, _]) => {
            let keys = registry
                .keys(Key::parse(name, view)?.named())
                .map_err(|failure| {
                    refused(
                        &failure,
                        &format!("unable to enumerate subkeys of \"{name}\": "),
                    )
                })?;
            Ok(matching(ops, keys, names.get(1).map(|p| &**p), release))
        }
        ("values", [name] | [name, _]) => {
            let values = match registry.values(Key::parse(name, view)?.named()) {
                Ok(values) => values,
                Err(RegistryFailure::Operation(_)) => Vec::new(),
                Err(failure) => return Err(refused(&failure, "")),
            };
            Ok(matching(ops, values, names.get(1).map(|p| &**p), release))
        }
        ("keys" | "values", _) => Err(misuse("keyName ?pattern?")),
        (_, [name]) => {
            registry
                .create(Key::parse(name, view)?.named())
                .map_err(|failure| refused(&failure, ""))?;
            Ok(ops.empty())
        }
        (_, [name, value, _] | [name, value, _, _]) => set(
            ops,
            registry,
            &Key::parse(name, view)?,
            value,
            &operands[2..],
        ),
        _ => Err(misuse("keyName ?valueName data ?type??")),
    }
}

fn type_name<O: ValueOps>(ops: &mut O, kind: u32) -> O::Value {
    let known = usize::try_from(kind).ok().and_then(|kind| TYPES.get(kind));
    match known {
        Some(known) => ops.new_str(known),
        None => ops.new_int(i64::from(kind.cast_signed())),
    }
}

/// `operands` are the data and, optionally, the type.
fn set<O: ValueOps>(
    ops: &mut O,
    registry: &dyn Registry,
    key: &Key<'_>,
    value: &str,
    operands: &[O::Value],
) -> Result<O::Value, CmdError> {
    let kind = match operands.get(1) {
        Some(kind) => value_type(ops, kind)?,
        None => SZ,
    };
    // The key is made even where the data turns out not to fit its type.
    let data = match to_data(ops, kind, &operands[0]) {
        Ok(data) => data,
        Err(error) => {
            registry
                .create(key.named())
                .map_err(|failure| refused(&failure, ""))?;
            return Err(error);
        }
    };
    registry
        .set_value(key.named(), value, kind, &data)
        .map_err(|failure| refused(&failure, "unable to set value: "))?;
    Ok(ops.empty())
}

/// A key as its name gives it.
struct Key<'a> {
    computer: Option<&'a str>,
    root: RegistryRoot,
    path: &'a str,
    view: RegistryView,
}

impl<'a> Key<'a> {
    /// Splits `\\computer\root\key\...`, where the computer may be missing.
    fn parse(name: &'a str, view: RegistryView) -> Result<Self, CmdError> {
        let (computer, rest) = if let Some(remote) = name.strip_prefix(r"\\") {
            let (computer, rest) = remote.split_once('\\').unwrap_or((remote, ""));
            (Some(&name[..computer.len() + 2]), rest)
        } else if name.starts_with('\\') {
            return Err(CmdError::with_error_code(
                format!("bad key \"{name}\": must start with a valid root"),
                "WIN_REG NO_ROOT_KEY",
            ));
        } else {
            (None, name)
        };
        let (root, path) = rest.split_once('\\').unwrap_or((rest, ""));
        let names: Vec<&str> = ROOTS.iter().map(|(name, _)| *name).collect();
        let at = OptionTable::exact_only("root name", &names).index_of_str(root)?;
        Ok(Self {
            computer,
            root: ROOTS[at].1,
            path,
            view,
        })
    }

    fn named(&self) -> RegistryKey<'a> {
        RegistryKey {
            computer: self.computer,
            root: self.root,
            path: self.path,
            view: self.view,
        }
    }

    /// Removes the key. One that is not there, or whose parent is not, is gone
    /// already.
    fn delete(&self, registry: &dyn Registry) -> Result<(), CmdError> {
        if self.path.is_empty() {
            return Err(CmdError::with_error_code(
                "bad key: cannot delete root keys",
                "WIN_REG DEL_ROOT_KEY",
            ));
        }
        let (parent, tail) = self.path.rsplit_once('\\').unwrap_or(("", self.path));
        let parent = RegistryKey {
            path: parent,
            ..self.named()
        };
        match registry.delete_key(parent, tail) {
            Ok(()) => Ok(()),
            Err(RegistryFailure::Open(error) | RegistryFailure::Operation(error)) => {
                if error.code == FILE_NOT_FOUND {
                    return Ok(());
                }
                Err(windows_error("unable to delete key: ", &error))
            }
        }
    }
}

/// The error for `failure`, where `doing` says what could not be done to an open
/// key.
fn refused(failure: &RegistryFailure, doing: &str) -> CmdError {
    match failure {
        RegistryFailure::Open(error) => windows_error("unable to open key: ", error),
        RegistryFailure::Operation(error) => windows_error(doing, error),
    }
}

fn windows_error(doing: &str, error: &RegistryError) -> CmdError {
    let RegistryError { code, message } = error;
    let error_code = tcl_syntax::list::join_list(["WINDOWS", &code.to_string(), message]);
    CmdError::with_error_code(format!("{doing}{message}"), error_code)
}

fn broadcast<O: ValueOps>(
    ops: &mut O,
    registry: &dyn Registry,
    name: &str,
    milliseconds: u32,
) -> O::Value {
    let (result, sent) = registry.broadcast(name, milliseconds);
    let answer = vec![ops.new_int(result), ops.new_int(sent)];
    ops.new_list(answer)
}

/// The list of those `names` that `pattern` matches.
fn matching<O: ValueOps>(
    ops: &mut O,
    names: Vec<String>,
    pattern: Option<&str>,
    release: TclVersion,
) -> O::Value {
    let items = names
        .into_iter()
        .filter(|name| {
            pattern.is_none_or(|pattern| {
                glob_match_bytes(pattern.as_bytes(), name.as_bytes(), false, release)
            })
        })
        .map(|name| ops.new_string(name))
        .collect();
    ops.new_list(items)
}

/// The number of a value type, by its name or as an integer.
fn value_type<O: ValueOps>(ops: &mut O, word: &O::Value) -> Result<u32, CmdError> {
    let name = ops.try_as_str(word)?;
    match OptionTable::abbreviating("type", TYPES).index_of_str(&name) {
        Ok(at) => Ok(u32::try_from(at).unwrap_or_default()),
        Err(error) => ops
            .as_c_int(word)
            .map(i32::cast_unsigned)
            .map_err(|_| error),
    }
}

/// What the registry keeps for `value` as a value of type `kind`.
fn to_data<O: ValueOps>(ops: &mut O, kind: u32, value: &O::Value) -> Result<Vec<u8>, CmdError> {
    Ok(match kind {
        DWORD => ops.as_c_int(value)?.to_le_bytes().to_vec(),
        DWORD_BIG_ENDIAN => ops.as_c_int(value)?.to_be_bytes().to_vec(),
        SZ | EXPAND_SZ => wide(&format!("{}\0", ops.try_as_str(value)?)),
        MULTI_SZ => {
            let mut text = String::new();
            for item in ops.list_elements(value)? {
                text.push_str(&ops.try_as_str(&item)?);
                text.push('\0');
            }
            text.push('\0');
            wide(&text)
        }
        _ => ops
            .try_as_str(value)?
            .chars()
            .map(|character| u32::from(character).to_le_bytes()[0])
            .collect(),
    })
}

/// The value for `data` of type `kind`.
fn from_data<O: ValueOps>(ops: &mut O, kind: u32, data: &[u8]) -> O::Value {
    let number = || <[u8; 4]>::try_from(data.get(..4).unwrap_or_default()).unwrap_or_default();
    match kind {
        DWORD => ops.new_int(i64::from(i32::from_le_bytes(number()))),
        DWORD_BIG_ENDIAN => ops.new_int(i64::from(i32::from_be_bytes(number()))),
        SZ | EXPAND_SZ => {
            let text = strings(data).next().unwrap_or_default();
            ops.new_string(text)
        }
        MULTI_SZ => {
            let items = strings(data)
                .take_while(|item| !item.is_empty())
                .map(|item| ops.new_string(item))
                .collect();
            ops.new_list(items)
        }
        _ => ops.new_bytes(data),
    }
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// The strings in `data`, each of which a zero ends.
fn strings(data: &[u8]) -> impl Iterator<Item = String> {
    let (units, _) = data.as_chunks::<2>();
    let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let strings: Vec<String> = units
        .split(|unit| *unit == 0)
        .map(String::from_utf16_lossy)
        .collect();
    strings.into_iter()
}
