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

//! Interpreter existence (W140): `interp eval` into a child that nothing
//! has created raises `could not find interpreter`.
//!
//! The walk queues each eval whose child it had not seen created
//! ([`Analyser::pending_w140`]); this pass decides them once the whole
//! document is known.
//!
//! - An eval inside a procedure or method body runs at call time, so a
//!   creation anywhere in the document may precede it.
//! - A load-time eval has already seen every load-time creation before it.
//!   A creation inside a procedure body counts only when the file's own
//!   execution reaches that procedure before the eval
//!   ([`Analyser::reachable_call_offsets`]), or when the procedure's name
//!   appears somewhere a dynamic call could take it from.
//!
//! Tcl 8.6.18 and 9.0.5 both fail `proc New {} {interp create c}` followed
//! by a load-time `interp eval c {}`: a creator nobody calls creates nothing.
//! Every interp operation with an unresolvable path makes existence
//! unknowable, and the pass then abstains for the whole document.

use tcl_core_types::DiagCode;

use crate::analyser::Analyser;
use crate::analyser::state::PendingInterpEval;
use crate::analyser::types::{Diagnostic, Severity};

impl Analyser {
    pub(in crate::analyser) fn flush_w140_diagnostics(&mut self) {
        let pending = std::mem::take(&mut self.pending_w140);
        if self.dynamic_interp_ops {
            return;
        }
        for site in pending {
            if self.child_may_exist_at(&site) {
                continue;
            }
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W140,
                site.span,
                format!(
                    "interpreter '{}' is never created in this file — \
                     `interp eval` will raise `could not find interpreter`",
                    site.path
                ),
                Severity::Warning,
            ));
        }
    }

    fn child_may_exist_at(&self, site: &PendingInterpEval) -> bool {
        if site.in_body {
            return self.created_interp_keys.contains(&site.key);
        }
        self.possible_interp_creates
            .get(&site.key)
            .is_some_and(|offsets| {
                offsets
                    .iter()
                    .any(|&off| self.creator_may_run_before(off, site.span.start()))
            })
    }

    /// Whether the body holding the creation at `create_off` may have run
    /// before the load-time offset `site`.
    fn creator_may_run_before(&self, create_off: u32, site: u32) -> bool {
        let Some(definition) = self.result.enclosing_definition_qualified_name(create_off) else {
            return true;
        };
        // Only procedures have a call graph here; a method body stays possible.
        if !self.result.all_procs.contains_key(definition) {
            return true;
        }
        self.reachable_call_offsets
            .get(definition)
            .is_some_and(|&reached| reached < site)
            || self.proc_named_beyond_its_calls(definition)
    }

    /// Whether `qualified`'s name appears anywhere besides its declarations
    /// and its resolved calls: a callback, an alias target, a `$cmd` value
    /// or a comment, any of which could reach it unseen.
    fn proc_named_beyond_its_calls(&self, qualified: &str) -> bool {
        let tail = qualified.rsplit("::").next().unwrap_or(qualified);
        if tail.is_empty() {
            return true;
        }
        let calls = self
            .result
            .command_invocations
            .iter()
            .filter(|inv| inv.resolved_qualified_name.as_deref() == Some(qualified))
            .count();
        let declarations = self.result.proc_declarations(qualified).count();
        word_occurrences(&self.source, tail) > calls + declarations
    }
}

fn word_occurrences(source: &str, word: &str) -> usize {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    source
        .match_indices(word)
        .filter(|&(at, _)| {
            !source[..at].chars().next_back().is_some_and(is_word)
                && !source[at + word.len()..]
                    .chars()
                    .next()
                    .is_some_and(is_word)
        })
        .count()
}
