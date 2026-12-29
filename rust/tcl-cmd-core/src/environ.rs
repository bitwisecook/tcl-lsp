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

//! The host's environment variables as the `env` array has them: C converts
//! each name and value between the system encoding and Tcl's own text, and
//! cuts both at the first NUL (`tclEnv.c`).

use tcl_dialect::TclVersion;
use tcl_platform::{ByteEnv, Env};
use tcl_syntax::text::TclText;

use crate::channel::EncodingProfile;
use crate::encoding::{Encoding, convert_text_from, convert_text_to};

/// What a write fails with in Tcl 9 when the system encoding lacks one of the
/// characters. Tcl 8 writes `?` for it.
pub const ENCODING_ERROR: &str = "encoding error";

/// The environment of a host, read and written in `encoding`.
#[derive(Clone, Copy)]
pub struct Environ<'a> {
    pub env: &'a dyn Env,
    pub encoding: Encoding,
    pub release: TclVersion,
}

impl Environ<'_> {
    fn decode(&self, bytes: &[u8]) -> TclText {
        convert_text_from(bytes, self.encoding, self.release, EncodingProfile::Tcl8).value
    }

    fn encode(&self, text: &TclText) -> Option<Vec<u8>> {
        let profile = if self.release >= TclVersion::V9_0 {
            EncodingProfile::Strict
        } else {
            EncodingProfile::Tcl8
        };
        let text = TclText::from_bytes(before_nul(text.as_bytes()).to_vec());
        let converted = convert_text_to(&text, self.encoding, self.release, profile);
        converted.failure.is_none().then_some(converted.value)
    }

    /// The host's own name for the variable `name`, which C finds by decoding
    /// each entry: two different host names can read the same.
    fn host_name(&self, host: &dyn ByteEnv, name: &TclText) -> Option<Vec<u8>> {
        let wanted = before_nul(name.as_bytes());
        if wanted.is_ascii() && self.encoding.keeps_ascii() {
            return Some(wanted.to_vec());
        }
        host.vars()
            .into_iter()
            .map(|(key, _)| key)
            .find(|key| self.decode(key).as_bytes() == wanted)
    }

    /// The value of the variable `name`.
    #[must_use]
    pub fn get(&self, name: &TclText) -> Option<TclText> {
        match self.env.as_bytes() {
            Some(host) => {
                let value = host.get(&self.host_name(host, name)?)?;
                Some(self.decode(&value))
            }
            None => self.env.get(&unicode(name)).map(TclText::utf8),
        }
    }

    /// Set the variable `name` to `value`.
    ///
    /// # Errors
    /// [`ENCODING_ERROR`], which leaves the variable as it was.
    pub fn set(&self, name: &TclText, value: &TclText) -> Result<(), &'static str> {
        let Some(host) = self.env.as_bytes() else {
            self.env.set(&unicode(name), &unicode(value));
            return Ok(());
        };
        let (Some(key), Some(value)) = (self.encode(name), self.encode(value)) else {
            return Err(ENCODING_ERROR);
        };
        if let Some(old) = self.host_name(host, name).filter(|old| *old != key) {
            host.unset(&old);
        }
        host.set(&key, &value);
        Ok(())
    }

    /// Remove the variable `name`.
    pub fn unset(&self, name: &TclText) {
        match self.env.as_bytes() {
            Some(host) => {
                if let Some(name) = self.host_name(host, name) {
                    host.unset(&name);
                }
            }
            None => self.env.unset(&unicode(name)),
        }
    }

    /// Every variable, with its value.
    #[must_use]
    pub fn vars(&self) -> Vec<(TclText, TclText)> {
        match self.env.as_bytes().map(ByteEnv::vars) {
            Some(vars) => vars
                .iter()
                .map(|(name, value)| (self.decode(name), self.decode(value)))
                .collect(),
            None => self
                .env
                .vars()
                .into_iter()
                .map(|(name, value)| (TclText::utf8(name), TclText::utf8(value)))
                .collect(),
        }
    }
}

fn before_nul(bytes: &[u8]) -> &[u8] {
    bytes.split(|&byte| byte == 0).next().unwrap_or_default()
}

fn unicode(text: &TclText) -> String {
    let text = text.to_unicode();
    text.split('\0').next().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use tcl_platform::HostError;

    use super::*;

    #[derive(Default)]
    struct Bytes(RefCell<BTreeMap<Vec<u8>, Vec<u8>>>);

    impl ByteEnv for Bytes {
        fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
            self.0.borrow().get(key).cloned()
        }
        fn set(&self, key: &[u8], val: &[u8]) {
            self.0.borrow_mut().insert(key.to_vec(), val.to_vec());
        }
        fn unset(&self, key: &[u8]) {
            self.0.borrow_mut().remove(key);
        }
        fn vars(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
            self.0.borrow().clone().into_iter().collect()
        }
    }

    impl Env for Bytes {
        fn get(&self, _key: &str) -> Option<String> {
            None
        }
        fn set(&self, _key: &str, _val: &str) {}
        fn unset(&self, _key: &str) {}
        fn vars(&self) -> Vec<(String, String)> {
            Vec::new()
        }
        fn cwd(&self) -> Result<String, HostError> {
            Ok("/".to_owned())
        }
        fn chdir(&self, _path: &str) -> Result<(), HostError> {
            Ok(())
        }
        fn as_bytes(&self) -> Option<&dyn ByteEnv> {
            Some(self)
        }
    }

    fn text(text: &str) -> TclText {
        TclText::from(text)
    }

    #[test]
    fn a_character_the_encoding_lacks_is_a_question_mark_until_9_0() {
        let host = Bytes::default();
        let environ = |release| Environ {
            env: &host,
            encoding: Encoding::from(tcl_platform::SystemEncoding::Iso88591),
            release,
        };
        let old = environ(TclVersion::V8_6);
        assert_eq!(old.set(&text("A"), &text("\u{E9}\u{20AC}\0x")), Ok(()));
        assert_eq!(host.0.borrow()[b"A".as_slice()], b"\xE9?");
        assert_eq!(old.get(&text("A")), Some(text("\u{E9}?")));
        assert_eq!(old.set(&text("\u{20AC}"), &text("b")), Ok(()));
        assert_eq!(old.get(&text("\u{20AC}")), None);
        assert_eq!(old.get(&text("?")), Some(text("b")));
        old.unset(&text("?"));

        let new = environ(TclVersion::V9_0);
        assert_eq!(new.set(&text("A"), &text("\u{20AC}")), Err(ENCODING_ERROR));
        assert_eq!(new.get(&text("A")), Some(text("\u{E9}?")));
        assert_eq!(new.get(&text("\u{20AC}")), None);
        new.unset(&text("\u{20AC}"));
        assert_eq!(new.vars(), [(text("A"), text("\u{E9}?"))]);
    }

    #[test]
    fn a_name_that_is_no_utf_8_is_found_by_how_it_reads() {
        let host = Bytes::default();
        ByteEnv::set(&host, b"N\xFF", b"\x80");
        let environ = Environ {
            env: &host,
            encoding: Encoding::UTF8,
            release: TclVersion::V9_0,
        };
        assert_eq!(environ.get(&text("N\u{FF}")), Some(text("\u{20AC}")));
        assert_eq!(environ.set(&text("N\u{FF}"), &text("x")), Ok(()));
        assert_eq!(environ.vars(), [(text("N\u{FF}"), text("x"))]);
        environ.unset(&text("N\u{FF}"));
        assert_eq!(environ.vars(), []);
    }
}
