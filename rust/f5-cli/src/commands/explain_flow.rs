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

//! Render a captured-flow report for the CLI.

use std::path::Path;

use f5_explain::explain_flow::{ExplainFlowOptions, explain_flow};
use tcl_cli_support::{OutputTarget, write_text_output};
use tcl_irule_test::LiveRuleSimulator;
use tcl_registry::events::EventRegistry;

/// Entry point for `f5 explain-flow` (built-in walker / static path).
// Arg list and bool flags mirror the verb's CLI options one-for-one; a struct
// would just re-wrap the same one-shot parameters.
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
pub fn run_explain_flow(
    pcap: &Path,
    paths: &[std::path::PathBuf],
    tshark: bool,
    keylog: Option<&Path>,
    tshark_filter: Option<&str>,
    simulate: bool,
    no_event_bodies: bool,
    max_event_lines: usize,
    json: bool,
    output: Option<&Path>,
) -> anyhow::Result<u8> {
    let passphrase = crate::cli::PassphraseArgs::default().to_options();
    let events = EventRegistry::build();
    let facts = tcl_registry::model::ingress::static_context_for("f5-irules")
        .commands()
        .facts();
    let options = ExplainFlowOptions {
        paths,
        passphrase: &passphrase,
        tshark,
        keylog,
        tshark_filter,
        simulator: simulate.then_some(&LiveRuleSimulator),
        no_event_bodies,
        max_event_lines,
        facts,
        events: &events,
    };
    let report = explain_flow(pcap, &options).map_err(anyhow::Error::msg)?;
    let rendered = if json {
        let pretty = serde_json::to_string_pretty(&report.to_value())?;
        format!("{}\n", tcl_cli_support::ensure_ascii(&pretty))
    } else {
        report.to_text()
    };

    let target = OutputTarget::from_arg(output);
    write_text_output(&target, &rendered)?;

    Ok(u8::from(!report.has_match()))
}
