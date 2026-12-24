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

//! Pending request collection observed in the BIG-IP 21.1.0.1 S3 trace.

use std::collections::BTreeMap;

use tcl_lexer::Span;

use super::{HandlerFlow, Response, ResponseHandler, State, ordered_handlers};

/// A later attached rule conflicted with the pending request threshold.
#[derive(Debug, PartialEq, Eq)]
pub struct CollectionConflict {
    /// Attached rule containing the failing collect and the earlier collector.
    pub consumer: usize,
    pub origin: usize,
    /// Command name spans in their respective rules.
    pub collect: Span,
    pub pending: Span,
    /// Threshold requested by the later handler.
    pub attempted: u8,
    /// Threshold still pending from the earlier handler.
    pub pending_threshold: u8,
    /// The call is directly covered by a literal `catch`.
    pub caught: bool,
    /// Every modelled path reaching this collect attempts a measured
    /// non-increasing threshold.
    pub certain: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Threshold {
    Two,
    Three,
    Four,
}

impl Threshold {
    fn bytes(self) -> u8 {
        match self {
            Self::Two => 2,
            Self::Three => 3,
            Self::Four => 4,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Collect {
    threshold: Threshold,
    span: Span,
    pub(super) caught: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pending {
    Clear,
    Active {
        threshold: Threshold,
        rule: usize,
        span: Span,
    },
    Unknown,
}

pub(super) fn collect(args: &[Option<&str>], span: Span) -> Option<Collect> {
    let threshold = match args {
        [Some("2")] => Threshold::Two,
        [Some("3")] => Threshold::Three,
        [Some("4")] => Threshold::Four,
        _ => return None,
    };
    Some(Collect {
        threshold,
        span,
        caught: false,
    })
}

#[derive(Default)]
struct Evidence {
    origin: Option<(usize, Span, u8, u8)>,
    caught: bool,
    other_path: bool,
}

pub(super) struct Flow {
    rule: usize,
    evidence: BTreeMap<(u32, u32), Evidence>,
}

impl Flow {
    pub(super) fn apply(&mut self, collect: Collect, mut state: State) -> Option<State> {
        let Collect {
            threshold,
            span,
            caught,
        } = collect;
        let evidence = self.evidence.entry((span.start(), span.end())).or_default();
        let next = Pending::Active {
            threshold,
            span,
            rule: self.rule,
        };
        state.collection = match (state.collection, threshold) {
            (
                Pending::Active {
                    threshold: pending,
                    rule,
                    span,
                },
                attempted,
            ) if rule != self.rule
                && pending == Threshold::Four
                && (attempted == Threshold::Two
                    || (caught && matches!(attempted, Threshold::Three | Threshold::Four))) =>
            {
                evidence
                    .origin
                    .get_or_insert((rule, span, pending.bytes(), attempted.bytes()));
                evidence.caught = caught;
                // Tcl catch handles ERR_ARG on this request and the original
                // collection remains pending. An uncaught error resets the
                // request before the next handler can run.
                return caught.then_some(state);
            }
            (Pending::Clear, _) => next,
            (
                Pending::Active {
                    threshold: Threshold::Two,
                    rule,
                    ..
                },
                Threshold::Four,
            ) if rule != self.rule => next,
            // Same rule and other threshold changes remain unclassified.
            _ => Pending::Unknown,
        };
        evidence.other_path = true;
        Some(state)
    }
}

/// Follow ordered HTTP request handlers for one transaction. S3 established
/// the two- and four-byte forms across attached rules with the plain TCP and
/// HTTP profiles. Callers must establish that deployment.
#[must_use]
pub fn find_collection_conflicts(attached: &[&[ResponseHandler]]) -> Vec<CollectionConflict> {
    let mut states = vec![State::initial(Response::Clear)];
    let mut findings = Vec::new();
    for (rule, handler) in ordered_handlers(attached) {
        let mut flow = HandlerFlow {
            collector: Some(Flow {
                rule,
                evidence: BTreeMap::new(),
            }),
            ..HandlerFlow::default()
        };
        states = flow.run(&handler.body, states);
        states.append(&mut flow.returns);
        let collector = flow.collector.expect("collection evidence is enabled");
        for ((start, end), evidence) in collector.evidence {
            if let Some((origin, pending, pending_threshold, attempted)) = evidence.origin {
                findings.push(CollectionConflict {
                    consumer: rule,
                    origin,
                    collect: Span::new(start, end),
                    pending,
                    attempted,
                    pending_threshold,
                    caught: evidence.caught,
                    certain: !evidence.other_path,
                });
            }
        }
    }
    findings
}
