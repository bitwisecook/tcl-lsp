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
//! is kept with the exception until a command logs it, so that the aliases,
//! ensembles and forwards the call went through can word it for their caller.

use tcl_dialect::TclVersion;
use tcl_registry::usage::{
    names_itself_compiled, procedure_rest, subcommand_operands, ArityError, CompiledCall,
};

use crate::interp::{obj_bytes, Code, Interp, Param};
use crate::obj::TclObj;

/// How the command words of a procedure-like call divide.
pub enum UsageWords {
    /// One word, a procedure's name.
    Name,
    /// A method's `obj method`.
    Method,
    /// `apply`, called by this name.
    Lambda(Vec<u8>),
}

fn text(word: &[u8]) -> String {
    String::from_utf8_lossy(word).into_owned()
}

/// Words put in place of those a caller wrote (C's `TclInitRewriteEnsemble`).
pub(crate) struct Rewrite {
    source: Vec<String>,
    inserted: usize,
}

impl Rewrite {
    /// `inserted` words of a command that stand for the caller's words `source`.
    pub(crate) fn new<T: AsRef<[u8]>>(source: &[T], inserted: usize) -> Self {
        Self {
            source: source.iter().map(|word| text(word.as_ref())).collect(),
            inserted,
        }
    }
}

/// Give the member that the ensemble call `last` found its full name where the
/// callers in `rewrites` wrote it.
pub(crate) fn spell_member(rewrites: &mut [Rewrite], last: &Rewrite) {
    let Some(member) = last.source.last().filter(|_| last.source.len() > 1) else {
        return;
    };
    let mut places = Vec::new();
    tcl_cmd_core::ensemble::trace_written_word(
        rewrites.iter().map(|it| (it.source.len(), it.inserted)),
        last.source.len() - 1,
        |rewrite, word| places.push((rewrite, word)),
    );
    for (rewrite, word) in places {
        rewrites[rewrite].source[word].clone_from(member);
    }
}

impl Interp {
    /// Raise `error`, which the commands the call went through may reword.
    pub(crate) fn raise_arity_error(&mut self, error: ArityError) -> Code {
        let message = error.message(self.runtime_version());
        let code = self.set_error(message.as_bytes());
        self.keep_arity_error(error);
        code
    }

    /// What a builtin called as `argv` answered. Its own argument-count error
    /// names the command as it was called.
    pub(crate) fn builtin_answer(&mut self, argv: &[*mut TclObj], code: Code) -> Code {
        if code != Code::Error || !self.error_is_unlogged() {
            return code;
        }
        if self.has_arity_error() {
            return code;
        }
        let message = self.result_bytes();
        if !message.starts_with(b"wrong # args: should be \"") {
            return code;
        }
        let mut words: Vec<String> = argv.iter().map(|&word| text(&obj_bytes(word))).collect();
        let Some(canonical) = self.registered_builtin_name(&obj_bytes(argv[0])) else {
            return code;
        };
        let canonical = text(&canonical);
        let release = self.runtime_version();
        let call = match (self.calls_by_compiled_literal(argv), self.compiles_locals()) {
            (false, _) => CompiledCall::No,
            (true, false) => CompiledCall::InScript,
            (true, true) => CompiledCall::InProcedure,
        };
        if names_itself_compiled(&canonical, call, release) {
            words[0] = canonical.trim_start_matches("::").to_owned();
        }
        if let Some(error) = ArityError::of_builtin(&text(&message), &canonical, &words, release) {
            self.set_result_bytes(error.message(release).as_bytes());
            self.keep_arity_error(error);
        }
        code
    }

    /// What the command that `rewrites`, outermost first, made answered.
    pub(crate) fn rewritten_answer(&mut self, rewrites: Vec<Rewrite>, code: Code) -> Code {
        if rewrites.is_empty() || code != Code::Error {
            return code;
        }
        if let Some(error) = self.take_arity_error() {
            let error = rewrites.into_iter().rev().fold(*error, |error, rewrite| {
                error.redirected(rewrite.source, rewrite.inserted)
            });
            self.set_result_bytes(error.message(self.runtime_version()).as_bytes());
            self.keep_arity_error(error);
        }
        code
    }

    /// An ensemble called without a subcommand.
    pub(crate) fn ensemble_wrong_args(
        &mut self,
        name: *mut TclObj,
        parameters: &[Vec<u8>],
    ) -> Code {
        let mut operands: Vec<String> = parameters
            .iter()
            .map(|word| tcl_syntax::list::list_element(&text(word)))
            .collect();
        operands.push(subcommand_operands(self.runtime_version()).to_owned());
        self.raise_arity_error(ArityError::new(
            vec![text(&obj_bytes(name))],
            &operands.join(" "),
        ))
    }

    /// A procedure, lambda or method called with a number of arguments that
    /// does not fit `params`.
    pub(crate) fn procedure_wrong_args(
        &mut self,
        called: &[u8],
        params: &[Param],
        words: &UsageWords,
    ) -> Code {
        let called = text(called);
        let mut called: Vec<String> = match words {
            // Quoted by the procedure itself, until the message quotes it.
            UsageWords::Name if self.runtime_version() < TclVersion::V9_0 => {
                vec![tcl_syntax::list::list_element(&called)]
            }
            UsageWords::Name => vec![called],
            UsageWords::Method => called.split(' ').map(str::to_owned).collect(),
            UsageWords::Lambda(_) => vec!["lambdaExpr".to_owned()],
        };
        let (formals, rest) = match params.split_last() {
            Some((last, formals)) if last.name == b"args" => {
                (formals, procedure_rest(self.runtime_version()))
            }
            _ => (params, ""),
        };
        called.extend(formals.iter().map(|formal| {
            let name = text(&formal.name);
            if formal.default.is_some() {
                format!("?{name}?")
            } else {
                name
            }
        }));
        let mut error = ArityError::new(called, rest);
        if let UsageWords::Lambda(apply) = words {
            error = error.redirected(vec![text(apply)], 0);
        }
        self.raise_arity_error(error)
    }
}
