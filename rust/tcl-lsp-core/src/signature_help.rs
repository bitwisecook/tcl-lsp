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

//! Compatibility entry points for signature help.

use crate::definition::{CallResolution, program_forced_import_abstains, resolve_called_proc};
use tcl_compiler::analyser::AnalysisResult;
pub use tcl_ide_assist::signature_help::{
    ParameterInformation, SignatureHelp, SignatureHelpOptions, SignatureInformation,
};
use tcl_registry::facts::FactView;

/// Compute signature help for the command being typed at the
/// cursor.
///
/// Returns `None` when the cursor isn't inside a recognisable
/// command-argument position or no matching user proc / built-in
/// was recorded.
///
/// `registry`, when `Some`, lets the lookup fall through to
/// the built-in command set: user
/// procs win, but if the cursor's command isn't a user proc,
/// the spec's first `hover.synopsis` entry renders as the
/// signature.  When `registry` is `None` the surface degrades
/// cleanly to the user-proc-only behaviour.
#[must_use]
pub fn signature_help(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: Option<FactView<'_>>,
) -> Option<SignatureHelp> {
    signature_help_in_program(
        source,
        line,
        character,
        analysis,
        CallResolution {
            registry,
            program: None,
        },
    )
}

/// [`signature_help`] with the caller's whole-program export view attached —
/// the entry point a host with a workspace index should call.
///
/// The signature rendered is *the reached proc's*, so a `namespace import
/// -force` whose covering `namespace export` lives in another file changes
/// which parameter list is correct at this call.  Showing
/// the shadowed local proc's signature would mis-describe the call that
/// actually runs.
///
/// `resolution` carries the registry and the oracle together — the same pair
/// [`crate::definition::resolve_called_proc`] consumes.
#[must_use]
pub fn signature_help_in_program(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    resolution: CallResolution<'_>,
) -> Option<SignatureHelp> {
    signature_help_in_program_with_options(
        source,
        line,
        character,
        analysis,
        resolution,
        SignatureHelpOptions::default(),
    )
}

/// [`signature_help_in_program`] with per-request rendering controls.
#[must_use]
pub fn signature_help_in_program_with_options(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    resolution: CallResolution<'_>,
    options: SignatureHelpOptions<'_>,
) -> Option<SignatureHelp> {
    tcl_ide_assist::signature_help::signature_help(
        source,
        (line, character),
        analysis,
        resolution.registry.is_some(),
        options,
        |offset| program_forced_import_abstains(analysis, resolution.program, offset),
        |command, offset| resolve_called_proc(analysis, source, "", command, offset, resolution),
    )
}
