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

//! `Issued`: one [`Diagnostic`] with the evidence its producer keeps.
//!
//! Every surface reports the [`Diagnostic`]; the evidence (the analyser's
//! semantic subject, a compiler check's payload and source currency) names
//! producer layers above `tcl-model`, so it stays here beside the record.

use core::ops::{Deref, DerefMut};

use tcl_model::diagnostic::Diagnostic;

/// A diagnostic and its producer's evidence.
///
/// It reads as its [`Diagnostic`] (through `Deref`), so `issued.code` and
/// `issued.span` are the reported record's fields.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Issued<E> {
    /// What every surface reports.
    pub diagnostic: Diagnostic,
    /// What the producer retained beside it.
    pub evidence: E,
}

impl<E> Deref for Issued<E> {
    type Target = Diagnostic;

    fn deref(&self) -> &Diagnostic {
        &self.diagnostic
    }
}

impl<E> DerefMut for Issued<E> {
    fn deref_mut(&mut self) -> &mut Diagnostic {
        &mut self.diagnostic
    }
}
