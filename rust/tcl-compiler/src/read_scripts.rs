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

//! Script text the passes over one module have already read.
//!
//! The binding walk, the caller-frame summaries and the CFG builder each read
//! the same command substitutions and procedure bodies. [`ReadScripts`] keeps
//! what depends on the text and the registry alone, so one compilation splits
//! and lowers each text once. A clone shares the tables.

use std::cell::RefCell;
use std::rc::Rc;

use rustc_hash::FxHashMap;
use tcl_lexer::LexerConfig;
use tcl_registry::CommandRegistry;

use crate::ir::{Module, ProcedureCompilation};
use crate::ir_helpers::{CommandWord, tokenise_command_words};

type SplitCommands = Rc<Vec<Vec<CommandWord>>>;

/// The modules lowered for one procedure name, by body.
type LoweredBodies = Vec<(String, Rc<Module>)>;

#[derive(Default)]
struct Tables {
    commands: RefCell<FxHashMap<String, SplitCommands>>,
    procedures: RefCell<FxHashMap<String, LoweredBodies>>,
    /// [`Module::procedure_compilation`].
    procedures_unread: bool,
}

/// The tables of one module and one registry. Never share them between
/// registries: neither key names the dialect.
#[derive(Clone, Default)]
pub(crate) struct ReadScripts(Rc<Tables>);

impl ReadScripts {
    /// Empty tables for the passes over `module`.
    pub(crate) fn of(module: &Module) -> Self {
        Self(Rc::new(Tables {
            procedures_unread: module.procedure_compilation == ProcedureCompilation::AtFirstCall,
            ..Tables::default()
        }))
    }

    /// Whether procedure bodies stay unread ([`Module::procedure_compilation`]).
    pub(crate) fn leaves_procedures_unread(&self) -> bool {
        self.0.procedures_unread
    }

    /// [`tokenise_command_words`] of `source`.
    pub(crate) fn commands(&self, source: &str, config: LexerConfig) -> SplitCommands {
        if let Some(commands) = self.0.commands.borrow().get(source) {
            return Rc::clone(commands);
        }
        let commands = Rc::new(tokenise_command_words(source, config));
        self.0
            .commands
            .borrow_mut()
            .insert(source.to_owned(), Rc::clone(&commands));
        commands
    }

    /// The module `lower` makes of `body`, the body of procedure `qname`, or
    /// `None` where the compile leaves bodies unread.
    pub(crate) fn procedure(
        &self,
        qname: &str,
        body: &str,
        registry: &CommandRegistry,
        lower: impl FnOnce(&str, &str, &CommandRegistry) -> Module,
    ) -> Option<Rc<Module>> {
        if self.leaves_procedures_unread() {
            return None;
        }
        if let Some(bodies) = self.0.procedures.borrow().get(qname)
            && let Some((_, module)) = bodies.iter().find(|(source, _)| source == body)
        {
            return Some(Rc::clone(module));
        }
        let module = Rc::new(lower(body, qname, registry));
        self.0
            .procedures
            .borrow_mut()
            .entry(qname.to_owned())
            .or_default()
            .push((body.to_owned(), Rc::clone(&module)));
        Some(module)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_text_is_split_once() {
        let read = ReadScripts::default();
        let split = |source: &str| read.commands(source, LexerConfig::default());
        let first = split("set a [b]; c {d e}");
        assert_eq!(first.len(), 2);
        assert!(Rc::ptr_eq(&first, &split("set a [b]; c {d e}")));
        assert!(!Rc::ptr_eq(&first, &split("set a [b]")));
    }

    #[test]
    fn a_body_is_lowered_once_for_each_procedure_name() {
        let registry = CommandRegistry::build_default();
        let read = ReadScripts::default();
        let mut lowered = 0;
        let mut procedure = |qname: &str, body: &str| {
            read.procedure(qname, body, &registry, |body, _, registry| {
                lowered += 1;
                crate::lowering::lower_to_ir(body, registry)
            })
            .expect("a module with its procedures")
        };
        let first = procedure("::a::p", "set x 1");
        assert!(Rc::ptr_eq(&first, &procedure("::a::p", "set x 1")));
        procedure("::b::p", "set x 1");
        procedure("::a::p", "set x 2");
        assert_eq!(lowered, 3);
    }

    #[test]
    fn a_module_with_unread_procedures_lowers_no_body() {
        let module = Module {
            procedure_compilation: ProcedureCompilation::AtFirstCall,
            ..Module::default()
        };
        let read = ReadScripts::of(&module);
        let registry = CommandRegistry::build_default();
        let body = read.procedure("::p", "set x 1", &registry, |_, _, _| unreachable!());
        assert!(body.is_none());
    }
}
