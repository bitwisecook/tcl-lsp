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

//! W210 for the globals that a caught script of the global frame writes.

use std::collections::HashMap;

use tcl_lexer::Span;
use tcl_registry::CommandRegistry;

use super::ordered_guards::Guards;
use super::ordered_guards::plain_form::tail_of;
use super::{GuardCache, ReadFrame};
use crate::analyser::diagnostics::BodyFrame;
use crate::analyser::state::Analyser;
use crate::compilation_unit::FunctionUnit;
use crate::interprocedural::ModuleProcedures;

impl Analyser {
    /// Judge the globals that a caught `uplevel #0` or `namespace eval` script
    /// writes by the document's plain form, in `first` (#3673).
    pub(super) fn judge_caught_scripts(
        &mut self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        first: &mut HashMap<String, Span>,
    ) {
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let guards = Guards::new(self, &registry, frame);
        let Some(plain) = guards.plain_form() else {
            return;
        };
        let answers = |name: &str| plain.names.iter().any(|known| known == tail_of(name));
        let (judged, others) = std::mem::take(first)
            .into_iter()
            .partition::<HashMap<_, _>, _>(|(name, _)| answers(name));
        let judged = (judged.into_iter())
            .filter(|(name, read)| !guards.is_surely_set(fu, &plain.source, (name, *read)));
        // Most answers need no other analysis of the document.
        let (known, mut missed) = judged.partition::<Vec<_>, _>(|(name, read)| {
            guards.success_leaves_unset(fu, &plain.source, (name, *read))
        });
        *first = others;
        first.extend(known);
        let is_open = |name: &String| !first.keys().any(|known| tail_of(known) == name);
        if !plain.names.iter().any(is_open) {
            return;
        }
        let document = self.source.clone();
        let reads = self.first_reads_of(&plain.source, frame, &registry);
        let guards = Guards::new(self, &registry, frame);
        for (name, read) in reads {
            if answers(&name) && !guards.is_surely_set(fu, &plain.source, (&name, read)) {
                first.entry(name).or_insert(read);
            }
        }
        // The plain analysis takes the writes in a condition to happen, so it
        // misses reads that were known before.
        missed.retain(|(name, read)| {
            let unset = plain.is_unset(name, read.start());
            if unset {
                first.entry(name.clone()).or_insert(*read);
            }
            !unset && !first.contains_key(name)
        });
        let matched = |(name, _): &(String, Span)| plain.matched.iter().any(|known| known == name);
        for written in [None, Some(document.as_str())] {
            let asks = missed.iter().any(|read| written.is_none() || matched(read));
            let Some(text) = plain.succeeding(written).filter(|_| asks) else {
                continue;
            };
            let reads = self.first_reads_of(&text, frame, &registry);
            missed.retain(|read| {
                let known = (written.is_none() || matched(read)) && reads.contains_key(&read.0);
                if known {
                    first.insert(read.0.clone(), read.1);
                }
                !known
            });
        }
        for (text, of) in plain.bare_texts(&missed) {
            let reads = self.first_reads_of(&text, frame, &registry);
            for (name, read) in of.into_iter().map(|nth| &missed[nth]) {
                if reads.contains_key(name) {
                    first.insert(name.clone(), *read);
                }
            }
        }
    }

    /// The first read of each name that is reported at the top level of
    /// `source`, which takes the place of the document.
    fn first_reads_of(
        &mut self,
        source: &str,
        frame: &ReadFrame<'_>,
        registry: &CommandRegistry,
    ) -> HashMap<String, Span> {
        let unit = self
            .build_diagnostic_unit(source, registry)
            .with_interprocedural(registry, self.unit_profile);
        let module = ModuleProcedures::of_unit(&unit, registry);
        let own = std::mem::replace(&mut self.source, source.to_owned());
        let reported = self.result.diagnostics.len();
        let reads = self.with_read_frame(
            &unit.top_level,
            BodyFrame::TopLevel,
            (frame.extra_known_defined, Some(&module)),
            &GuardCache::default(),
            |analyser, frame| analyser.first_absent_reads(&unit.top_level, frame),
        );
        self.result.diagnostics.truncate(reported);
        self.source = own;
        reads
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each level asks how the scripts within it complete.
    #[test]
    fn a_deeply_nested_script_is_read_once() {
        const LEVELS: usize = 200;
        let source = format!(
            "proc deep {{}} {{\n{}set x 1\n{}}}\n",
            "if {1} {\n".repeat(LEVELS),
            "}\n".repeat(LEVELS)
        );
        let mut analyser = Analyser::new();
        analyser.analyse(&source, "tcl8.6");
        let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
        let registry = context.commands().clone();
        analyser.registry = Some(registry.clone());
        let unit = analyser.build_diagnostic_unit(&source, &registry);
        let guards = GuardCache::default();
        analyser.with_read_frame(
            &unit.top_level,
            BodyFrame::TopLevel,
            (&std::collections::HashSet::new(), None),
            &guards,
            |analyser, frame| {
                Guards::new(analyser, &registry, frame)
                    .plain_form()
                    .is_none()
            },
        );
        let read = guards.scripts_read();
        assert!((LEVELS - 1..=LEVELS + 1).contains(&read), "{read}");
    }
}
