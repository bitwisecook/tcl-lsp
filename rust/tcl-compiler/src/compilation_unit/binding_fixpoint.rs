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

//! The unit build's binding fixpoint. Binding runs below lowering and value
//! analysis, so the unit drives the loop: build the unit, read the contents
//! SCCP proved for the document's original whole-word variable reads, and
//! build again with them supplied to binding, until nothing new is proved or
//! the round limit is reached.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use tcl_lexer::{SourceImage, Span};
use tcl_names::origin::{SourceOriginId, SourceOriginKind};
use tcl_registry::facts::FactView;
use tcl_registry::value_transfer::ExactValue;
use tcl_values::lattice::{ConstValue, LatticeValue};

use super::{CompilationUnit, UnitBuildOptions};
use crate::command_binding::{ProvedOperands, ProvedValue, with_proved_operands};

/// The most rounds one fixpoint build runs, the first included.
pub const BINDING_FIXPOINT_ROUNDS: usize = 4;

/// Proved contents keyed by the read's document span (start, end).
type ProvedReads = BTreeMap<(u32, u32), String>;

/// The SCCP answers of the previous round, for reads in the authored
/// document only.
struct DocumentProvedOperands {
    image: SourceImage,
    reads: ProvedReads,
}

impl ProvedOperands for DocumentProvedOperands {
    fn operand(&self, origin: &SourceOriginId, word: Span) -> Option<ProvedValue> {
        matches!(origin.kind(), SourceOriginKind::Authored(image) if *image == self.image)
            .then_some(())?;
        let text = self.reads.get(&(word.start(), word.end()))?;
        Some(ProvedValue {
            value: ExactValue::text(text.clone()),
        })
    }

    fn fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.image.hash(&mut hasher);
        self.reads.hash(&mut hasher);
        hasher.finish()
    }
}

/// A unit built to the binding fixpoint.
pub struct BindingFixpoint {
    unit: CompilationUnit,
    rounds: usize,
    converged: bool,
    proved: ProvedReads,
}

impl BindingFixpoint {
    /// The unit of the last round.
    #[must_use]
    pub const fn unit(&self) -> &CompilationUnit {
        &self.unit
    }

    /// Take the unit of the last round.
    #[must_use]
    pub fn into_unit(self) -> CompilationUnit {
        self.unit
    }

    /// How many rounds ran, the first included. SCCP's answers cover every
    /// original read, including those binding already answered, so a body
    /// in which SCCP proves anything takes at least one confirming round.
    #[must_use]
    pub const fn rounds(&self) -> usize {
        self.rounds
    }

    /// Whether the last round proved nothing new.
    #[must_use]
    pub const fn converged(&self) -> bool {
        self.converged
    }

    /// The contents supplied to binding in the last round, by the original
    /// variable read's document span.
    pub fn proved_reads(&self) -> impl Iterator<Item = (Span, &str)> {
        self.proved
            .iter()
            .map(|(&(start, end), text)| (Span::new(start, end), text.as_str()))
    }
}

impl CompilationUnit {
    /// Build `source` as [`Self::build_with_analysis_input`] does, then
    /// rebuild with the contents SCCP proved for the document's original
    /// whole-word variable reads supplied to binding, until a round proves
    /// nothing new or [`BINDING_FIXPOINT_ROUNDS`] rounds have run. The first
    /// round supplies nothing, so it is the ordinary build.
    #[must_use]
    pub fn build_to_binding_fixpoint(
        source: &str,
        options: UnitBuildOptions<'_>,
        input: &tcl_model::input::ResolvedAnalysisInput,
    ) -> BindingFixpoint {
        let image = SourceImage::document(source);
        let mut reads = ProvedReads::new();
        let mut rounds = 0;
        loop {
            rounds += 1;
            let supplied = Arc::new(DocumentProvedOperands {
                image: image.clone(),
                reads: reads.clone(),
            });
            let unit = with_proved_operands(supplied, || {
                Self::build_with_analysis_input(source, options, None, input)
            });
            let next = sccp_proved_reads(&unit, options.registry);
            let converged = next == reads;
            if converged || rounds == BINDING_FIXPOINT_ROUNDS {
                return BindingFixpoint {
                    unit,
                    rounds,
                    converged,
                    proved: reads,
                };
            }
            reads = next;
        }
    }
}

/// The string contents SCCP proved for each original document read.
fn sccp_proved_reads(unit: &CompilationUnit, registry: FactView<'_>) -> ProvedReads {
    crate::ssa::original_source_read_spans(unit)
        .into_iter()
        .filter_map(|(start, end)| {
            let span = Span::new(start, end);
            let read = crate::ssa::original_source_read_at_unit(unit, span, registry)?;
            let key = (read.symbol(), read.version()?);
            let LatticeValue::Const(ConstValue::String(value)) =
                read.function().semantic_values()?.contents(key)?
            else {
                return None;
            };
            Some(((start, end), value.as_str().to_owned()))
        })
        .collect()
}
