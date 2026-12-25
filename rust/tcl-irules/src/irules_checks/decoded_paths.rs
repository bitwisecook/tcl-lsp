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

//! IRULE3102 where a route is compared with a decoded raw path.
//!
//! Decoding is not normalising. A probe on one BIG-IP build measured the
//! difference, so the advice names that build.

use tcl_lexer::Span;
use tcl_registry::f5::evidence::{BigIpBuild, RuntimeFact, RuntimeFactKind, measured_fact};
use tcl_registry::f5::execution_context::BigIpExecutionContext;
use tcl_registry::facts::FactView;
use tcl_unit::api::CompilationUnit;

use super::unnormalised_getters::NORMALISED_OPTION;

/// The event the probe ran in.
const PROBED_EVENT: &str = "HTTP_REQUEST";

/// The raw getters compared after decoding, with the advice for each.
#[must_use]
pub fn decoded_path_advice(unit: &CompilationUnit, registry: FactView<'_>) -> Vec<(Span, String)> {
    let Some(evidence) = measured_fact(
        BigIpExecutionContext::TmmIRule,
        BigIpBuild::MEASURED_21_1_0_1,
        RuntimeFactKind::DecodedRawHttpPath,
    ) else {
        return Vec::new();
    };
    let RuntimeFact::DecodedRawHttpPath {
        retains_dot_segments: true,
        retains_repeated_slashes: true,
    } = evidence.fact
    else {
        return Vec::new();
    };
    let message = format!(
        "This comparison uses a percent-decoded path. In the BIG-IP {} TCP/HTTP probe, decoding \
         kept dot segments and repeated slashes. Use 'HTTP::path {NORMALISED_OPTION}' when the \
         route expects a canonical path.",
        evidence.build,
    );
    let events = &unit.ir_module.irules_event_bodies;
    unit.analysable_functions()
        .filter(|function| {
            function
                .body_id
                .and_then(|id| events.get(&id))
                .is_some_and(|body| body.event() == PROBED_EVENT)
        })
        .flat_map(|function| {
            tcl_unit::uri_split::find_decoded_path_comparisons(
                function,
                unit,
                registry,
                Some(tcl_dialect::DialectProfile::irules()),
            )
        })
        .map(|span| (span, message.clone()))
        .collect()
}
