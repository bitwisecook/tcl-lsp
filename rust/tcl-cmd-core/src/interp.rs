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

//! Shared arguments, evaluation state and diagnostics of the `interp` command.

use tcl_dialect::TclVersion;

use crate::{CmdError, prefix::OptionTable};

/// The error for an alias `name` that does not exist, in interpreter `path`
/// where the command names one (`interp target`).
#[must_use]
pub fn alias_not_found(name: &[u8], path: Option<&[u8]>) -> CmdError {
    let mut message = [b"alias \"", name, b"\""].concat();
    if let Some(path) = path {
        message.extend_from_slice(&[b" in path \"", path, b"\""].concat());
    }
    message.extend_from_slice(b" not found");
    CmdError::lookup(message, "ALIAS", name)
}

/// `interp delete`'s refusal of the interpreter running it.
#[must_use]
pub fn delete_self_error() -> CmdError {
    CmdError::with_error_code(
        "cannot delete the current interpreter",
        "TCL OPERATION INTERP DELETESELF",
    )
}

/// A safe interpreter's refusal of an operation, with C's `message`.
#[must_use]
pub fn unsafe_operation(message: &str) -> CmdError {
    CmdError::with_error_code(message, "TCL OPERATION INTERP UNSAFE")
}

/// A safe interpreter's refusal to change a recursion limit.
#[must_use]
pub fn safe_recursion_limit_error() -> CmdError {
    unsafe_operation("permission denied: safe interpreters cannot change recursion limit")
}

/// The operands of `$child alias`, as each release's usage text spells them.
#[must_use]
pub fn child_alias_usage(version: TclVersion) -> &'static [u8] {
    if version < TclVersion::V8_6 {
        b"alias aliasName ?targetName? ?args..?"
    } else {
        b"alias aliasName ?targetName? ?arg ...?"
    }
}

/// Read the optional leading switches and leave the path and result words.
///
/// # Errors
/// Returns the Tcl lookup or arity error for invalid arguments.
pub fn cancel_arguments<T>(
    mut words: &[T],
    bytes: impl Fn(&T) -> &[u8],
) -> Result<(bool, &[T]), CmdError> {
    const OPTIONS: OptionTable<'static> = OptionTable::abbreviating("option", &["-unwind", "--"]);
    let mut unwind = false;
    while let Some((word, rest)) = words.split_first() {
        let word = bytes(word);
        if word.first() != Some(&b'-') {
            break;
        }
        let option = OPTIONS.index_of_cmd(word)?;
        words = rest;
        if option == 1 {
            break;
        }
        unwind = true;
    }
    if words.len() > 2 {
        return Err(CmdError::wrong_args(
            "interp cancel ?-unwind? ?--? ?path? ?result?",
        ));
    }
    Ok((unwind, words))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CancelMode {
    Once,
    Unwind,
    /// The evaluation outran a limit, which no script catches.
    Limit,
}

/// The pending cancellation and its last explicit result, owned by one interpreter.
#[derive(Default)]
pub struct Cancellation {
    mode: Option<CancelMode>,
    message: Vec<u8>,
    limit_code: Vec<u8>,
}

impl Cancellation {
    /// Unwind the running evaluation because it outran a limit.
    pub fn exceed_limit(&mut self, message: Vec<u8>, error_code: Vec<u8>) {
        self.mode = Some(CancelMode::Limit);
        self.message = message;
        self.limit_code = error_code;
    }

    /// The limit was changed, so the evaluation goes on.
    pub fn lift_limit(&mut self) {
        if self.mode == Some(CancelMode::Limit) {
            self.reset();
        }
    }

    /// Mark this interpreter canceled with a new result.
    pub fn request(&mut self, unwind: bool, message: Vec<u8>) {
        self.message = message;
        self.mark(unwind);
    }

    /// Propagate a cancellation to a descendant with its own cancellation result.
    pub fn mark(&mut self, unwind: bool) {
        if unwind {
            self.mode = Some(CancelMode::Unwind);
        } else if self.mode.is_none() {
            self.mode = Some(CancelMode::Once);
        }
    }

    /// Consume an ordinary cancellation while preserving an existing exception.
    pub fn discard_once(&mut self) {
        if self.mode == Some(CancelMode::Once) {
            self.reset();
        }
    }

    /// An exceptional bytecode completion skips its handler while canceled,
    /// preserving the existing result and consuming an ordinary cancellation.
    pub fn skip_exception_handler(&mut self) -> bool {
        let canceled = self.mode.is_some();
        self.discard_once();
        canceled
    }

    /// Whether a cancellation continues across evaluation boundaries.
    #[must_use]
    pub fn is_unwinding(&self) -> bool {
        matches!(self.mode, Some(CancelMode::Unwind | CancelMode::Limit))
    }

    /// Clear the flags at an idle interpreter boundary.
    pub fn reset(&mut self) {
        self.mode = None;
    }

    /// Clear cancellation when an evaluation that started finishes at depth zero.
    pub fn finish_evaluation(&mut self, returned_to_idle: bool) {
        if returned_to_idle {
            self.reset();
        }
    }

    /// Read the cancellation error, consuming the one-shot flag when appropriate.
    pub fn error(&mut self) -> Option<(&[u8], Vec<u8>)> {
        let (default, mut error_code) = match self.mode? {
            CancelMode::Limit => return Some((&self.message, self.limit_code.clone())),
            CancelMode::Once => {
                self.mode = None;
                (b"eval canceled".as_slice(), b"TCL CANCEL ICANCEL ".to_vec())
            }
            CancelMode::Unwind => (b"eval unwound".as_slice(), b"TCL CANCEL IUNWIND ".to_vec()),
        };
        let message = if self.message.is_empty() {
            default
        } else {
            &self.message
        };
        tcl_syntax::list::append_list_element(&mut error_code, message, false);
        Some((message, error_code))
    }
}

/// The return options a safe interpreter does not get with an error from a
/// trusted one, where the release withholds them.
pub const TRACEBACK_OPTIONS: [&[u8]; 3] = [b"-errorinfo", b"-errorstack", b"-errorline"];

/// The text of the `("interp eval" body line N)` frame `Tcl_TransferResult`
/// adds from 8.6 to an error a child raised past its script's first line,
/// before ` line N`. None follows a frame that names a line already.
#[must_use]
pub fn child_error_frame(
    release: tcl_dialect::TclVersion,
    line: u32,
    error_info: &[u8],
) -> Option<&'static [u8]> {
    let named = error_info.last().is_none_or(|&last| last == b')');
    (release >= tcl_dialect::TclVersion::V8_6 && line > 1 && !named)
        .then_some(b"\"interp eval\" body".as_slice())
}

/// The `errorInfo` text 8.4 adds for a hidden command that failed, where later
/// releases log the call as any other: the words joined as they are, with the
/// whole text cut at 100 bytes (`TclObjInvoke`).
#[must_use]
pub fn hidden_invocation_frame(in_progress: bool, words: &[&[u8]]) -> Vec<u8> {
    const LIMIT: usize = 100;
    let mut text = if in_progress {
        b"\n    invoked from within\n\"".to_vec()
    } else {
        b"\n    while invoking\n\"".to_vec()
    };
    for (index, word) in words.iter().enumerate() {
        if index > 0 {
            text.push(b' ');
        }
        text.extend_from_slice(word);
        if text.len() > LIMIT {
            let mut end = LIMIT;
            while text[end] & 0xC0 == 0x80 {
                end -= 1;
            }
            text.truncate(end);
            text.extend_from_slice(b"...");
            break;
        }
    }
    text.push(b'"');
    text
}
