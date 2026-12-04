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

//! Binding's original read advice at a diagnostic boundary. A record says
//! which name it reads and whether the statement at a boundary still issues
//! it; the SSA family supplies the symbolic version there.

use crate::command_binding::ir::CommandTokens;
use tcl_registry::facts::FactView;

/// One original read advice record that a diagnostic asks for a symbolic
/// version. Issuing grants no SSA definition, use or physical address.
pub(crate) trait DiagnosticReadAdvice {
    /// The declaration-local name the advice reads.
    fn diagnostic_name(&self) -> &str;
    /// Whether the statement whose source tokens are `tokens` still issues
    /// this advice.
    fn issued_at(&self, tokens: &CommandTokens, registry: FactView<'_>) -> bool;
}

impl DiagnosticReadAdvice for super::declaration_layout::DeclarationReadOccurrenceAdvice {
    fn diagnostic_name(&self) -> &str {
        self.name()
    }
    fn issued_at(&self, tokens: &CommandTokens, registry: FactView<'_>) -> bool {
        Self::issued_at(self, tokens, registry)
    }
}

impl DiagnosticReadAdvice for super::declaration_layout::DeclarationVariableOperandAdvice {
    fn diagnostic_name(&self) -> &str {
        self.name()
    }
    fn issued_at(&self, tokens: &CommandTokens, registry: FactView<'_>) -> bool {
        Self::issued_at(self, tokens, registry)
    }
}

impl DiagnosticReadAdvice for super::declaration_layout::DeclarationSourceVariableOperandAdvice {
    fn diagnostic_name(&self) -> &str {
        self.name()
    }
    fn issued_at(&self, tokens: &CommandTokens, registry: FactView<'_>) -> bool {
        Self::issued_at(self, tokens, registry)
    }
}

impl DiagnosticReadAdvice for super::expression_operand_advice::DeclarationExpressionReadAdvice {
    fn diagnostic_name(&self) -> &str {
        self.name()
    }
    fn issued_at(&self, tokens: &CommandTokens, registry: FactView<'_>) -> bool {
        Self::issued_at(self, tokens, registry)
    }
}
