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

//! The values binding takes from outside its own walk. Binding and value
//! analysis are one fixpoint per body, driven from above: the unit build runs
//! binding, lowering, SSA and SCCP, collects the contents SCCP proved for the
//! original whole-word variable reads binding left open, and runs binding
//! again with them. Binding never runs SSA or SCCP itself; it reads the
//! proved operands supplied for the interpretation in progress.

use std::cell::RefCell;
use std::sync::Arc;

use tcl_lexer::Span;
use tcl_names::origin::SourceOriginId;
use tcl_registry::facts::FactView;
use tcl_registry::value_transfer::ExactValue;
use tcl_source::words::WordExpr;

use super::SourceCommandBindings;
use super::native_result::EvaluatedSourceValue;

/// Exact contents proved for one original whole-word variable read.
#[derive(Debug, Clone, PartialEq)]
pub struct ProvedValue {
    /// The proved bytes. Binding reads them as text only: no numeric class,
    /// representation or name authority follows from a proved operand.
    pub value: ExactValue,
}

/// Values proved outside binding for the reads binding left open.
pub trait ProvedOperands: Send + Sync {
    /// Exact contents proved for the original whole-word variable read at
    /// `word` in `origin`. `None` keeps binding's own answer.
    fn operand(&self, origin: &SourceOriginId, word: Span) -> Option<ProvedValue>;

    /// Binding left the original whole-word variable read at `word` in
    /// `origin` open, whether or not [`Self::operand`] then answers it. The
    /// driver of the loop learns from this which reads to prove next.
    fn open_read(&self, origin: &SourceOriginId, word: Span) {
        let _ = (origin, word);
    }

    /// A content fingerprint: two sets with equal fingerprints answer every
    /// query alike. It keys binding's source-interpretation memo, so an
    /// interpretation under one set is never reused under another.
    fn fingerprint(&self) -> u64;
}

thread_local! {
    static PROVED: RefCell<Option<Arc<dyn ProvedOperands>>> = const { RefCell::new(None) };
}

struct RestoreProved(Option<Arc<dyn ProvedOperands>>);

impl Drop for RestoreProved {
    fn drop(&mut self) {
        let previous = self.0.take();
        PROVED.with_borrow_mut(|slot| *slot = previous);
    }
}

/// Run `interpret` with `proved` supplying operands to every source
/// interpretation it starts on this thread, nested ones included. The
/// previous supply is restored afterwards, also on unwind.
pub fn with_proved_operands<R>(
    proved: Arc<dyn ProvedOperands>,
    interpret: impl FnOnce() -> R,
) -> R {
    let _restore = RestoreProved(PROVED.with_borrow_mut(|slot| slot.replace(proved)));
    interpret()
}

fn current() -> Option<Arc<dyn ProvedOperands>> {
    PROVED.with_borrow(Clone::clone)
}

/// The fingerprint of the operands supplied to the interpretation in
/// progress; `None` when none are.
pub(super) fn current_fingerprint() -> Option<u64> {
    current().map(|proved| proved.fingerprint())
}

/// Binding's own value for a substituted argument word, or else the proved
/// contents of an original whole-word variable read binding left open. A
/// word with a value or a produced name keeps binding's answer.
pub(super) fn operand_value(
    word: &WordExpr,
    origin: Option<&Arc<SourceOriginId>>,
    value: Option<Arc<EvaluatedSourceValue>>,
    has_name_value: bool,
) -> Option<Arc<EvaluatedSourceValue>> {
    if value.is_some() || has_name_value {
        return value;
    }
    let WordExpr::Variable { source, .. } = word else {
        return None;
    };
    let proved = current()?;
    let origin = origin?;
    proved.open_read(origin, source.span);
    let ProvedValue { value } = proved.operand(origin, source.span)?;
    Some(Arc::new(EvaluatedSourceValue {
        text: String::from_utf8(value.bytes).ok()?,
        representation: tcl_syntax::value::ValueRepresentation::Unknown,
        numeric: None,
    }))
}

impl SourceCommandBindings {
    /// Interpret `image` as [`Self::analyse_image_in_frame_with_options`]
    /// does, with `proved` answering the original whole-word variable reads
    /// the walk leaves open. One round of the unit build's fixpoint.
    #[must_use]
    pub fn analyse_with_proved(
        image: &tcl_lexer::SourceImage,
        frame: &tcl_names::variable::VariableExecutionFrame,
        config: tcl_lexer::LexerConfig,
        registry: FactView<'_>,
        options: super::SourceAnalysisOptions<'_>,
        proved: Arc<dyn ProvedOperands>,
    ) -> Option<Self> {
        with_proved_operands(proved, || {
            Self::analyse_image_in_frame_with_options(image, frame, config, registry, options)
        })
    }
}
