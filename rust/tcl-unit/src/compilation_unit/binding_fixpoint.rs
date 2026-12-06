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
//! SCCP proved for the original whole-word variable reads binding left open,
//! and build again with them supplied to binding, until no open read gains a
//! value or the round limit is reached.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tcl_lexer::{SourceImage, Span};
use tcl_names::origin::{SourceOriginId, SourceOriginKind};
use tcl_registry::facts::FactView;
use tcl_registry::value_transfer::ExactValue;
use tcl_values::lattice::{ConstValue, LatticeValue};

use super::{CompilationUnit, UnitBuildOptions};
use tcl_binding::command_binding::{ProvedOperands, ProvedValue, with_proved_operands};

/// The most rounds one fixpoint build runs, the first included.
pub const BINDING_FIXPOINT_ROUNDS: usize = 4;

/// Proved contents keyed by the read's document span (start, end).
type ProvedReads = BTreeMap<(u32, u32), String>;

/// Distinguishes one fixpoint build's supplies from another's, so binding's
/// memo never answers a round with an interpretation whose open reads this
/// build has not seen.
static FIXPOINT_BUILDS: AtomicU64 = AtomicU64::new(0);

/// One round's supply: the SCCP answers of the previous round, for reads in
/// the authored document only, and the reads binding reports open.
struct DocumentProvedOperands {
    build: u64,
    image: SourceImage,
    reads: ProvedReads,
    open: Mutex<BTreeSet<(u32, u32)>>,
}

impl DocumentProvedOperands {
    fn in_document(&self, origin: &SourceOriginId) -> bool {
        matches!(origin.kind(), SourceOriginKind::Authored(image) if *image == self.image)
    }
}

impl ProvedOperands for DocumentProvedOperands {
    fn operand(&self, origin: &SourceOriginId, word: Span) -> Option<ProvedValue> {
        self.in_document(origin).then_some(())?;
        let text = self.reads.get(&(word.start(), word.end()))?;
        Some(ProvedValue {
            value: ExactValue::text(text.clone()),
        })
    }

    fn open_read(&self, origin: &SourceOriginId, word: Span) {
        if self.in_document(origin) {
            self.open
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert((word.start(), word.end()));
        }
    }

    fn fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.build.hash(&mut hasher);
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

    /// How many rounds ran, the first included.
    #[must_use]
    pub const fn rounds(&self) -> usize {
        self.rounds
    }

    /// Whether the last round proved nothing new for an open read.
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
    /// rebuild with the contents SCCP proved for the original whole-word
    /// variable reads binding left open, until no open read gains a value or
    /// [`BINDING_FIXPOINT_ROUNDS`] rounds have run. The first round supplies
    /// nothing, so its unit is the ordinary build's.
    #[must_use]
    pub fn build_to_binding_fixpoint(
        source: &str,
        options: UnitBuildOptions<'_>,
        input: &tcl_model::input::ResolvedAnalysisInput,
    ) -> BindingFixpoint {
        let build = FIXPOINT_BUILDS.fetch_add(1, Ordering::Relaxed);
        let image = SourceImage::document(source);
        let mut reads = ProvedReads::new();
        let mut rounds = 0;
        loop {
            rounds += 1;
            let supplied = Arc::new(DocumentProvedOperands {
                build,
                image: image.clone(),
                reads: reads.clone(),
                open: Mutex::default(),
            });
            let unit = with_proved_operands(supplied.clone(), || {
                Self::build_with_analysis_input(source, options, None, input)
            });
            let open = std::mem::take(
                &mut *supplied
                    .open
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            let next = sccp_proved_reads(&unit, options.registry, open);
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

/// The string contents SCCP proved for each open original document read.
fn sccp_proved_reads(
    unit: &CompilationUnit,
    registry: FactView<'_>,
    open: BTreeSet<(u32, u32)>,
) -> ProvedReads {
    open.into_iter()
        .filter_map(|(start, end)| {
            let span = Span::new(start, end);
            let read = crate::ssa_source_view::original_source_read_at_unit(unit, span, registry)?;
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
