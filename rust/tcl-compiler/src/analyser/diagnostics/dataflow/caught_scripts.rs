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
use super::{GuardCache, ReadFrame};
use crate::analyser::diagnostics::BodyFrame;
use crate::analyser::state::Analyser;
use crate::interprocedural::ModuleProcedures;

impl Analyser {
    /// Judge the globals that a caught `uplevel #0` or `namespace eval` script
    /// writes by the document's plain form, in `first` (#3673).
    pub(super) fn judge_caught_scripts(
        &mut self,
        frame: &ReadFrame<'_>,
        first: &mut HashMap<String, Span>,
    ) {
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let Some(plain) = Guards::new(self, &registry, frame).plain_form() else {
            return;
        };
        let answers = |name: &str| {
            let name = name.trim_start_matches(':');
            let whole = name.split('(').next().unwrap_or(name);
            plain.names.iter().any(|known| known == whole)
        };
        let (judged, others) = std::mem::take(first)
            .into_iter()
            .partition::<HashMap<_, _>, _>(|(name, _)| answers(name));
        *first = others;
        let reads = self.first_reads_of(&plain.source, frame, &registry);
        first.extend(reads.into_iter().filter(|(name, _)| answers(name)));
        // The plain analysis takes the writes in a condition to happen, so it
        // misses reads that were known before.
        let missed = judged
            .into_iter()
            .filter(|(name, _)| !first.contains_key(name));
        let document = self.source.clone();
        let mut judged: Vec<(String, HashMap<String, Span>)> = Vec::new();
        for (name, read) in missed.collect::<Vec<_>>() {
            let at = read.start();
            let mut gives = |source: Option<String>| {
                let Some(source) = source else {
                    return false;
                };
                let known = judged.iter().position(|(text, _)| *text == source);
                let known = known.unwrap_or_else(|| {
                    let reads = self.first_reads_of(&source, frame, &registry);
                    judged.push((source, reads));
                    judged.len() - 1
                });
                judged[known].1.contains_key(&name)
            };
            if plain.is_unset(&name, at)
                || gives(plain.bare_for(at))
                || gives(plain.succeeding(at, None))
                || (plain.matched.contains(&name) && gives(plain.succeeding(at, Some(&document))))
            {
                first.insert(name, read);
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
