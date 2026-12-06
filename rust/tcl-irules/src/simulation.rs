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

//! Inputs and outcomes shared by iRule simulation callers and adapters.

use tcl_registry::f5::RuleIdentity;

/// One captured HTTP request to drive through the simulated flow.
#[derive(Debug, Clone, Default)]
pub struct SimRequest {
    /// HTTP method (defaults to `GET` when empty).
    pub method: String,
    /// Request URI (defaults to `/` when empty).
    pub uri: String,
    /// `Host` header / authority (omitted when empty).
    pub host: String,
    /// TLS SNI (omitted when empty).
    pub sni: String,
    /// Additional request headers as `(name, value)` pairs.
    pub headers: Vec<(String, String)>,
}

/// The dynamic outcome of running iRule(s) under the embedded TMM-sim
/// orchestrator. Empty/`false` fields mean "not observed"; a
/// non-empty [`error`](Self::error) means the run could not complete (for example,
/// an unavailable command), and every other field is then
/// left at its default.
#[derive(Debug, Default, Clone)]
pub struct SimOutcome {
    /// The pool the iRule selected (empty if none / not run).
    pub pool: String,
    /// The selected node as `addr:port` (empty if none / not run).
    pub node: String,
    /// Whether the iRule committed an HTTP response (`HTTP::respond` / redirect).
    pub response_committed: bool,
    /// Captured iRule log messages, one display string per entry.
    pub logs: Vec<String>,
    /// The decision log as `(category, action, value)` triples.
    pub decisions: Vec<(String, String, String)>,
    /// Non-empty when the simulation could not run; the reason (missing VM
    /// command, orchestrator error, …). Callers still render static analysis.
    pub error: String,
}

/// A named iRule in a simulation configuration.
pub struct SimulationRule<'a> {
    /// Configuration identity of the rule.
    pub identity: RuleIdentity,
    /// Original iRule source.
    pub source: &'a str,
    /// Whether the rule's handlers are attached to the virtual server.
    pub register_events: bool,
}

/// A simulator supplied by the entry point.
pub trait RuleSimulator {
    /// Run the request with the supplied rule and virtual-server inputs.
    fn simulate(
        &self,
        rules: &[SimulationRule<'_>],
        profiles: &[String],
        pools: &[(String, Vec<String>)],
        request: &SimRequest,
    ) -> SimOutcome;
}
