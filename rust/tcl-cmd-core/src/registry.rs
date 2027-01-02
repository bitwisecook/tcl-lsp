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
//! `tcl::registry`, which Tcl 9.1 has on Windows (`tclWinReg.c`).

use tcl_dialect::TclVersion;
use tcl_platform::{Registry, RegistryKey, RegistryView, SystemError};
use tcl_syntax::glob::string_match;
use tcl_syntax::list::join_list;
use tcl_syntax::value::ValueOps;

use crate::CmdError;
use crate::encoding::text_bytes;
use crate::prefix::OptionTable;

const MODES: OptionTable<'_> = OptionTable::abbreviating("mode", &["-32bit", "-64bit"]);
const SUBCOMMANDS: OptionTable<'_> = OptionTable::abbreviating(
    "option",
    &[
        "broadcast",
        "delete",
        "get",
        "keys",
        "set",
        "type",
        "values",
    ],
);
const ROOTS: &[&str] = &[
    "HKEY_LOCAL_MACHINE",
    "HKEY_USERS",
    "HKEY_CLASSES_ROOT",
    "HKEY_CURRENT_USER",
    "HKEY_CURRENT_CONFIG",
    "HKEY_PERFORMANCE_DATA",
    "HKEY_DYN_DATA",
];

/// The names of the value types, each at its number.
const TYPES: OptionTable<'_> = OptionTable::abbreviating(
    "type",
    &[
        "none",
        "sz",
        "expand_sz",
        "binary",
        "dword",
        "dword_big_endian",
        "link",
        "multi_sz",
        "resource_list",
    ],
);
const SZ: u32 = 1;
const EXPAND_SZ: u32 = 2;
const DWORD: u32 = 4;
const DWORD_BIG_ENDIAN: u32 = 5;
const MULTI_SZ: u32 = 7;

/// `tcl::registry ?-32bit|-64bit? option ?arg ...?`, without its own name,
/// which is `command`.
///
/// # Errors
/// C's message for wrong words, and the system's for what it refuses.
pub fn registry<O: ValueOps>(
    ops: &mut O,
    registry: &dyn Registry,
    command: &str,
    args: &[O::Value],
) -> Result<O::Value, CmdError> {
    let words: Vec<String> = args.iter().map(|arg| ops.as_str(arg).to_string()).collect();
    let usage = || wrong_args(command, "?-32bit|-64bit? option ?arg ...?");
    let first = words.first().ok_or_else(usage)?;
    let mut prefix = command.to_owned();
    let mut view = RegistryView::Own;
    let mut skipped = 0;
    if first.starts_with('-') {
        let mode = MODES.index_of_str(first)?;
        view = [RegistryView::Bits32, RegistryView::Bits64][mode];
        prefix = format!("{prefix} {}", MODES.names()[mode]);
        skipped = 1;
    }
    let word = words.get(skipped).ok_or_else(usage)?;
    let sub = SUBCOMMANDS.names()[SUBCOMMANDS.index_of_str(word)?];
    prefix = format!("{prefix} {sub}");
    let (values, words) = (&args[skipped + 1..], &words[skipped + 1..]);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let key = |name| parsed(name, view);
    match (sub, words.as_slice()) {
        ("broadcast", [_] | [_, _, _]) => broadcast(ops, &words, values),
        ("broadcast", _) => Err(wrong_args(&prefix, "keyName ?-timeout milliseconds?")),
        ("delete", [name]) => delete_key(registry, name, view).map(|()| ops.empty()),
        ("delete", [name, value]) => {
            let key = key(name)?;
            registry.open(key, true).map_err(|error| unopened(&error))?;
            registry.delete_value(key, value).map_err(|error| {
                let what = format!("unable to delete value \"{value}\" from key \"{name}\": ");
                failed(&what, &error)
            })?;
            Ok(ops.empty())
        }
        ("delete", _) => Err(wrong_args(&prefix, "keyName ?valueName?")),
        ("get" | "type", [name, value]) => {
            let key = key(name)?;
            registry
                .open(key, false)
                .map_err(|error| unopened(&error))?;
            let (kind, data) = registry.value(key, value).map_err(|error| {
                let what = if sub == "get" {
                    "value"
                } else {
                    "type of value"
                };
                let what = format!("unable to get {what} \"{value}\" from key \"{name}\": ");
                failed(&what, &error)
            })?;
            Ok(if sub == "get" {
                read(ops, kind, &data)
            } else {
                match TYPES.names().get(kind as usize) {
                    Some(name) => ops.new_str(name),
                    None => ops.new_int(i64::from(kind.cast_signed())),
                }
            })
        }
        ("get" | "type", _) => Err(wrong_args(&prefix, "keyName valueName")),
        ("keys" | "values", [name] | [name, _]) => {
            names(ops, registry, sub, key(name)?, name, words.get(1))
        }
        ("keys" | "values", _) => Err(wrong_args(&prefix, "keyName ?pattern?")),
        ("set", [name]) => {
            registry
                .create(key(name)?)
                .map_err(|error| unopened(&error))?;
            Ok(ops.empty())
        }
        ("set", [name, value, _] | [name, value, _, _]) => {
            let kind = match words.get(3) {
                Some(kind) => type_number(ops, kind, &values[3])?,
                None => SZ,
            };
            let key = key(name)?;
            registry.create(key).map_err(|error| unopened(&error))?;
            let data = written(ops, kind, &values[2])?;
            registry
                .set_value(key, value, kind, &data)
                .map_err(|error| failed("unable to set value: ", &error))?;
            Ok(ops.empty())
        }
        _ => Err(wrong_args(&prefix, "keyName ?valueName data ?type??")),
    }
}

/// `keys` and `values`, where `name` is the key as the script wrote it.
fn names<O: ValueOps>(
    ops: &mut O,
    registry: &dyn Registry,
    sub: &str,
    key: RegistryKey<'_>,
    name: &str,
    pattern: Option<&&str>,
) -> Result<O::Value, CmdError> {
    registry
        .open(key, false)
        .map_err(|error| unopened(&error))?;
    let (what, names) = if sub == "keys" {
        ("subkeys", registry.keys(key))
    } else {
        ("values", registry.values(key))
    };
    let names = names.map_err(|error| {
        failed(
            &format!("unable to enumerate {what} of \"{name}\": "),
            &error,
        )
    })?;
    let names = names
        .into_iter()
        .filter(|name| pattern.is_none_or(|pattern| string_match(pattern, name)))
        .map(|name| ops.new_string(name))
        .collect();
    Ok(ops.new_list(names))
}

fn wrong_args(command: &str, tail: &str) -> CmdError {
    CmdError::wrong_args(&format!("{command} {tail}"))
}

/// `TclWinAppendSystemError`.
fn failed(what: &str, error: &SystemError) -> CmdError {
    let code = join_list(["WINDOWS", &error.code.to_string(), &error.message]);
    CmdError::with_error_code(format!("{what}{}", error.message), code)
}

fn unopened(error: &SystemError) -> CmdError {
    failed("unable to open key: ", error)
}

/// `ParseKeyName`.
fn parsed(name: &str, view: RegistryView) -> Result<RegistryKey<'_>, CmdError> {
    let (host, below) = match name.strip_prefix(r"\\") {
        Some(rest) => {
            let (host, below) = rest.split_once('\\').unwrap_or((rest, ""));
            (Some(host), below)
        }
        None if name.starts_with('\\') => {
            return Err(CmdError::with_error_code(
                format!("bad key \"{name}\": must start with a valid root"),
                "WIN_REG NO_ROOT_KEY",
            ));
        }
        None => (None, name),
    };
    let (root, path) = below.split_once('\\').unwrap_or((below, ""));
    let index = OptionTable::exact_only("root name", ROOTS).index_of_str(root)?;
    Ok(RegistryKey {
        host,
        root: ROOTS[index],
        path,
        view,
    })
}

fn delete_key(registry: &dyn Registry, name: &str, view: RegistryView) -> Result<(), CmdError> {
    let key = parsed(name, view)?;
    if key.path.is_empty() {
        return Err(CmdError::with_error_code(
            "bad key: cannot delete root keys",
            "WIN_REG DEL_ROOT_KEY",
        ));
    }
    let (path, tail) = key.path.rsplit_once('\\').unwrap_or(("", key.path));
    registry
        .delete_key(RegistryKey { path, ..key }, tail)
        .map_err(|error| failed("unable to delete key: ", &error))
}

/// Telling every window of a change needs a call that the runtimes, which hold
/// no unsafe code, can't make.
fn broadcast<O: ValueOps>(
    ops: &mut O,
    words: &[&str],
    values: &[O::Value],
) -> Result<O::Value, CmdError> {
    if let [_, option, _] = words {
        if option.len() < 2 || !"-timeout".starts_with(option) {
            let usage = "tcl::registry broadcast keyName ?-timeout milliseconds?";
            return Err(CmdError::wrong_args(usage));
        }
        ops.as_c_int(&values[2])?;
    }
    Err(CmdError::new("registry broadcast is not supported"))
}

/// The number of a type, which a script gives by name or as it is.
fn type_number<O: ValueOps>(ops: &mut O, word: &str, value: &O::Value) -> Result<u32, CmdError> {
    TYPES
        .index_of_str(word)
        .map(|index| u32::try_from(index).unwrap_or_default())
        .or_else(|error| {
            ops.as_c_int(value)
                .map(i32::cast_unsigned)
                .map_err(|_| error)
        })
}

/// The bytes that the registry keeps for a value of a script.
fn written<O: ValueOps>(ops: &mut O, kind: u32, value: &O::Value) -> Result<Vec<u8>, CmdError> {
    let wide = |text: &str| -> Vec<u8> {
        text.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    };
    Ok(match kind {
        DWORD => ops.as_c_int(value)?.to_le_bytes().to_vec(),
        DWORD_BIG_ENDIAN => ops.as_c_int(value)?.to_be_bytes().to_vec(),
        MULTI_SZ => {
            let items = ops.list_elements(value)?;
            let items = items.iter().flat_map(|item| wide(&ops.as_str(item)));
            let mut data: Vec<u8> = items.collect();
            data.extend([0, 0]);
            data
        }
        SZ | EXPAND_SZ => wide(&ops.as_str(value)),
        _ => match ops.pure_bytes(value) {
            Some(bytes) => bytes.to_vec(),
            None => text_bytes(&ops.as_str(value), TclVersion::V9_1.byte_string_encoding())?,
        },
    })
}

/// What a script gets for the bytes that the registry keeps.
fn read<O: ValueOps>(ops: &mut O, kind: u32, data: &[u8]) -> O::Value {
    let wide = || -> Vec<u16> {
        data.as_chunks()
            .0
            .iter()
            .map(|&unit| u16::from_le_bytes(unit))
            .collect()
    };
    let number = || {
        let mut bytes = [0; 4];
        let len = data.len().min(4);
        bytes[..len].copy_from_slice(&data[..len]);
        bytes
    };
    match kind {
        DWORD => ops.new_int(i64::from(i32::from_le_bytes(number()))),
        DWORD_BIG_ENDIAN => ops.new_int(i64::from(i32::from_be_bytes(number()))),
        MULTI_SZ => {
            let items = wide();
            let items = items
                .split(|&unit| unit == 0)
                .take_while(|item| !item.is_empty())
                .map(|item| ops.new_string(String::from_utf16_lossy(item)))
                .collect();
            ops.new_list(items)
        }
        SZ | EXPAND_SZ => {
            let text = wide();
            let end = text.iter().position(|&unit| unit == 0);
            ops.new_string(String::from_utf16_lossy(&text[..end.unwrap_or(text.len())]))
        }
        _ => ops.new_byte_array(data),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use super::*;
    use crate::list::tests::TextOps;

    type Values = BTreeMap<String, (u32, Vec<u8>)>;

    /// `HKEY_CURRENT_USER` in memory, by path.
    #[derive(Default)]
    struct Memory(RefCell<BTreeMap<String, Values>>);

    fn missing() -> SystemError {
        SystemError {
            code: 2,
            message: "File not found.".to_owned(),
        }
    }

    impl Registry for Memory {
        fn create(&self, key: RegistryKey<'_>) -> Result<(), SystemError> {
            let mut keys = self.0.borrow_mut();
            let ends = key.path.match_indices('\\').map(|(at, _)| at);
            for end in ends.chain([key.path.len()]) {
                keys.entry(key.path[..end].to_owned()).or_default();
            }
            Ok(())
        }
        fn delete_key(&self, parent: RegistryKey<'_>, name: &str) -> Result<(), SystemError> {
            let gone = format!("{}\\{name}", parent.path);
            let below = format!("{gone}\\");
            let mut keys = self.0.borrow_mut();
            keys.retain(|path, _| *path != gone && !path.starts_with(&below));
            Ok(())
        }
        fn open(&self, key: RegistryKey<'_>, _write: bool) -> Result<(), SystemError> {
            self.keys(key).map(drop)
        }
        fn delete_value(&self, key: RegistryKey<'_>, name: &str) -> Result<(), SystemError> {
            let mut keys = self.0.borrow_mut();
            let values = keys.get_mut(key.path).ok_or_else(missing)?;
            values.remove(name).map(drop).ok_or_else(missing)
        }
        fn keys(&self, key: RegistryKey<'_>) -> Result<Vec<String>, SystemError> {
            let keys = self.0.borrow();
            keys.get(key.path).ok_or_else(missing)?;
            let below = format!("{}\\", key.path);
            let names = keys.keys().filter_map(|path| path.strip_prefix(&below));
            Ok(names
                .filter(|name| !name.contains('\\'))
                .map(str::to_owned)
                .collect())
        }
        fn values(&self, key: RegistryKey<'_>) -> Result<Vec<String>, SystemError> {
            let keys = self.0.borrow();
            Ok(keys
                .get(key.path)
                .ok_or_else(missing)?
                .keys()
                .cloned()
                .collect())
        }
        fn value(&self, key: RegistryKey<'_>, name: &str) -> Result<(u32, Vec<u8>), SystemError> {
            let keys = self.0.borrow();
            let values = keys.get(key.path).ok_or_else(missing)?;
            values.get(name).cloned().ok_or_else(missing)
        }
        fn set_value(
            &self,
            key: RegistryKey<'_>,
            name: &str,
            kind: u32,
            data: &[u8],
        ) -> Result<(), SystemError> {
            let mut keys = self.0.borrow_mut();
            let values = keys.get_mut(key.path).ok_or_else(missing)?;
            values.insert(name.to_owned(), (kind, data.to_vec()));
            Ok(())
        }
    }

    /// Each row is a call and its result in tclsh 9.1.0 on Windows.
    #[test]
    fn answers_as_tcl_9_1_does() {
        let key = r"HKEY_CURRENT_USER\Software\T";
        let registry_host = Memory::default();
        let roots = "HKEY_LOCAL_MACHINE, HKEY_USERS, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, \
                     HKEY_CURRENT_CONFIG, HKEY_PERFORMANCE_DATA, or HKEY_DYN_DATA";
        let usage = |tail: &str| format!("wrong # args: should be \"tcl::registry {tail}\"");
        let below = format!(r"{key}\s1\s2");
        let (child, other) = (format!(r"{key}\s1"), format!(r"{key}\nope"));
        let rows: &[(&[&str], String)] = &[
            (&[], usage("?-32bit|-64bit? option ?arg ...?")),
            (&["-32bit"], usage("?-32bit|-64bit? option ?arg ...?")),
            (&["-64", "ge", key], usage("-64bit get keyName valueName")),
            (
                &["set", key, "x"],
                usage("set keyName ?valueName data ?type??"),
            ),
            (
                &["keys", "HKEY_T"],
                format!("bad root name \"HKEY_T\": must be {roots}"),
            ),
            (
                &["keys", r"\HKEY_USERS"],
                r#"bad key "\HKEY_USERS": must start with a valid root"#.into(),
            ),
            (
                &["delete", r"HKEY_CURRENT_USER\"],
                "bad key: cannot delete root keys".into(),
            ),
            (
                &["values", key],
                "unable to open key: File not found.".into(),
            ),
            (&["set", key, "a", "té 😀"], String::new()),
            (&["get", key, "a"], "té 😀".into()),
            (&["type", key, "a"], "sz".into()),
            (&["set", key, "n", "4294967295", "dword"], String::new()),
            (&["get", key, "n"], "-1".into()),
            (
                &["set", key, "n", "x", "dword"],
                "expected integer but got \"x\"".into(),
            ),
            (&["set", key, "b", "7", "dword_b"], String::new()),
            (&["get", key, "b"], "7".into()),
            (
                &["set", key, "m", "a {b c} {} d", "multi_sz"],
                String::new(),
            ),
            (&["get", key, "m"], "a {b c}".into()),
            (&["set", key, "y", "abc", "99"], String::new()),
            (&["type", key, "y"], "99".into()),
            (&["get", key, "y"], "abc".into()),
            (&["values", key, "[a-m]"], "a b m".into()),
            (&["set", &below], String::new()),
            (&["keys", key], "s1".into()),
            (
                &["get", key, "zz"],
                format!("unable to get value \"zz\" from key \"{key}\": File not found."),
            ),
            (
                &["delete", key, "zz"],
                format!("unable to delete value \"zz\" from key \"{key}\": File not found."),
            ),
            (&["delete", &other], String::new()),
            (&["delete", &child], String::new()),
            (&["keys", key], String::new()),
        ];
        let mut ops = TextOps;
        for (words, expected) in rows {
            let args: Vec<_> = words.iter().map(|word| ops.new_str(word)).collect();
            let result = registry(&mut ops, &registry_host, "tcl::registry", &args);
            let text = match result {
                Ok(value) => ops.as_str(&value).to_string(),
                Err(error) => error.message().to_owned(),
            };
            assert_eq!(text, *expected, "{words:?}");
        }
    }

    #[test]
    fn a_refusal_of_the_system_carries_its_number() {
        let error = failed("unable to open key: ", &missing());
        assert_eq!(error.error_code(), Some("WINDOWS 2 {File not found.}"));
    }
}
