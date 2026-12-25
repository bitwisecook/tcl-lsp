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

//! Variables a procedure names for a helper that fails before it sets them.
//!
//! A call in a caught script counts as setting what the helper links to, so
//! the read after it looks fine. Where the helper is sure to fail first, or
//! the call is, the text says the variable is still unset (#3470).

use super::ReadBeforeSetCtx;
use super::spelled_reads::{SpelledReads, names_given_to};
use crate::analyser::Analyser;

impl Analyser {
    pub(super) fn collect_failed_helper_reads(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        ctx: &ReadBeforeSetCtx<'_>,
        reads: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        let Some(body) = &procedure.body_source else {
            return;
        };
        let registry = self.profile_registry();
        let registry = registry.facts();
        let own = |head: &str| self.own_command_ending(head).is_some();
        let at = procedure.body_offset;
        let at = fu.abs_span(tcl_lexer::Span::new(at, at)).start();
        for name in names_given_to(body, registry, self.lexer_config(), &own) {
            if reads.contains_key(&name)
                || procedure.params.contains(&name)
                || ctx.scope_aliases.contains(&name)
                || ctx.supp.suppresses(&name)
                || self.declares_static(fu.abs_span(procedure.span), &name)
            {
                continue;
            }
            let sets_by_name = |head: &str, naming| self.setting_in_caller(head, naming, &name);
            let read = SpelledReads::new(&name, registry, self.lexer_config(), false)
                .with_procedures(&sets_by_name)
                .first_unset(body, at);
            if let Some(read) = read {
                reads.insert(name, read);
            }
        }
    }
}
