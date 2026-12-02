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

//! iRules command presence and simulator policy rows.

use std::sync::LazyLock;

use tcl_registry::f5::{
    BigIpBuild, BigIpExecutionContext, CommandPresence, EmbeddedRuntimeEvidence,
    EvidenceProvenance, EvidenceSource, ProbeSetId, RuntimeFact,
};

/// Existing simulator exclusions for extensions supplied by its VM host.
///
/// These are authored simulator-surface policy, separate from both modern
/// Tcl availability and the 31 measured stock-Tcl disabled builtins below.
/// `tcl-vm` installs `alias` for its C9 host, while the checked simulator
/// surface already excludes it from F5 user code. This data preserves that
/// exclusion; it neither declares Tcl-family availability nor attests native
/// implementation identity, invocation ownership, or an execution capability.
pub const SIMULATOR_HOST_EXTENSION_EXCLUSIONS: &[&str] = &["::alias"];

/// The 16 commands **absent from TMM's interpreter** (measurements §4b:
/// `invalid command name` even through `eval`).
pub const IRULES_INTERPRETER_ABSENT: &[&str] = &[
    "auto_execok",
    "auto_import",
    "auto_load",
    "auto_qualify",
    "cd",
    "exec",
    "exit",
    "fconfigure",
    "file",
    "glob",
    "load",
    "open",
    "pwd",
    "socket",
    "source",
    "unknown",
];

/// The 15 commands **present in TMM's interpreter but refused by the rule
/// compiler** at load (measurements §4b: reachable via `eval`; `rename`
/// demonstrably works).
pub const IRULES_COMPILER_REFUSED: &[&str] = &[
    "eof",
    "fblocked",
    "fcopy",
    "flush",
    "gets",
    "interp",
    "namespace",
    "package",
    "pid",
    "rename",
    "seek",
    "tell",
    "time",
    "update",
    "vwait",
];

pub(crate) fn command_presence() -> &'static [EmbeddedRuntimeEvidence] {
    static ROWS: LazyLock<Vec<EmbeddedRuntimeEvidence>> = LazyLock::new(|| {
        IRULES_INTERPRETER_ABSENT
            .iter()
            .map(|&command| (command, CommandPresence::InterpreterAbsent))
            .chain(
                IRULES_COMPILER_REFUSED
                    .iter()
                    .map(|&command| (command, CommandPresence::CompilerRefused)),
            )
            .map(|(command, presence)| EmbeddedRuntimeEvidence {
                context: BigIpExecutionContext::TmmIRule,
                build: BigIpBuild::MEASURED_21_1_0_1,
                fact: RuntimeFact::CommandSurface { command, presence },
                provenance: EvidenceProvenance {
                    probe_set: ProbeSetId::PROC_SEMANTICS,
                    source: EvidenceSource::Appliance,
                    section: "§4b",
                    e4_conforming: false,
                },
            })
            .collect()
    });
    &ROWS
}
