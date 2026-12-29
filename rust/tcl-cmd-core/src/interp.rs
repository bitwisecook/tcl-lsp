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

//! Shared state, arguments and refusals of the `interp` command.

use std::collections::HashMap;

use tcl_dialect::TclVersion;

use crate::{CmdError, namespace::TclStringHashOrder, prefix::OptionTable};

/// An operation C refuses to a script running in a safe interpreter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsafeOperation {
    /// `interp hide`.
    Hide,
    /// `interp expose`.
    Expose,
    /// `interp invokehidden`.
    InvokeHidden,
    /// `interp marktrusted`.
    MarkTrusted,
    /// `interp recursionlimit` with a new limit.
    RecursionLimit,
}

impl UnsafeOperation {
    /// The refusal a safe interpreter gets.
    #[must_use]
    pub fn refusal(self) -> CmdError {
        let message = match self {
            Self::Hide => "permission denied: safe interpreter cannot hide commands",
            Self::Expose => "permission denied: safe interpreter cannot expose commands",
            Self::InvokeHidden => "not allowed to invoke hidden commands from safe interpreter",
            Self::MarkTrusted => "permission denied: safe interpreter cannot mark trusted",
            Self::RecursionLimit => {
                "permission denied: safe interpreters cannot change recursion limit"
            }
        };
        operation_error(message, "UNSAFE")
    }
}

/// `interp limit` on the interpreter that runs it.
#[must_use]
pub fn limits_inaccessible() -> CmdError {
    operation_error("limits on current interpreter inaccessible", "SELF")
}

/// `interp delete {}`.
#[must_use]
pub fn delete_self() -> CmdError {
    operation_error("cannot delete the current interpreter", "DELETESELF")
}

/// `interp target` for a name the interpreter at `path` has no alias under.
#[must_use]
pub fn target_alias_not_found(alias: &str, path: &str) -> CmdError {
    CmdError::with_error_code(
        format!("alias \"{alias}\" in path \"{path}\" not found"),
        tcl_syntax::list::join_list(["TCL", "LOOKUP", "ALIAS", alias]),
    )
}

/// `interp target` for an alias whose target the caller cannot name.
#[must_use]
pub fn target_not_descendant(alias: &str, path: &str) -> CmdError {
    operation_error(
        format!("target interpreter for alias \"{alias}\" in path \"{path}\" is not my descendant"),
        "TARGETSHROUDED",
    )
}

/// An `interp limit` value outside its option's range.
#[must_use]
pub fn bad_limit_value(message: &str) -> CmdError {
    operation_error(message, "BADVALUE")
}

/// A negative `interp limit … time` value for `unit`.
#[must_use]
pub fn negative_time_limit(unit: &str, release: TclVersion) -> CmdError {
    let requirement = if release < TclVersion::V9_0 {
        "at least 0"
    } else {
        "non-negative"
    };
    bad_limit_value(&format!("{unit} must be {requirement}"))
}

/// The operands `interp limit` and `$child limit` print after the path.
#[must_use]
pub fn limit_operands(release: TclVersion) -> &'static str {
    if release < TclVersion::V8_6 {
        "limitType ?options?"
    } else {
        "limitType ?-option value ...?"
    }
}

/// The operands both forms of `interp limit` print after the limit type.
#[must_use]
pub fn limit_option_operands(release: TclVersion) -> &'static str {
    if release < TclVersion::V8_6 {
        "?-option? ?value? ?-option value ...?"
    } else {
        "?-option value ...?"
    }
}

/// The operands `interp invokehidden` and `$child invokehidden` print after
/// the path.
#[must_use]
pub fn invokehidden_operands(release: TclVersion) -> &'static str {
    if release < TclVersion::V8_5 {
        "?-global? ?--? cmd ?arg ..?"
    } else {
        "?-namespace ns? ?-global? ?--? cmd ?arg ..?"
    }
}

/// The body the frame of [`child_error_needs_frame`] names.
pub const CHILD_BODY: &str = "interp eval";

/// Whether an error handed from one interpreter to another gets an
/// `("interp eval" body line N)` frame (`Tcl_TransferResult` from 8.6): one
/// raised past its script's first line, whose trace does not end in a frame
/// that names a line already.
#[must_use]
pub fn child_error_needs_frame(release: TclVersion, line: u32, error_info: &[u8]) -> bool {
    release >= TclVersion::V8_6 && line > 1 && !matches!(error_info.last(), None | Some(b')'))
}

/// The `errorInfo` frame Tcl 8.4 adds for a hidden command of `words` whose
/// error was not logged yet (`TclObjInvoke`), `started` when the trace has a
/// frame already. The words stand unquoted, and the frame is cut at 100 bytes.
/// Later releases log the command as any other, its words a list.
#[must_use]
pub fn hidden_command_frame_8_4<W: AsRef<[u8]>>(words: &[W], started: bool) -> Vec<u8> {
    let mut frame = if started {
        b"\n    invoked from within\n\"".to_vec()
    } else {
        b"\n    while invoking\n\"".to_vec()
    };
    for (index, word) in words.iter().enumerate() {
        if index > 0 {
            frame.push(b' ');
        }
        frame.extend_from_slice(word.as_ref());
        if frame.len() > 100 {
            let mut end = 100;
            while frame[end] & 0xC0 == 0x80 {
                end -= 1;
            }
            frame.truncate(end);
            frame.extend_from_slice(b"...");
            break;
        }
    }
    frame.push(b'"');
    frame
}

/// The operands of `interp share` and `interp transfer`.
#[must_use]
pub fn pass_channel_operands(release: TclVersion) -> &'static str {
    if release < TclVersion::V9_0 {
        "srcPath channelId destPath"
    } else {
        "srcPath channel destPath"
    }
}

/// `interp expose` under a qualified name.
#[must_use]
pub fn expose_to_namespace(release: TclVersion) -> CmdError {
    let cannot = if release < TclVersion::V8_5 {
        "can not"
    } else {
        "cannot"
    };
    CmdError::with_error_code(
        format!("{cannot} expose to a namespace (use expose to toplevel, then rename)"),
        "TCL EXPOSE NON_GLOBAL",
    )
}

pub(crate) fn operation_error(message: impl Into<String>, reason: &str) -> CmdError {
    CmdError::with_error_code(message, format!("TCL OPERATION INTERP {reason}"))
}

/// One interpreter's children by name, listed in the order of C's
/// `childTable`.
#[derive(Clone, Debug)]
pub struct ChildTable<T> {
    children: HashMap<Vec<u8>, T>,
    order: TclStringHashOrder,
}

impl<T> Default for ChildTable<T> {
    fn default() -> Self {
        Self {
            children: HashMap::new(),
            order: TclStringHashOrder::default(),
        }
    }
}

impl<T> ChildTable<T> {
    /// The child called `name`.
    #[must_use]
    pub fn get(&self, name: &[u8]) -> Option<&T> {
        self.children.get(name)
    }

    /// Add a child, replacing any other of that name.
    pub fn insert(&mut self, name: &[u8], child: T) {
        self.order.insert(name);
        self.children.insert(name.to_vec(), child);
    }

    /// Remove the child called `name`.
    pub fn remove(&mut self, name: &[u8]) -> Option<T> {
        self.order.remove(name);
        self.children.remove(name)
    }

    /// The names, in `interp children` order.
    #[must_use]
    pub fn names(&self) -> Vec<Vec<u8>> {
        self.order.keys().into_iter().map(<[u8]>::to_vec).collect()
    }

    /// The names and children, unordered.
    pub fn iter(&self) -> impl Iterator<Item = (&[u8], &T)> {
        self.children
            .iter()
            .map(|(name, child)| (name.as_slice(), child))
    }

    /// The children, unordered.
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.children.values()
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
    Limit,
    Rewind,
}

/// The pending cancellation and its last explicit result, owned by one interpreter.
#[derive(Default)]
pub struct Cancellation {
    mode: Option<CancelMode>,
    message: Vec<u8>,
    limit_code: &'static str,
    rewinding: bool,
}

impl Cancellation {
    /// The state in which a deleted coroutine unwinds: nothing catches an
    /// error, and [`Self::stop_rewinding`] ends what still runs.
    #[must_use]
    pub fn rewinding() -> Self {
        Self {
            rewinding: true,
            ..Self::default()
        }
    }

    /// Whether this is the state of a deleted coroutine that unwinds.
    #[must_use]
    pub const fn is_rewinding(&self) -> bool {
        self.rewinding
    }

    /// The deleted coroutine reached a command that C Tcl invokes, which fails
    /// with an empty message.
    pub fn stop_rewinding(&mut self) {
        self.mode = Some(CancelMode::Rewind);
    }

    /// Unwind the running evaluation because it outran a limit.
    pub fn exceed_limit(&mut self, message: &str, error_code: &'static str) {
        self.mode = Some(CancelMode::Limit);
        self.message = message.as_bytes().to_vec();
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
        let canceled = self.rewinding || self.mode.is_some();
        self.discard_once();
        canceled
    }

    /// Whether a cancellation continues across evaluation boundaries.
    #[must_use]
    pub fn is_unwinding(&self) -> bool {
        self.rewinding || matches!(self.mode, Some(CancelMode::Unwind | CancelMode::Limit))
    }

    /// Clear the flags at an idle interpreter boundary.
    pub fn reset(&mut self) {
        if self.mode != Some(CancelMode::Rewind) {
            self.mode = None;
        }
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
            CancelMode::Limit => {
                return Some((&self.message, self.limit_code.as_bytes().to_vec()));
            }
            CancelMode::Rewind => return Some((b"", b"NONE".to_vec())),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_8_4_frame_of_a_hidden_command_is_cut_at_a_character() {
        assert_eq!(
            hidden_command_frame_8_4(&["f", "a b", ""], false),
            b"\n    while invoking\n\"f a b \""
        );
        let word = "\u{e9}".repeat(60);
        let frame = hidden_command_frame_8_4(&["f", &word, "x"], true);
        let text = String::from_utf8(frame).expect("cut between characters");
        assert!(text.starts_with("\n    invoked from within\n\"f \u{e9}"));
        assert!(text.ends_with("\u{e9}...\""));
        assert!(text.len() <= 104);
    }

    #[test]
    fn children_list_in_hash_order() {
        let mut table = ChildTable::default();
        for name in ["b", "x y"] {
            table.insert(name.as_bytes(), ());
        }
        assert_eq!(table.names(), [b"x y".to_vec(), b"b".to_vec()]);
        table.insert(b"nope", ());
        assert_eq!(
            table.names(),
            [b"x y".to_vec(), b"nope".to_vec(), b"b".to_vec()]
        );
        assert_eq!(table.remove(b"x y"), Some(()));
        assert_eq!(table.names(), [b"nope".to_vec(), b"b".to_vec()]);
    }

    #[test]
    fn refusals_carry_the_operation_code() {
        assert_eq!(
            UnsafeOperation::Hide.refusal().into_parts(),
            (
                "permission denied: safe interpreter cannot hide commands".to_owned(),
                Some("TCL OPERATION INTERP UNSAFE".to_owned())
            )
        );
        assert_eq!(
            target_alias_not_found("a b", "p").into_parts().1,
            Some("TCL LOOKUP ALIAS {a b}".to_owned())
        );
    }
}
