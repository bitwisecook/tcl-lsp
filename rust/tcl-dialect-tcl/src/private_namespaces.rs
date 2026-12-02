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

//! Private implementation namespaces of the Tcl surface.

use tcl_registry::private_tcl_namespaces::{PrivateTclNamespace, TailRule};

/// The 11 private `::tcl::` ensemble-backing sub-namespaces, confirmed
/// against real Tcl (8.4.20 through 9.1b0 C source, and live tclsh 8.6/9.0).
///
/// Every entry but `chan` is [`TailRule::Whole`]: nothing public is
/// published under `::tcl::dict`, `::tcl::string`, `::tcl::clock`, and the
/// rest, so a call to any member of them is a call into Tcl's own
/// internals. `chan` is [`TailRule::EnsembleSubcommandsOnly`] because
/// tcllib's `virtchannel_base` / `virtchannel_transform` modules publish
/// public packages there (`tcl::chan::memchan`, `tcl::chan::cat`,
/// `tcl::chan::fifo`, …) — flagging those would contradict the registry,
/// which carries a real [`crate::spec::CommandSpec`] for each of them.
pub(crate) const PRIVATE_TCL_NAMESPACES: &[PrivateTclNamespace] = &[
    PrivateTclNamespace {
        namespace: "dict",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "string",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "array",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "file",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "info",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "clock",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "binary",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "namespace",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "encoding",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "zlib",
        tail_rule: TailRule::Whole,
    },
    PrivateTclNamespace {
        namespace: "chan",
        tail_rule: TailRule::EnsembleSubcommandsOnly,
    },
];
