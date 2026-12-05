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

//! The Tcl value kernel (compiler split step 4, item 81's single kernel).
//!
//! - [`lattice`]: the SCCP constant lattice (`LatticeValue`, `ConstValue`).
//! - [`expr`]: the compile-time expression evaluator over `tcl-expr`'s walker,
//!   its [`expr::FoldPolicy`] (the one carrier of dialect numeric policy) and
//!   the analysis services evaluation.
//! - [`lists`]: a literal list split into its elements' values.
//! - [`references`]: the lexical variable-reference projections the evaluator
//!   and native lowering share.
//!
//! A client's own evidence (a native object producer, an integer-contents
//! receipt) crosses the kernel as a type parameter that the kernel carries and
//! never inspects.

pub mod expr;
pub mod lattice;
pub mod lists;
pub mod references;
