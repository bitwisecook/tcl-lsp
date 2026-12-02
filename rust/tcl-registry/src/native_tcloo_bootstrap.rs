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

//! The definition grammar of a stock `TclOO` factory recipe. The recipes are
//! [`tcl_native_model::native_tcloo_bootstrap`]; their grammars are authored
//! definer data.

pub use tcl_native_model::native_tcloo_bootstrap::*;

use crate::definer::DefinitionBodyGrammar;

/// The authored definition grammar of a [`NativeClassFactoryRecipe`].
pub trait NativeClassFactoryGrammar {
    /// The factory's independently selected source declaration grammar.
    ///
    /// # Panics
    /// If the selected factory's command surface is not installed.
    #[must_use]
    fn grammar(self) -> &'static DefinitionBodyGrammar;
}

impl NativeClassFactoryGrammar for NativeClassFactoryRecipe {
    fn grammar(self) -> &'static DefinitionBodyGrammar {
        match self.constructor() {
            NativeClassFactoryConstructor::ClassDefinition => crate::definer::tcloo_grammar(),
            NativeClassFactoryConstructor::ConfigurableThenClassDefinition => {
                crate::definer::named_grammar("tcloo-configurable")
            }
        }
        .expect("a selected TclOO factory has its authored definition grammar")
    }
}
