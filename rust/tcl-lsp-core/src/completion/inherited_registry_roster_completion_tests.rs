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

use super::*;

/// Register a fixture Jim roster of Tcl's surface: every name the default
/// registry knows except `coroutine`, which Jim's shipped roster also leaves
/// out (`tcl_spectcl::core_surfaces`' tests hold that). The roster store is
/// process-wide, so the fixture admits everything else, as the fail-open store
/// does, and is registered once, as the shipped seed was: another test's cached
/// context sees one generation change, not two.
fn register_jim_roster_without_coroutine(registry: &CommandRegistry) {
    use tcl_dialect::model::{Family, InheritedSurface, Provenance, VersionAxisId, VersionSet};
    static REGISTERED: std::sync::Once = std::sync::Once::new();
    REGISTERED.call_once(|| {
        let every_release =
            VersionSet::from_requirements(VersionAxisId::core(Family::Jim), &["0-"])
                .expect("an open window");
        let names = registry
            .command_names()
            .filter(|name| *name != "coroutine")
            .map(|name| (std::sync::Arc::from(name), every_release.clone()))
            .collect();
        let outcome = tcl_dialect::model::register_inherited_surfaces(vec![InheritedSurface {
            target: Family::Jim,
            source: Family::Tcl,
            names,
            provenance: Provenance::BuiltIn,
        }]);
        assert!(outcome.rejected.is_empty(), "{:?}", outcome.rejected);
    });
}
