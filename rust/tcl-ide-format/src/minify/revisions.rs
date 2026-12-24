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

//! One retained analysis for the source text each minifier pass starts from.

use super::MinifyHost;
use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_model::input::ResolvedAnalysisInput;

/// The analysis of the current text. Most passes find nothing to rewrite, so
/// the next one starts from the same text and takes the same analysis; a pass
/// that rewrote it gets a fresh one.
pub(super) struct Revisions<'a> {
    pub(super) host: &'a dyn MinifyHost,
    input: &'a ResolvedAnalysisInput,
    original: (&'a str, &'a AnalysisResult),
    latest: RefCell<Option<(String, Rc<AnalysisResult>)>>,
}

impl<'a> Revisions<'a> {
    pub(super) fn new(
        source: &'a str,
        analysis: &'a AnalysisResult,
        input: &'a ResolvedAnalysisInput,
        host: &'a dyn MinifyHost,
    ) -> Self {
        Self {
            host,
            input,
            original: (source, analysis),
            latest: RefCell::new(None),
        }
    }

    pub(super) fn analyse(&self, source: &str) -> Revision<'a> {
        if source == self.original.0 {
            return Revision::Original(self.original.1);
        }
        let mut latest = self.latest.borrow_mut();
        if let Some((text, analysis)) = latest.as_ref()
            && text == source
        {
            return Revision::Rewritten(Rc::clone(analysis));
        }
        let analysis = Rc::new(self.host.analyse(source, self.input));
        *latest = Some((source.to_owned(), Rc::clone(&analysis)));
        Revision::Rewritten(analysis)
    }
}

/// An analysis borrowed from the caller or held for a rewritten text.
pub(super) enum Revision<'a> {
    Original(&'a AnalysisResult),
    Rewritten(Rc<AnalysisResult>),
}

impl Deref for Revision<'_> {
    type Target = AnalysisResult;

    fn deref(&self) -> &AnalysisResult {
        match self {
            Self::Original(analysis) => analysis,
            Self::Rewritten(analysis) => analysis,
        }
    }
}
