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

//! A reference body, run as the declared implementation of the command it
//! backs, where its author said it may be.
//!
//! A command a pack backs with a Tcl body says what runs when it is called. When
//! the author adds `-evaluate` to the backing, asserting that the body gives the
//! answer a real shell does under every release the pack is analysed for, and the
//! registry's scan reads the body to the end and finds only commands the bounded
//! host runs ([`tcl_registry::value_transfer::reference_body`]), the host runs it
//! too, and the analyser asks it the answer to a call whose arguments it knows.
//! The derivation is an `evaluate -implementation` the pack did not write: the
//! same declaration, the same hook body on the same host, and nothing for the
//! author to maintain beside the body.
//!
//! The assertion is the author's because the engine under the host emulates an
//! older release imperfectly, and a body that meets the difference folds a value
//! the shell does not give: nothing is derived from a body whose author did not
//! say so, as a `const_fold` hook exists only where one was written. The scan
//! stays the precondition, never the licence: an asserted body the scan refuses
//! derives nothing and draws a warning naming why.
//!
//! It runs on the merged commands, after the capability gate has taken a body
//! the package may not declare and after the load has read the files a package
//! source names, so it sees exactly the bodies that are in force. A command whose
//! author stated its evaluation — a `semantics` row, an `evaluate` statement or
//! `semantics none` — is left as written, and the assertion beside it is a
//! contradiction the warning says.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

use tcl_registry::arity::Arity;
use tcl_registry::pack_hooks::{HookInput, HookInputs};
use tcl_registry::spec::CommandSpec;
use tcl_registry::value_transfer::SemanticsDeclaration;
use tcl_registry::value_transfer::reference_body;
use tcl_registry::{BodySource, RuntimeBacking};

use super::semantics::EVALUATE_FIELD;
use super::{HookDecl, HookFamily, HookOwner, HookSource, PackCommand};
use crate::pack::{PackNotice, Severity};

/// Give each command of `commands` whose backing says its body may be evaluated,
/// and whose body the sandbox can run, a declared implementation and the hook
/// body that is its text, and say on the command's row why one asked for and not
/// given has none.
pub(crate) fn derive_implementations(commands: &mut [PackCommand], notices: &mut Vec<PackNotice>) {
    for command in commands {
        if let Some(why) = derive(command) {
            notices.push(PackNotice {
                subject: None,
                path: command.file.clone(),
                line: command.line,
                context: format!("command {}", command.spec.name),
                message: format!(
                    "`-evaluate` asks for the reference body to be run as an implementation at \
                     analysis time, and it is not: {why}"
                ),
                severity: Severity::Warning,
            });
        }
    }
}

/// The reason `command` has no derived implementation although its author asked
/// for one. Nothing is said of a command whose author did not ask, or whose body
/// is not in hand (a package source the load could not read has said so).
fn derive(command: &mut PackCommand) -> Option<String> {
    let spec = command.spec;
    if !spec.runtime_backing.evaluates() {
        return None;
    }
    let text = match spec.runtime_backing {
        RuntimeBacking::TclBody {
            source: BodySource::PackText { text },
            ..
        } => text,
        RuntimeBacking::TclBody {
            source: BodySource::PackageSource { .. },
            ..
        } => command.reference_text.as_deref()?,
        _ => return None,
    };
    // Whatever the author said of the command's evaluation — a `semantics` row,
    // an `evaluate` statement, `semantics none` — is the command's declaration.
    if !matches!(spec.semantics, SemanticsDeclaration::Inherited) {
        return Some(
            "the command states its own evaluation, which the reference body does not replace"
                .to_owned(),
        );
    }
    if !spec.subcommands.is_empty() || !spec.command_forms.is_empty() {
        return Some(
            "the command has subcommands or forms, which a body written for the whole command \
             does not index"
                .to_owned(),
        );
    }
    let (implementation, hook) = match reference_body::derive(spec.name, text, &|name| {
        tcl_registry::default_registry().get(name)
    }) {
        Ok(derived) => derived,
        Err(why) => return Some(why.to_string()),
    };
    let parameters = u16::try_from(hook.params.len()).unwrap_or(u16::MAX);
    if spec.arity != Arity::exact(parameters) || !spec.arity_windows.is_empty() {
        return Some(format!(
            "the body takes {parameters} parameter(s) and the command declares another arity: a \
             call the declaration admits would be answered by a body that was never given its \
             arguments"
        ));
    }
    command.spec = with_semantics(
        spec,
        SemanticsDeclaration::Declared(implementation.declared),
    );
    command.hooks.push(HookDecl {
        owner: HookOwner::Command,
        field: EVALUATE_FIELD,
        family: HookFamily::Evaluate,
        source: HookSource::Body {
            params: hook.params,
            body: hook.body,
            // The body reads its declared inputs, which arrive as the call's
            // words, as an `evaluate -implementation` body does.
            inputs: HookInputs::declared([HookInput::Words]),
        },
        line: command.line,
        row: None,
    });
    None
}

/// `spec` with `declaration` as its semantics, leaked once per spec and
/// declaration.
///
/// Keyed by address, as the capability gate's clones are: every spec a
/// [`PackCommand`] holds is `'static`, so its address is its identity, and a load
/// that finds the same pack again finds the same clone.
fn with_semantics(
    spec: &'static CommandSpec,
    declaration: SemanticsDeclaration,
) -> &'static CommandSpec {
    type Memo = HashMap<(usize, usize), &'static CommandSpec>;
    static CLONES: OnceLock<Mutex<Memo>> = OnceLock::new();
    let SemanticsDeclaration::Declared(declared) = declaration else {
        unreachable!("only a declared implementation is derived");
    };
    let key = (
        std::ptr::from_ref(spec).addr(),
        std::ptr::from_ref(declared).cast::<()>().addr(),
    );
    let mut memo = CLONES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(done) = memo.get(&key) {
        return done;
    }
    let mut clone = spec.clone();
    clone.semantics = declaration;
    let leaked: &'static CommandSpec = Box::leak(Box::new(clone));
    memo.insert(key, leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use tcl_registry::value_transfer::reference_body;

    /// The registry's scan, the hook host's sandbox and the loader's record of it
    /// name the same commands: a body the scan reads is one the host runs, and a
    /// command the host gains is a decision the scan's author makes.
    #[test]
    fn the_scans_whitelist_is_the_hosts() {
        assert_eq!(
            reference_body::SANDBOX_WORDS,
            tcl_spec_hooks::SANDBOX_COMMANDS
        );
        assert_eq!(
            super::super::SANDBOX_COMMANDS,
            tcl_spec_hooks::SANDBOX_COMMANDS
        );
        assert_eq!(
            super::super::PACK_EVAL_EXTRA_COMMANDS,
            tcl_spec_hooks::pack_eval::PACK_EVAL_EXTRA_COMMANDS
        );
    }

    /// The static reader and the interpreter's unknown handler deny the same
    /// words, by their written spelling, and nothing a pack program is given.
    #[test]
    fn denials_name_their_axis_by_written_spelling() {
        use super::super::{PACK_EVAL_EXTRA_COMMANDS, denied_axis};
        assert_eq!(denied_axis(":clock"), None);
        assert_eq!(denied_axis("::::clock"), Some("clock/time"));
        assert_eq!(denied_axis("other::clock"), None);
        assert_eq!(denied_axis("::tcl::mathfunc::rand"), Some("randomness"));
        for denied in [
            "open", "exec", "source", "socket", "after", "interp", "info",
        ] {
            assert!(!PACK_EVAL_EXTRA_COMMANDS.contains(&denied));
            assert!(denied_axis(denied).is_some(), "{denied} must name an axis");
        }
    }
}
