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

//! The module's variable-trace facts the value lattices read.

use std::collections::BTreeSet;

/// Whole-module variable-trace fact that [`crate::sccp::sccp`] needs —
/// [`tcl_binding::command_binding::ir::Module::traced_variables`] /
/// [`tcl_binding::command_binding::ir::Module::has_dynamic_variable_trace`], threaded through
/// unchanged from `Module`. Bundled into one parameter (mirroring
/// `known_classes`'s "whole-unit fact, identical for every procedure"
/// shape) so a function unit's build stays under the clippy
/// `too_many_arguments` ceiling.
#[derive(Debug, Clone, Copy)]
pub struct ModuleTraceFacts<'a> {
    /// [`tcl_binding::command_binding::ir::Module::traced_variables`].
    pub traced_variables: &'a BTreeSet<String>,
    /// [`tcl_binding::command_binding::ir::Module::has_dynamic_variable_trace`].
    pub has_dynamic_variable_trace: bool,
    /// [`tcl_binding::command_binding::ir::Module::deferred_writes`]: the names the module's
    /// callback scripts write. The value lattices read it beside the traced
    /// names; the taint lattice does not, since a callback's write is no
    /// trace's read of tainted data.
    pub deferred_writes: &'a tcl_binding::command_binding::ir::DeferredWrites,
}

impl<'a> ModuleTraceFacts<'a> {
    /// The trace facts lowering recorded on `module`.
    #[must_use]
    pub fn of(module: &'a tcl_binding::command_binding::ir::Module) -> Self {
        Self {
            traced_variables: &module.traced_variables,
            has_dynamic_variable_trace: module.has_dynamic_variable_trace,
            deferred_writes: &module.deferred_writes,
        }
    }

    /// Whether the trace owner says a module trace may observe `name`.
    #[must_use]
    pub fn variable_may_be_traced(&self, name: &str) -> bool {
        tcl_binding::command_binding::trace_registrations::variable_may_be_traced(
            self.traced_variables,
            self.has_dynamic_variable_trace,
            name,
        )
    }

    /// No `Module` in hand (a standalone per-function build) — behaviourally
    /// identical to "nothing is traced".
    #[must_use]
    pub fn none() -> Self {
        // A `'static` empty set is safe to hand out as `'a` for any `'a`: an
        // immutable, never-mutated `BTreeSet` needs no real backing storage
        // lifetime tie, only a place to point.
        static EMPTY: std::sync::OnceLock<BTreeSet<String>> = std::sync::OnceLock::new();
        Self {
            traced_variables: EMPTY.get_or_init(BTreeSet::new),
            has_dynamic_variable_trace: false,
            deferred_writes: &tcl_binding::command_binding::ir::NO_DEFERRED_WRITES,
        }
    }
}
