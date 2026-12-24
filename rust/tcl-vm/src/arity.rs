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
//! Argument-count errors as the script made the call. The error that starts one
//! is kept beside its completion until a command logs it, so that the aliases,
//! ensembles and forwards the call went through can word it for their caller.

use tcl_registry::usage::{ArityError, compiler_words_arity_error, procedure_rest};
use tcl_runtime_api::{Code, Completion};

use crate::command::{ProcDef, opt_get};
use crate::interp::{Vm, err};
use crate::value::Value;

/// A compiled call that names its command by a literal word.
#[derive(Clone, Copy)]
pub(crate) struct LiteralCall {
    /// The call is part of a procedure's own code.
    pub(crate) in_procedure: bool,
}

pub(crate) fn texts(words: &[Value]) -> Vec<String> {
    words.iter().map(|word| word.to_str().to_string()).collect()
}

impl Vm {
    /// Raise `error`, which the commands the call went through may reword.
    pub(crate) fn raise_arity_error(&mut self, error: ArityError) -> Completion<Value> {
        let completion = err(error.message(self.runtime_version()));
        self.arity_error = Some(Box::new(error));
        completion
    }

    /// What the builtin `name` answered. Its own argument-count error names
    /// the command as it was called, `literally` where the release compiled a
    /// call by a literal word.
    pub(crate) fn builtin_answer(
        &mut self,
        name: &str,
        args: &[Value],
        literally: Option<LiteralCall>,
        mut completion: Completion<Value>,
    ) -> Completion<Value> {
        // An error with a trace is of a command this one evaluated.
        if completion.code != Code::Error
            || self.error_info_value().is_some()
            || opt_get(&completion.options, "-errorinfo").is_some()
        {
            return completion;
        }
        let message = completion.result.to_str();
        if !message.starts_with("wrong # args: should be \"") {
            return completion;
        }
        let Some(canonical) = self
            .resolve_command_fqn(self.current_ns(), name)
            .and_then(|key| self.builtin_identity_for_key(&key))
        else {
            return completion;
        };
        let release = self.runtime_version();
        // `my` runs a method, whose own error this can be.
        if self
            .arity_error
            .as_ref()
            .is_some_and(|error| error.message(release) == *message)
        {
            return completion;
        }
        let compiler_words_it = literally
            .is_some_and(|call| compiler_words_arity_error(&canonical, release, call.in_procedure));
        let called = if compiler_words_it {
            canonical.trim_start_matches("::")
        } else {
            name
        };
        let mut words = vec![called.to_owned()];
        words.extend(texts(args));
        if let Some(error) = ArityError::of_builtin(&message, &canonical, &words, release) {
            completion.result = Value::string(error.message(release));
            self.arity_error = Some(Box::new(error));
        }
        completion
    }

    /// What a call answered that a command made by putting `inserted` words in
    /// place of its caller's words `removed`.
    pub(crate) fn redirected_answer(
        &mut self,
        removed: Vec<String>,
        inserted: usize,
        mut completion: Completion<Value>,
    ) -> Completion<Value> {
        if completion.code != Code::Error {
            return completion;
        }
        let release = self.runtime_version();
        if let Some(error) = self.arity_error.take()
            && error.message(release) == *completion.result.to_str()
        {
            let error = error.redirected(removed, inserted);
            completion.result = Value::string(error.message(release));
            self.arity_error = Some(Box::new(error));
        }
        completion
    }

    /// What the target of the alias `alias` answered, `inserted` words of the
    /// call being the alias's own.
    pub(crate) fn alias_answer(
        &mut self,
        alias: &str,
        inserted: usize,
        completion: Completion<Value>,
    ) -> Completion<Value> {
        if self.runtime_version() == tcl_dialect::TclVersion::V8_4 {
            return completion;
        }
        self.redirected_answer(vec![alias.to_owned()], inserted, completion)
    }

    /// The argument-count error of calling `proc`, as `invoked`, with `count`
    /// arguments.
    pub(crate) fn procedure_arity_error(
        &mut self,
        proc: &ProcDef,
        invoked: &str,
        count: usize,
    ) -> Option<Completion<Value>> {
        let formals = &proc.params[..proc.params.len() - usize::from(proc.has_args)];
        let required = formals.iter().rposition(|formal| formal.default.is_none());
        if required.is_none_or(|last| last < count) && (proc.has_args || count <= formals.len()) {
            return None;
        }
        let lambda = proc.lambda_term.is_some();
        // A method's name follows its object's, `obj method`.
        let mut called = match proc.usage_name.as_deref() {
            Some(_) if lambda => vec!["lambdaExpr".to_owned()],
            Some(name) => name.split(' ').map(str::to_owned).collect(),
            // Quoted by the procedure itself, until the message quotes it.
            None if self.runtime_version() < tcl_dialect::TclVersion::V9_0 => {
                vec![tcl_syntax::list::list_element(invoked)]
            }
            None => vec![invoked.to_owned()],
        };
        called.extend(formals.iter().map(|formal| match formal.default {
            Some(_) => format!("?{}?", formal.name),
            None => formal.name.clone(),
        }));
        let rest = if proc.has_args {
            procedure_rest(self.runtime_version())
        } else {
            ""
        };
        let mut error = ArityError::new(called, rest);
        if lambda {
            let apply = proc
                .call_identity
                .as_ref()
                .and_then(|words| words.first())
                .map_or_else(|| "apply".to_owned(), |word| word.to_str().to_string());
            error = error.redirected(vec![apply], 0);
        }
        Some(self.raise_arity_error(error))
    }
}
