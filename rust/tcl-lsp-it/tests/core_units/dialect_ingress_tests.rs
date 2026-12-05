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

use tcl_catalogue::{profile_for_dialect, registry_for_dialect_profile};

/// The `tk` ingress leg.
///
/// A `wish` document typically carries no `package require Tk`, so the Tk
/// checks are reachable only through the *dialect*. `tk` is not a
/// catalogue profile, so resolving the ingress with plain `by_name` sinks
/// it to the permissive plain-Tcl fallback, the name "tk" is lost, and
/// every provider that re-derives an analysis from the threaded profile
/// silently stops running the Tk checks.
///
/// This pins all three legs of that triangle at once: the ingress keeps
/// the spelling, an analysis driven from it still reaches the Tk checks,
/// and the registry lookup still resolves to the plain-Tcl registry a
/// `tk` document has always been analysed against.
#[test]
fn the_tk_ingress_keeps_its_dialect_through_a_provider_analysis() {
    crate::install_surfaces();
    let profile = profile_for_dialect("tk");
    assert_eq!(profile.name, "tk", "the ingress must keep the spelling");
    assert!(
        profile.surface_query().carries("Tk"),
        "the ingress must keep the TK availability bit"
    );

    let src = "frame .top\npack .top.a\ngrid .top.b\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(src, profile.name);
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|d| d.code.to_string().starts_with("TK")),
        "a tk-dialect document must reach the Tk checks without \
         `package require Tk`; got {:?}",
        analysis
            .diagnostics
            .iter()
            .map(|d| d.code.to_string())
            .collect::<Vec<_>>()
    );

    // The third leg: the registry must stay the plain-store one the
    // lenient ingress selects, not the one the Tk profile would build.
    assert!(std::ptr::eq(
        registry_for_dialect_profile(profile),
        tcl_registry::model::ingress::static_context_for("tk")
            .commands()
            .as_ref(),
    ));
}
