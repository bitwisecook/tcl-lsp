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

//! IRULE3001 to IRULE3004 through the full pass: response bodies, header values, logs, redirects and mitigating colours.

use super::*;

// IRULE3001–3004 sink classifier + end-to-end detection

#[test]
fn irule3004_redirect_safe_suppresses_via_lattice() {
    // Direct lattice check: tainted + REDIRECT_SAFE must suppress.
    // (Latent as an end-to-end test until iRules sources are tagged
    // with PATH_PREFIXED from their `taint_hints` — `HTTP::path`
    // carries PATH_PREFIXED on the getter form.)
    let lat = TaintLattice::tainted().with(TaintColour::PATH_PREFIXED);
    assert!(sink_colour_mitigated(DiagCode::Irule3004, lat));
    let lat = TaintLattice::tainted().with(TaintColour::PATH_NORMALISED);
    assert!(sink_colour_mitigated(DiagCode::Irule3004, lat));
    // Plain tainted should not suppress.
    assert!(!sink_colour_mitigated(
        DiagCode::Irule3004,
        TaintLattice::tainted()
    ));
}

#[test]
fn sink_colour_mitigated_html_escaped_only_mitigates_3001() {
    let tainted_html = TaintLattice::tainted().with(TaintColour::HTML_ESCAPED);
    // IRULE3001 (HTTP response body) — HTML_ESCAPED directly mitigates.
    assert!(sink_colour_mitigated(DiagCode::Irule3001, tainted_html));
    // IRULE3002/3003 (header / log) — HTML_ESCAPED does NOT prove
    // CRLF-injection safety (the escape rewrites `<`/`>`/`&` but
    // leaves raw CR/LF untouched). The CRLF-safe mask excludes
    // `HTML_ESCAPED`.
    assert!(!sink_colour_mitigated(DiagCode::Irule3002, tainted_html));
    assert!(!sink_colour_mitigated(DiagCode::Irule3003, tainted_html));
    // IRULE3004 (redirect) — also not mitigated by HTML_ESCAPED.
    assert!(!sink_colour_mitigated(DiagCode::Irule3004, tainted_html));

    // `CRLF_FREE` does suppress IRULE3002/3003 (the one mitigation
    // accepted in the value position).
    let tainted_crlf_free = TaintLattice::tainted().with(TaintColour::CRLF_FREE);
    assert!(sink_colour_mitigated(
        DiagCode::Irule3002,
        tainted_crlf_free
    ));
    assert!(sink_colour_mitigated(
        DiagCode::Irule3003,
        tainted_crlf_free
    ));
}
