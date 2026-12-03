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

//! The slots the IR keeps for the facts binding attaches to it.
//!
//! The IR owns the slots and binding owns what fills them: a
//! [`CommandTokens`](crate::CommandTokens) carries one [`Facts::Invocation`],
//! a [`Script`](crate::Script) one [`Facts::Script`], a
//! [`cfg::Function`](crate::cfg::Function) one [`Facts::Function`], a
//! [`Module`](crate::Module) one [`Facts::Module`] and a
//! [`MethodDef`](crate::MethodDef) one [`Facts::Method`]. The few reads the
//! IR itself makes from them are this trait's functions.

use std::fmt::Debug;
use std::hash::Hash;

use tcl_lexer::LexerConfig;

/// The facts one binding owner attaches to the IR.
pub trait Facts: tcl_model::receipts::Receipts + Default + Hash + Send + Sync {
    /// Binding's answer for one command invocation.
    type Invocation: Clone + Debug + Default + PartialEq + Eq + Hash + Send + Sync + Rebase;
    /// Per-script records: function and expression preparation witnesses and
    /// the native compilation verdicts.
    type Script: Clone + Debug + Default + PartialEq + Eq + Hash + Send + Sync;
    /// The per-function counterpart of [`Self::Script`], with the CFG
    /// builder's metadata context and caller-frame barriers.
    type Function: Clone + Debug + Default + PartialEq + Send + Sync;
    /// Per-module records: the analysis entry, the retained source bindings
    /// and the original-body receipts.
    type Module: Clone + Debug + Default + PartialEq + Send + Sync;
    /// A method body's entered receiver context and formal topology.
    type Method: Clone + Debug + Default + PartialEq + Send + Sync;
    /// The variable binding snapshot proved at one dispatch site.
    type VariableContext: Clone + Debug + PartialEq + Eq + Hash + Send + Sync;

    /// The evaluated command word an invocation proved, which selects the
    /// namespace a command head resolves in.
    fn evaluated_command_word(invocation: &Self::Invocation) -> Option<&str>;

    /// The scripts of the invocation's proved evaluated body, phase by phase;
    /// empty when it proved none, or the proof is no longer valid.
    fn evaluated_body_scripts(invocation: &Self::Invocation) -> Vec<&crate::Script<Self>>;

    /// [`Self::evaluated_body_scripts`], mutably.
    fn evaluated_body_scripts_mut(
        invocation: &mut Self::Invocation,
    ) -> Vec<&mut crate::Script<Self>>;

    /// Whether the invocation's proved source origin is derived text rather
    /// than the module's own.
    fn invocation_source_is_derived(invocation: &Self::Invocation) -> bool;

    /// The lexical grammar the invocation's dialect selects, if it proved one.
    fn invocation_lexer_config(invocation: &Self::Invocation, fallback: LexerConfig)
    -> LexerConfig;

    /// The module's native lexical grammar under its analysis entry.
    fn module_lexer_config(module: &Self::Module, config: LexerConfig) -> LexerConfig;

    /// The dialect the module's analysis entry invokes, if it names one.
    fn module_invocation_dialect(
        module: &Self::Module,
    ) -> Option<tcl_native_model::InvocationDialect>;

    /// Whether the module retains body `id` as an original-declaration
    /// receipt, which is an analysis unit and never an executable root.
    fn module_retains_original_body(module: &Self::Module, id: tcl_core_types::ProcedureId)
    -> bool;
}

/// Shift every absolute source offset a fact retains by `delta` bytes, as
/// [`crate::rebase`] does for the IR around it.
pub trait Rebase {
    /// Shift by `delta`, clamping at zero and at `u32::MAX`.
    fn rebase(&mut self, delta: i64);
}
