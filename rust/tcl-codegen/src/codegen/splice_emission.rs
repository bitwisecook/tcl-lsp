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

//! The range a live splice's body runs in, and the call it falls back to.

use super::CodegenCtx;
use tcl_bytecode::{Op, Operand, SpliceRange};
use tcl_compiler::command_binding::ir::SpliceSite;
use tcl_lexer::Span;

/// The splices a function's statements stand in, and the ranges emitted.
#[derive(Debug, Default)]
pub struct SpliceEmission {
    sites: Vec<SpliceSite>,
    ranges: Vec<SpliceRange>,
    /// The site whose body is being emitted, and its start label.
    open: Option<(usize, String)>,
}

impl SpliceEmission {
    #[must_use]
    pub fn new(sites: Vec<SpliceSite>) -> Self {
        Self {
            sites,
            ..Self::default()
        }
    }

    /// The ranges emitted.
    #[must_use]
    pub fn into_ranges(self) -> Vec<SpliceRange> {
        self.ranges
    }
}

const fn within(outer: Span, inner: Span) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end()
}

impl CodegenCtx<'_> {
    /// Before the statement at `span`: close the range of a body it is not
    /// part of, and open the range of a body it starts.
    pub(crate) fn splice_boundary(&mut self, span: Span) {
        let inside = self
            .splices
            .sites
            .iter()
            .position(|site| within(site.body_region, span));
        if self
            .splices
            .open
            .as_ref()
            .is_some_and(|(open, _)| inside != Some(*open))
        {
            self.close_splice();
        }
        if self.splices.open.is_none()
            && let Some(index) = inside
        {
            let start = self.fresh_label("splice_start");
            self.place_label(&start);
            self.splices.open = Some((index, start));
        }
    }

    /// After the last statement of a spliced body: jump over the call the
    /// splice falls back to, then emit that call from the words the splice
    /// evaluated, as the call itself would have been emitted, and record the
    /// range. A word with no slot records no range, and the function is then
    /// not admitted with the splice.
    pub(crate) fn close_splice(&mut self) {
        let Some((index, start)) = self.splices.open.take() else {
            return;
        };
        let site = self.splices.sites[index].clone();
        let slots: Option<Vec<u32>> = site
            .words
            .iter()
            .map(|word| {
                self.lvt
                    .find(word)
                    .and_then(|slot| u32::try_from(slot).ok())
            })
            .collect();
        // The body's value is the call's where the call's is read: its last
        // command's pop, past any empty command start, keeps it instead.
        if site.resumes_with_value
            && let Some(last) = self
                .instructions
                .iter_mut()
                .rev()
                .find(|instruction| instruction.op != Op::START_CMD)
            && last.op == Op::POP
        {
            last.op = Op::NOP;
        }
        let join = self.fresh_label("splice_join");
        self.emit(Op::JUMP4, vec![Operand::Label(join.clone())]);
        let end = self.fresh_label("splice_end");
        self.place_label(&end);
        self.set_command_source_span(site.call_span);
        for word in &site.words {
            self.load_var(word);
        }
        let count = super::bytecode_imm(site.words.len());
        let op = if count < 256 {
            Op::INVOKE_STK1
        } else {
            Op::INVOKE_STK4
        };
        self.emit(op, vec![Operand::Imm(count)]);
        if !site.resumes_with_value {
            self.emit(Op::POP, vec![]);
        }
        self.place_label(&join);
        if let Some(words) = slots {
            self.splices.ranges.push(SpliceRange {
                start,
                end,
                entry_depth: 0,
                words,
                resumes_with_value: site.resumes_with_value,
            });
        }
    }
}
