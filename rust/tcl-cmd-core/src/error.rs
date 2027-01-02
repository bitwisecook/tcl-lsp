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

//! [`CmdError`] — the command-level error the portable helpers return.
//!
//! A command helper computes `Result<V, CmdError>`; the per-runtime adapter maps
//! `CmdError` onto that runtime's protocol (`Completion<Value>` for the VM,
//! `interp.set_result(...) + Code` for the WASM runtime). `CmdError` is the home
//! of the **canonical Tcl error-message catalogue** — built once here rather
//! than hand-assembled per runtime — and the closed coercion / host errors
//! ([`tcl_syntax::value::ValueError`], [`tcl_platform::HostError`]) lift into it
//! with a plain `From`.

use tcl_platform::HostError;
use tcl_syntax::value::ValueError;

/// A failed Tcl command: its result message and optional structured error
/// metadata.
///
/// The shared command core owns the semantic error identity; each runtime
/// adapter publishes it through its native completion/error state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmdError {
    message: String,
    error_code: Option<String>,
    error_info: Option<Vec<u8>>,
    error_line: Option<i64>,
}

impl CmdError {
    /// A command error with the given Tcl result message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            error_code: None,
            error_info: None,
            error_line: None,
        }
    }

    /// A command error whose `-errorcode` came with 8.6.
    pub(crate) fn coded_from_8_6(
        message: impl Into<String>,
        code: &str,
        release: tcl_dialect::TclVersion,
    ) -> Self {
        if release >= tcl_dialect::TclVersion::V8_6 {
            Self::with_error_code(message, code)
        } else {
            Self::new(message)
        }
    }

    /// A command error carrying Tcl's structured `-errorcode` list.
    pub fn with_error_code(message: impl Into<String>, error_code: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            error_code: Some(error_code.into()),
            error_info: None,
            error_line: None,
        }
    }

    /// A command error carrying the already-accumulated callback error trace.
    #[must_use]
    pub fn with_error_details(
        message: impl Into<String>,
        error_code: impl Into<String>,
        error_info: Option<Vec<u8>>,
        error_line: Option<i64>,
    ) -> Self {
        Self {
            message: message.into(),
            error_code: Some(error_code.into()),
            error_info,
            error_line,
        }
    }

    /// The Tcl error message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Tcl's structured `-errorcode` list, when the command supplied one.
    #[must_use]
    pub fn error_code(&self) -> Option<&str> {
        self.error_code.as_deref()
    }

    /// Consume the error, yielding its message (what an adapter sets as the
    /// interpreter result).
    #[must_use]
    pub fn into_message(self) -> String {
        self.message
    }

    /// Consume the error, yielding its message and optional error code.
    #[must_use]
    pub fn into_parts(self) -> (String, Option<String>) {
        (self.message, self.error_code)
    }

    /// Consume the error, including any accumulated callback trace metadata.
    #[must_use]
    pub fn into_details(self) -> (String, Option<String>, Option<Vec<u8>>, Option<i64>) {
        (
            self.message,
            self.error_code,
            self.error_info,
            self.error_line,
        )
    }

    /// `wrong # args: should be "…"` — the canonical Tcl arity error.
    #[must_use]
    pub fn wrong_args(usage: &str) -> Self {
        Self::new(format!("wrong # args: should be \"{usage}\""))
    }

    /// `bad <what> "<got>": must be <choices>` — the canonical Tcl
    /// bad-option/subcommand error.
    #[must_use]
    pub fn bad_choice(what: &str, got: &str, choices: &str) -> Self {
        Self::new(format!("bad {what} \"{got}\": must be {choices}"))
    }

    /// A Tcl list syntax failure, preserving the list owner's message and
    /// structured error code.
    #[must_use]
    pub fn list(error: tcl_syntax::list::ListError, source: &str) -> Self {
        Self::with_error_code(error.full_message(source), error.error_code())
    }

    /// A failed `Tcl_GetIndexFromObj`-style lookup.
    #[must_use]
    pub fn lookup_index(message: impl Into<String>, what: &str, word: &str) -> Self {
        let code = tcl_syntax::list::join_list(["TCL", "LOOKUP", "INDEX", what, word]);
        Self::with_error_code(message, code)
    }

    /// A command argument whose shape is invalid after Tcl list parsing.
    #[must_use]
    pub fn argument_format(message: impl Into<String>) -> Self {
        Self::with_error_code(message, "TCL ARGUMENT FORMAT")
    }

    /// The release-specific wrapper for a failed regexp or regsub store.
    /// The variable spelling remains byte-exact for the runtime adapters.
    #[must_use]
    pub fn regex_variable_store_message(
        version: tcl_dialect::TclVersion,
        name: &[u8],
    ) -> Option<Vec<u8>> {
        version.regex_store_error_names_variable().then(|| {
            let mut message = b"couldn't set variable \"".to_vec();
            message.extend_from_slice(name);
            message.push(b'"');
            message
        })
    }

    /// A failed variable access, `can't <op> "<name>": <reason>`, with the
    /// code of the stage that failed (`tclVar.c`): a lookup by name sets
    /// `TCL LOOKUP VARNAME <base>`, or `TCL LOOKUP ELEMENT <key>` for an
    /// unset of an absent element, and a compiled local's names no variable;
    /// an access of a variable that was found, a compiled local scalar
    /// included, sets `TCL READ|WRITE|UNSET VARNAME`. `key` is the element
    /// word of a `base(key)` reference.
    #[must_use]
    pub fn variable(
        op: VarOp,
        base: &str,
        key: Option<&str>,
        miss: VarMiss,
        lookup: VarLookup,
    ) -> Self {
        let (message, code) =
            Self::variable_bytes(op, base.as_bytes(), key.map(str::as_bytes), miss, lookup);
        Self::with_error_code(variable_error_text(message), variable_error_text(code))
    }

    /// The message and structured code for a failed variable access, preserving
    /// a runtime's original variable-name bytes.
    #[must_use]
    pub fn variable_bytes(
        op: VarOp,
        base: &[u8],
        key: Option<&[u8]>,
        miss: VarMiss,
        lookup: VarLookup,
    ) -> (Vec<u8>, Vec<u8>) {
        let (prefix, detail) = match (miss, key) {
            (VarMiss::Constant, _) if op != VarOp::Set => (op.constant_code(), None),
            (VarMiss::NoSuchElement, Some(key)) if op == VarOp::Unset => {
                (b"TCL LOOKUP ELEMENT".as_slice(), Some(key))
            }
            (
                VarMiss::Undefined
                | VarMiss::UndefinedElement
                | VarMiss::IsArray
                | VarMiss::NoSuchElement
                | VarMiss::DetachedElement
                | VarMiss::Constant,
                _,
            ) => (op.access_code(), None),
            (VarMiss::NoSuchVariable, None) if lookup == VarLookup::Slot => {
                (op.access_code(), None)
            }
            (_, _) if lookup == VarLookup::Slot => (b"TCL LOOKUP VARNAME".as_slice(), None),
            (_, _) => (b"TCL LOOKUP VARNAME".as_slice(), Some(base)),
        };
        let mut code = prefix.to_vec();
        if let Some(detail) = detail {
            code.push(b' ');
            tcl_syntax::list::append_list_element(&mut code, detail, false);
        }
        (miss.message_bytes(op, base, key), code)
    }

    /// `could not find interpreter "<path>"`, a failed interpreter path lookup.
    #[must_use]
    pub fn interp_not_found(path: &str) -> Self {
        Self::with_error_code(
            format!("could not find interpreter \"{path}\""),
            tcl_syntax::list::join_list(["TCL", "LOOKUP", "INTERP", path]),
        )
    }

    /// A member of a shipped ensemble a safe interpreter hides.
    #[must_use]
    pub fn unsafe_ensemble_member(ensemble: &str, member: &str) -> Self {
        Self::with_error_code(
            format!("not allowed to invoke subcommand {member} of {ensemble}"),
            "TCL SAFE SUBCOMMAND",
        )
    }

    /// `yield` or `yieldto` (`verb`) outside any coroutine.
    #[must_use]
    pub fn not_in_coroutine(verb: &str) -> Self {
        Self::with_error_code(
            format!("{verb} can only be called in a coroutine"),
            "TCL COROUTINE ILLEGAL_YIELD",
        )
    }

    /// A yield across an evaluation that C runs on its own stack.
    #[must_use]
    pub fn cannot_yield() -> Self {
        Self::with_error_code("cannot yield: C stack busy", "TCL COROUTINE CANT_YIELD")
    }
}

/// The message C's `ProcessUnexpectedResult` gives a completion code that
/// nothing on the stack takes.
#[must_use]
pub fn unexpected_result_message(code: i64) -> String {
    match code {
        3 => "invoked \"break\" outside of a loop".to_owned(),
        4 => "invoked \"continue\" outside of a loop".to_owned(),
        other => format!("command returned bad code: {other}"),
    }
}

/// The operation a variable access failed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarOp {
    /// A read: `can't read`, `TCL READ`.
    Read,
    /// A write: `can't set`, `TCL WRITE`.
    Set,
    /// An unset: `can't unset`, `TCL UNSET`.
    Unset,
    /// `incr`'s own refusal: `can't incr`, `TCL WRITE`.
    Incr,
}

impl VarOp {
    const fn word(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Set => "set",
            Self::Unset => "unset",
            Self::Incr => "incr",
        }
    }

    const fn access_code(self) -> &'static [u8] {
        match self {
            Self::Read => b"TCL READ VARNAME",
            Self::Set | Self::Incr => b"TCL WRITE VARNAME",
            Self::Unset => b"TCL UNSET VARNAME",
        }
    }

    const fn constant_code(self) -> &'static [u8] {
        match self {
            Self::Read => b"TCL READ CONST",
            Self::Set | Self::Incr => b"TCL WRITE CONST",
            Self::Unset => b"TCL UNSET CONST",
        }
    }
}

/// Why a variable access failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarMiss {
    /// No variable of the name: the lookup failed.
    NoSuchVariable,
    /// The variable was found (a compiled local, a link, a traced cell)
    /// but holds no value.
    Undefined,
    /// The array holds no such element.
    NoSuchElement,
    /// The element was found (a traced cell) but holds no value.
    UndefinedElement,
    /// An alias to an element of a deleted array.
    DetachedElement,
    /// A scalar access of an array.
    IsArray,
    /// An element access of a scalar.
    NotArray,
    /// The qualified name's parent namespace does not exist.
    ParentNamespace,
    /// A write or unset of a constant (9.0), which a plain write reports as
    /// `TCL WRITE VARNAME` and `incr` and `unset` as `TCL WRITE|UNSET CONST`.
    Constant,
}

impl VarMiss {
    /// Format the failed access without changing the written name's bytes.
    #[must_use]
    pub fn message_bytes(self, op: VarOp, base: &[u8], key: Option<&[u8]>) -> Vec<u8> {
        let mut message = b"can't ".to_vec();
        message.extend_from_slice(op.word().as_bytes());
        message.extend_from_slice(b" \"");
        message.extend_from_slice(base);
        if let Some(key) = key {
            message.push(b'(');
            message.extend_from_slice(key);
            message.push(b')');
        }
        message.extend_from_slice(b"\": ");
        message.extend_from_slice(self.reason().as_bytes());
        message
    }

    /// The reason appended to a failed variable access.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NoSuchVariable | Self::Undefined => "no such variable",
            Self::NoSuchElement | Self::UndefinedElement => "no such element in array",
            Self::DetachedElement => "upvar refers to element in deleted array",
            Self::IsArray => "variable is array",
            Self::NotArray => "variable isn't array",
            Self::ParentNamespace => "parent namespace doesn't exist",
            Self::Constant => "variable is a constant",
        }
    }
}

/// How the failed access reached its variable: by name, or through a
/// compiled local slot, whose lookup error names no variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarLookup {
    /// A lookup by name.
    Name,
    /// A compiled local slot.
    Slot,
}

fn variable_error_text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).expect("variable errors add ASCII to valid UTF-8 names")
}

impl core::fmt::Display for CmdError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CmdError {}

impl From<ValueError> for CmdError {
    fn from(e: ValueError) -> Self {
        match e.error_code() {
            Some(code) => Self::with_error_code(e.message(), code),
            None => Self::new(e.message()),
        }
    }
}

impl From<HostError> for CmdError {
    fn from(e: HostError) -> Self {
        // The bare reason; contextual helpers (e.g. `open`) build the richer
        // `couldn't open "<path>": <reason>` form themselves.
        Self::new(e.reason())
    }
}

/// The error the `return` option word `name` raises under `release`: before
/// TIP 90 (8.4) `return` reads its words as `-code`, `-errorinfo` and
/// `-errorcode` pairs and refuses any other name.
#[must_use]
pub fn return_option_error(name: &[u8], release: tcl_dialect::TclVersion) -> Option<String> {
    let known = matches!(name, b"-code" | b"-errorinfo" | b"-errorcode");
    (!release.has_return_options_dictionary() && !known).then(|| {
        format!(
            "bad option \"{}\": must be -code, -errorcode, or -errorinfo",
            String::from_utf8_lossy(name)
        )
    })
}

/// The text of the `(file "PATH" line N)` frame an error leaving a sourced
/// file adds, before ` line N`: the path cut at 150 bytes, with `...` after a
/// cut from 8.5 (`Tcl_FSEvalFileEx`; 8.4's `%.150s` adds none).
#[must_use]
pub fn file_frame_text(path: &[u8], release: tcl_dialect::TclVersion) -> Vec<u8> {
    const LIMIT: usize = 150;
    let mut text = b"file \"".to_vec();
    if path.len() > LIMIT {
        text.extend_from_slice(&path[..LIMIT]);
        if release.marks_truncated_file_path() {
            text.extend_from_slice(b"...");
        }
    } else {
        text.extend_from_slice(path);
    }
    text.push(b'"');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_frame_cuts_a_long_path_as_the_release_does() {
        let long = vec![b'a'; 151];
        let cut = |release| String::from_utf8(file_frame_text(&long, release)).expect("utf-8");
        assert_eq!(
            cut(tcl_dialect::TclVersion::V8_4),
            format!("file \"{}\"", "a".repeat(150))
        );
        assert_eq!(
            cut(tcl_dialect::TclVersion::V8_5),
            format!("file \"{}...\"", "a".repeat(150))
        );
        assert_eq!(
            file_frame_text(b"x.tcl", tcl_dialect::TclVersion::V9_0),
            b"file \"x.tcl\"".to_vec()
        );
    }

    #[test]
    fn canonical_tcl_error_message_formats() {
        // The canonical Tcl error texts (`Tcl_WrongNumArgs` / bad-option).
        assert_eq!(CmdError::new("boom").message(), "boom");
        assert_eq!(
            CmdError::wrong_args("string length string").message(),
            r#"wrong # args: should be "string length string""#
        );
        assert_eq!(
            CmdError::bad_choice("option", "foo", "a, b, or c").message(),
            r#"bad option "foo": must be a, b, or c"#
        );
        // `Display` mirrors the message, and `into_message` consumes it.
        assert_eq!(
            format!("{}", CmdError::wrong_args("x")),
            r#"wrong # args: should be "x""#
        );
        assert_eq!(CmdError::new("z").into_message(), "z");
        let coded = CmdError::with_error_code("constant", "TCL UNSET CONST");
        assert_eq!(coded.error_code(), Some("TCL UNSET CONST"));
        assert_eq!(
            coded.into_parts(),
            ("constant".to_string(), Some("TCL UNSET CONST".to_string()))
        );
        assert_eq!(
            CmdError::list(tcl_syntax::list::ListError::UnmatchedBrace, "{bad").into_parts(),
            (
                "unmatched open brace in list".to_string(),
                Some("TCL VALUE LIST BRACE".to_string())
            )
        );
        assert_eq!(
            CmdError::lookup_index("bad option", "option", "two words").into_parts(),
            (
                "bad option".to_string(),
                Some("TCL LOOKUP INDEX option {two words}".to_string())
            )
        );
        assert_eq!(
            CmdError::argument_format("bad shape").error_code(),
            Some("TCL ARGUMENT FORMAT")
        );
    }

    fn assert_variable_error(
        (op, base, key, miss, lookup): (VarOp, &str, Option<&str>, VarMiss, VarLookup),
        message: &str,
        code: &str,
    ) {
        assert_eq!(
            CmdError::variable(op, base, key, miss, lookup).into_parts(),
            (message.to_owned(), Some(code.to_owned())),
            "{op:?} {base} {key:?} {miss:?} {lookup:?}"
        );
    }

    #[test]
    fn a_failed_variable_lookup_carries_a_lookup_code() {
        use VarLookup::{Name, Slot};
        use VarMiss::{NoSuchElement, NoSuchVariable, NotArray, ParentNamespace};
        use VarOp::{Read, Set, Unset};
        assert_variable_error(
            (Read, "my var", None, NoSuchVariable, Name),
            "can't read \"my var\": no such variable",
            "TCL LOOKUP VARNAME {my var}",
        );
        assert_variable_error(
            (Unset, "a", Some("z y"), NoSuchElement, Slot),
            "can't unset \"a(z y)\": no such element in array",
            "TCL LOOKUP ELEMENT {z y}",
        );
        assert_variable_error(
            (Read, "s", Some("k"), NotArray, Name),
            "can't read \"s(k)\": variable isn't array",
            "TCL LOOKUP VARNAME s",
        );
        assert_variable_error(
            (Unset, "s", Some("k"), NotArray, Slot),
            "can't unset \"s(k)\": variable isn't array",
            "TCL LOOKUP VARNAME",
        );
        assert_variable_error(
            (Set, "::n::v", Some("k"), ParentNamespace, Name),
            "can't set \"::n::v(k)\": parent namespace doesn't exist",
            "TCL LOOKUP VARNAME ::n::v",
        );
    }

    #[test]
    fn a_failed_access_of_a_found_variable_carries_its_operation_code() {
        use VarLookup::{Name, Slot};
        use VarMiss::{IsArray, NoSuchElement, Undefined, UndefinedElement};
        use VarOp::{Read, Set, Unset};
        assert_variable_error(
            (Read, "q", None, Undefined, Slot),
            "can't read \"q\": no such variable",
            "TCL READ VARNAME",
        );
        assert_variable_error(
            (Unset, "a", Some("z"), UndefinedElement, Name),
            "can't unset \"a(z)\": no such element in array",
            "TCL UNSET VARNAME",
        );
        assert_variable_error(
            (Set, "a", None, IsArray, Name),
            "can't set \"a\": variable is array",
            "TCL WRITE VARNAME",
        );
        assert_variable_error(
            (Read, "a", Some("z"), NoSuchElement, Name),
            "can't read \"a(z)\": no such element in array",
            "TCL READ VARNAME",
        );
    }

    #[test]
    fn a_constant_and_a_missing_interpreter_carry_their_codes() {
        use VarLookup::{Name, Slot};
        use VarMiss::Constant;
        use VarOp::{Incr, Set, Unset};
        assert_variable_error(
            (Set, "c", None, Constant, Name),
            "can't set \"c\": variable is a constant",
            "TCL WRITE VARNAME",
        );
        assert_variable_error(
            (Incr, "c", None, Constant, Slot),
            "can't incr \"c\": variable is a constant",
            "TCL WRITE CONST",
        );
        assert_variable_error(
            (Unset, "c", None, Constant, Name),
            "can't unset \"c\": variable is a constant",
            "TCL UNSET CONST",
        );
        assert_eq!(
            CmdError::interp_not_found("a z").into_parts(),
            (
                "could not find interpreter \"a z\"".to_owned(),
                Some("TCL LOOKUP INTERP {a z}".to_owned())
            )
        );
    }
}
