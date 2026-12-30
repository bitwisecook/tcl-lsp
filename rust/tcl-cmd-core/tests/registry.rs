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

//! `tcl::registry` over a registry in memory. The answers are those of
//! tclsh 9.1.0 on Windows.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use tcl_cmd_core::CmdError;
use tcl_cmd_core::registry::registry;
use tcl_dialect::TclVersion;
use tcl_platform::registry::{Registry, RegistryError, RegistryFailure, RegistryKey};
use tcl_syntax::list::{join_list, split_list};
use tcl_syntax::value::{ValueError, ValueOps};

type Values = BTreeMap<String, (u32, Vec<u8>)>;

/// The keys below each root alike, by path.
#[derive(Default)]
struct Memory(RefCell<BTreeMap<String, Values>>);

fn missing() -> RegistryError {
    RegistryError {
        code: 2,
        message: "File not found.".to_owned(),
    }
}

impl Memory {
    fn on<T>(
        &self,
        key: RegistryKey<'_>,
        act: impl FnOnce(&mut Values) -> Option<T>,
    ) -> Result<T, RegistryFailure> {
        let mut keys = self.0.borrow_mut();
        let values = keys
            .get_mut(key.path)
            .ok_or_else(|| RegistryFailure::Open(missing()))?;
        act(values).ok_or_else(|| RegistryFailure::Operation(missing()))
    }
}

impl Registry for Memory {
    fn keys(&self, key: RegistryKey<'_>) -> Result<Vec<String>, RegistryFailure> {
        self.on(key, |_| Some(()))?;
        let keys = self.0.borrow();
        let below = keys.keys().filter_map(|path| {
            let (parent, name) = path.rsplit_once('\\')?;
            (parent == key.path).then(|| name.to_owned())
        });
        Ok(below.collect())
    }

    fn values(&self, key: RegistryKey<'_>) -> Result<Vec<String>, RegistryFailure> {
        self.on(key, |values| Some(values.keys().cloned().collect()))
    }

    fn value(&self, key: RegistryKey<'_>, name: &str) -> Result<(u32, Vec<u8>), RegistryFailure> {
        self.on(key, |values| values.get(name).cloned())
    }

    fn create(&self, key: RegistryKey<'_>) -> Result<(), RegistryFailure> {
        let mut keys = self.0.borrow_mut();
        for (at, _) in key.path.match_indices('\\') {
            keys.entry(key.path[..at].to_owned()).or_default();
        }
        keys.entry(key.path.to_owned()).or_default();
        Ok(())
    }

    fn set_value(
        &self,
        key: RegistryKey<'_>,
        name: &str,
        kind: u32,
        data: &[u8],
    ) -> Result<(), RegistryFailure> {
        self.create(key)?;
        self.on(key, |values| {
            values.insert(name.to_owned(), (kind, data.to_vec()));
            Some(())
        })
    }

    fn delete_value(&self, key: RegistryKey<'_>, name: &str) -> Result<(), RegistryFailure> {
        self.on(key, |values| values.remove(name).map(drop))
    }

    fn delete_key(&self, parent: RegistryKey<'_>, name: &str) -> Result<(), RegistryFailure> {
        let path = format!("{}\\{name}", parent.path);
        let below = format!("{path}\\");
        let mut keys = self.0.borrow_mut();
        let before = keys.len();
        keys.retain(|key, _| *key != path && !key.starts_with(&below));
        if keys.len() == before {
            return Err(RegistryFailure::Operation(missing()));
        }
        Ok(())
    }

    fn broadcast(&self, _: &str, milliseconds: u32) -> (i64, i64) {
        (1, i64::from(milliseconds))
    }
}

struct Text;

impl ValueOps for Text {
    type Value = Rc<str>;

    fn new_str(&mut self, text: &str) -> Rc<str> {
        Rc::from(text)
    }

    fn new_int(&mut self, number: i64) -> Rc<str> {
        Rc::from(number.to_string())
    }

    fn new_double(&mut self, number: f64) -> Rc<str> {
        Rc::from(number.to_string())
    }

    fn new_bool(&mut self, truth: bool) -> Rc<str> {
        self.new_int(i64::from(truth))
    }

    fn new_list(&mut self, items: Vec<Rc<str>>) -> Rc<str> {
        Rc::from(join_list(items.iter().map(|item| &**item)))
    }

    fn as_bytes(&mut self, value: &Rc<str>) -> Rc<[u8]> {
        Rc::from(value.as_bytes())
    }

    fn new_bytes(&mut self, bytes: &[u8]) -> Rc<str> {
        Rc::from(
            bytes
                .iter()
                .map(|byte| char::from(*byte))
                .collect::<String>(),
        )
    }

    fn as_int(&mut self, value: &Rc<str>) -> Result<i64, ValueError> {
        value
            .parse()
            .map_err(|_| ValueError::NotInteger(value.to_string()))
    }

    fn as_double(&mut self, value: &Rc<str>) -> Result<f64, ValueError> {
        value
            .parse()
            .map_err(|_| ValueError::NotDouble(value.to_string()))
    }

    fn as_bool(&mut self, value: &Rc<str>) -> Result<bool, ValueError> {
        self.as_int(value).map(|number| number != 0)
    }

    fn list_elements(&mut self, value: &Rc<str>) -> Result<Vec<Rc<str>>, ValueError> {
        split_list(value)
            .map(|items| items.iter().map(|item| Rc::from(&**item)).collect())
            .map_err(|_| ValueError::BadList("unmatched open brace in list".to_owned()))
    }
}

fn call(memory: &Memory, words: &str) -> Result<String, CmdError> {
    let words: Vec<Rc<str>> = split_list(words)
        .expect("words")
        .iter()
        .map(|word| Rc::from(&**word))
        .collect();
    registry(&mut Text, memory, "tcl::registry", &words, TclVersion::V9_1)
        .map(|answer| answer.to_string())
}

#[test]
fn values_keep_their_type() {
    let memory = Memory::default();
    for (stored, kind, back) in [
        ("hello sz", "sz", "hello"),
        ("%PATH% expand_sz", "expand_sz", "%PATH%"),
        ("42 dword", "dword", "42"),
        ("-1 dword", "dword", "-1"),
        ("258 dword_big_endian", "dword_big_endian", "258"),
        ("{a {b c} d} multi_sz", "multi_sz", "a {b c} d"),
        ("{} multi_sz", "multi_sz", ""),
        ("{a {} b} multi_sz", "multi_sz", "a"),
        ("xyz binary", "binary", "xyz"),
        ("12345678 11", "11", "12345678"),
        ("plain", "sz", "plain"),
    ] {
        let set = call(&memory, &format!(r"set {{HKEY_CURRENT_USER\a}} n {stored}"));
        assert_eq!(set.expect(stored), "", "{stored}");
        let get = |what| call(&memory, &format!(r"{what} {{HKEY_CURRENT_USER\a}} n")).unwrap();
        assert_eq!(
            (get("type"), get("get")),
            (kind.to_owned(), back.to_owned()),
            "{stored}"
        );
    }
    let key = memory.0.borrow();
    assert_eq!(key["a"]["n"], (1, b"p\0l\0a\0i\0n\0\0\0".to_vec()));
}

#[test]
fn keys_are_made_listed_and_removed() {
    let memory = Memory::default();
    for (words, answer) in [
        (r"set {HKEY_USERS\k\a\b}", ""),
        (r"set {HKEY_USERS\k\c}", ""),
        (r"keys {HKEY_USERS\k}", "a c"),
        (r"keys {HKEY_USERS\k} a*", "a"),
        (r"set {HKEY_USERS\k} name data", ""),
        (r"values {HKEY_USERS\k}", "name"),
        (r"values {HKEY_USERS\k} x*", ""),
        (r"delete {HKEY_USERS\k} name", ""),
        (r"values {HKEY_USERS\k}", ""),
        (r"delete {HKEY_USERS\k\none}", ""),
        (r"-64bit delete {HKEY_USERS\k\a}", ""),
        (r"keys {HKEY_USERS\k}", "c"),
        ("broadcast Environment -timeout 5", "1 5"),
    ] {
        assert_eq!(call(&memory, words).expect(words), answer, "{words}");
    }
}

#[test]
fn a_misuse_is_refused_as_tclsh_words_it() {
    let memory = Memory::default();
    call(&memory, r"set {HKEY_USERS\k}").unwrap();
    for (words, message, code) in [
        (
            "",
            r#"wrong # args: should be "tcl::registry ?-32bit|-64bit? option ?arg ...?""#,
            None,
        ),
        (
            "-32bit keys",
            r#"wrong # args: should be "tcl::registry -32bit keys keyName ?pattern?""#,
            None,
        ),
        (
            "nope",
            "bad option \"nope\": must be broadcast, delete, get, keys, set, type, or values",
            Some("TCL LOOKUP INDEX option nope"),
        ),
        (
            "-99",
            "bad mode \"-99\": must be -32bit or -64bit",
            Some("TCL LOOKUP INDEX mode -99"),
        ),
        (
            r"keys {\bad}",
            r#"bad key "\bad": must start with a valid root"#,
            Some("WIN_REG NO_ROOT_KEY"),
        ),
        (
            "delete HKEY_USERS",
            "bad key: cannot delete root keys",
            Some("WIN_REG DEL_ROOT_KEY"),
        ),
        (
            r"keys {HKEY_USERS\none}",
            "unable to open key: File not found.",
            Some("WINDOWS 2 {File not found.}"),
        ),
        (
            r"get {HKEY_USERS\k} none",
            r#"unable to get value "none" from key "HKEY_USERS\k": File not found."#,
            Some("WINDOWS 2 {File not found.}"),
        ),
        (
            r"set {HKEY_USERS\new} n 1 foo",
            "bad type \"foo\": must be none, sz, expand_sz, binary, dword, dword_big_endian, link, multi_sz, or resource_list",
            Some("TCL LOOKUP INDEX type foo"),
        ),
        (
            r"set {HKEY_USERS\new} n x dword",
            r#"expected integer but got "x""#,
            Some("TCL VALUE NUMBER"),
        ),
    ] {
        let error = call(&memory, words).expect_err(words);
        assert_eq!(error.message().unwrap(), message, "{words}");
        assert_eq!(error.error_code().unwrap(), code, "{words}");
    }
    assert!(memory.0.borrow().contains_key("new"));
}
