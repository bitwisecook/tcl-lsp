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

//! BPF-Tcl dialect command specifications.
//!
//! A purpose-built dialect for the BPF-Tcl framework, spanning every layer:
//! the low-level typed eBPF verbs (scalars, packet access, maps, verdicts) and
//! the F5-inspired `when <EVENT> priority N { … }` event layer. (A profile-based
//! top layer is a planned addition that will register here too.)
//!
//! Note: the `when` spec deliberately carries **no** lowering hook, so the
//! BPF-Tcl front-end re-lowers each handler body itself (a separate event space
//! from F5 iRules) rather than going through the `::when::` lowering.

// Layer 1 — typed scalars.
mod seti32;
mod setint;
mod setu32;
// Layer 1 — packet / context access.
mod load16;
mod load32;
mod load8;
mod pktlen;
mod setbuf;
// Layer 2 — maps.
mod map;
mod map_get;
mod map_has;
mod map_set;
// Layer 2 — verdicts.
mod accept;
mod drop;
mod next;
mod pass;
mod tx;
// Control flow.
mod loop_;
// Layer 3 — the event framework.
mod when;
// Layer 4 — the profile-based top layer (protocol facet).
mod field;
mod profile;
// Layer 4 — the profile-based top layer (template/macro facet).
mod template;
mod use_;
// Layer 4 — the profile-based top layer (capability/policy facet).
mod allow;
mod deny;
// Layer 4 — the profile-based top layer (attach/deployment facet).
mod attach;

use tcl_registry::spec::CommandSpec;

/// Return all BPF-Tcl command specifications.
#[must_use]
pub fn bpf_command_specs() -> Vec<CommandSpec> {
    vec![
        setint::spec(),
        seti32::spec(),
        setu32::spec(),
        setbuf::spec(),
        load8::spec(),
        load16::spec(),
        load32::spec(),
        pktlen::spec(),
        map::spec(),
        map_get::spec(),
        map_has::spec(),
        map_set::spec(),
        accept::spec(),
        drop::spec(),
        next::spec(),
        pass::spec(),
        tx::spec(),
        loop_::spec(),
        when::spec(),
        profile::spec(),
        field::spec(),
        template::spec(),
        use_::spec(),
        allow::spec(),
        deny::spec(),
        attach::spec(),
    ]
}

/// The `bpf` command surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "bpf",
    label: "BPF-Tcl",
    blurb: "The BPF-Tcl packet-filter dialect.",
    source_dir: "rust/tcl-lib-bpf/src",
    specs: tcl_registry::SpecSource::Built(bpf_command_specs),
    placement: tcl_registry::Placement::Layer(tcl_dialect::model::SurfaceLayer::Package("bpf")),
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};
