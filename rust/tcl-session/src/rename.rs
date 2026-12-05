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

//! Ordering and continuation rules for a rename attempt.

use std::ops::ControlFlow;

/// Only `Continue(())` allows another tier to run. `Break` ends the attempt
/// with edits, a terminal no-edit result, or an error such as a refusal.
pub type RenameTierDecision<Edit, Error> = ControlFlow<Result<Option<Edit>, Error>>;

#[derive(Clone, Copy, Debug)]
pub enum RenameTier {
    ConditionalVariable,
    Guarded(GuardedRenameTier),
    MethodFamily,
    Ordinary,
}

impl RenameTier {
    /// Try tiers in this order until one ends the attempt.
    pub const ORDER: [Self; 5] = [
        Self::ConditionalVariable,
        Self::Guarded(GuardedRenameTier::Cursor),
        Self::Guarded(GuardedRenameTier::OriginalCommand),
        Self::MethodFamily,
        Self::Ordinary,
    ];
}

#[derive(Clone, Copy, Debug)]
pub enum GuardedRenameTier {
    Cursor,
    OriginalCommand,
}

#[derive(Clone, Copy, Debug)]
pub enum CursorRenameGate {
    Namespace,
    OriginalVariable,
    MethodSafety,
}

impl CursorRenameGate {
    /// Gates within the guarded cursor tier, in evaluation order.
    pub const ORDER: [Self; 3] = [Self::Namespace, Self::OriginalVariable, Self::MethodSafety];
}
