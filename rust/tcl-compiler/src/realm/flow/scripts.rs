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
//! Scripts that a command holds other than as a word that is a body: the arms
//! of a case list.

use tcl_syntax::case_list::{CaseListShape, split_case_list};

use super::{Arm, Next, Scan, Walk, Written, literal_word, script_word};
use crate::segmenter::SegmentedCommand;

impl Scan<'_> {
    /// Follow the arms of a case list such as `switch`, of which one may run.
    pub(super) fn case_list(
        &mut self,
        seg: &SegmentedCommand,
        resolved: &str,
        args: &[&str],
        walk: Walk<'_>,
    ) -> Option<Next> {
        let (case, call) =
            self.registry
                .case_invocation(resolved, args, self.registry.own_surface_query())?;
        // The pattern of each clause where it is literal, and its body.
        let mut clauses: Vec<(Option<&str>, Option<Arm<'_>>)> = Vec::new();
        if let Some(word) = call.clause_list_index {
            let (list, start) = script_word(seg, word + 1)?;
            let shape = CaseListShape {
                clause_flags: case.clause_flags,
                clause_value_flags: case.clause_value_flags,
            };
            for clause in split_case_list(list, &shape) {
                let pattern = clause.pattern.map(|it| &list[it.content_range()]);
                let body = clause.body.map(|body| {
                    let range = body.content_range();
                    let script = element(list, start, range.start, range.end, body.braced);
                    Arm {
                        end: offset(start, body.end),
                        script,
                        stops: walk.stops,
                    }
                });
                clauses.push((pattern, body));
            }
        } else {
            for clause in case.inline_clauses(args, call.inline_clause_start?)? {
                clauses.push((
                    literal_word(seg, clause.pattern_index + 1),
                    clause
                        .body_index
                        .map(|word| Arm::of_word(seg, word + 1, walk.stops)),
                ));
            }
        }
        let skips = clauses
            .last()
            .and_then(|(pattern, _)| *pattern)
            .is_none_or(|pattern| !case.keyword_patterns.contains(&pattern));
        let arms: Vec<Arm<'_>> = clauses
            .into_iter()
            .filter_map(|(_, body)| body)
            .filter(|arm| {
                arm.script.is_none() || arm.script.map(|(text, _)| text) != case.fallthrough_body
            })
            .collect();
        if arms.is_empty() {
            return Some(Next::Runs);
        }
        Some(self.choose(seg, arms, skips, walk, Next::Runs))
    }
}

fn offset(start: u32, more: usize) -> u32 {
    start.saturating_add(u32::try_from(more).unwrap_or(u32::MAX))
}

/// The script in a list element, where its text is its value.
fn element(list: &str, start: u32, from: usize, to: usize, braced: bool) -> Option<Written<'_>> {
    let text = list.get(from..to)?;
    (braced || !text.contains(['\\', '"'])).then(|| (text, offset(start, from)))
}
