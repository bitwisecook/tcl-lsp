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

//! Facts every dispatch site of one diagnostic pass shares, built on first use.
//!
//! A file with N dispatches asks about the same few functions and classes N
//! times, so each function's assignments and each class's properties are read
//! once (#2965).

use std::cell::RefCell;
use std::rc::Rc;

use rustc_hash::FxHashMap;
use tcl_binding::command_binding::ir::{Module, Statement};
use tcl_registry::model::ContextRegistry;
use tcl_source::words::WordExpr;
use tcl_unit::api::FunctionUnit;

use super::factory_objects::statement_assignments;
use super::properties::PropertyOptions;

/// The words one variable is assigned in its frame, in statement order.
#[derive(Default)]
pub(super) struct VariableWrites<'a> {
    pub(super) assigned: Vec<(&'a Statement, WordExpr)>,
    /// A statement writes the variable without a readable value.
    pub(super) unreadable: bool,
}

type FrameWrites<'a> = Rc<FxHashMap<String, VariableWrites<'a>>>;

#[derive(Default)]
pub(super) struct ReceiverFacts<'a> {
    writes: RefCell<FxHashMap<*const FunctionUnit, FrameWrites<'a>>>,
    properties: RefCell<FxHashMap<String, Option<Rc<PropertyOptions>>>>,
}

impl<'a> ReceiverFacts<'a> {
    pub(super) fn writes(
        &self,
        unit: &'a FunctionUnit,
        module: &Module,
        context: &ContextRegistry,
        config: tcl_lexer::LexerConfig,
    ) -> FrameWrites<'a> {
        Rc::clone(
            self.writes
                .borrow_mut()
                .entry(std::ptr::from_ref(unit))
                .or_insert_with(|| Rc::new(frame_writes(unit, module, context, config))),
        )
    }

    pub(super) fn properties(
        &self,
        class: &str,
        read: impl FnOnce() -> Option<PropertyOptions>,
    ) -> Option<Rc<PropertyOptions>> {
        if let Some(known) = self.properties.borrow().get(class) {
            return known.clone();
        }
        let options = read().map(Rc::new);
        self.properties
            .borrow_mut()
            .insert(class.to_owned(), options.clone());
        options
    }
}

fn frame_writes<'a>(
    unit: &'a FunctionUnit,
    module: &Module,
    context: &ContextRegistry,
    config: tcl_lexer::LexerConfig,
) -> FxHashMap<String, VariableWrites<'a>> {
    let facts = context.commands().facts();
    let mut writes: FxHashMap<String, VariableWrites<'a>> = FxHashMap::default();
    for statement in unit.cfg.blocks.values().flat_map(|block| &block.statements) {
        let assignments = statement_assignments((module, context), statement, config);
        for name in tcl_lowering::ssa::defs_of_with_registry(statement, Some(facts)) {
            if assignments.iter().all(|assignment| assignment.name != name) {
                writes.entry(name).or_default().unreadable = true;
            }
        }
        for assignment in assignments {
            writes
                .entry(assignment.name)
                .or_default()
                .assigned
                .push((statement, assignment.value));
        }
    }
    writes
}
