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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_nav::references::references;

const POSITIVE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../experiments/name-handling/patterns/composed-callback-prefix/probes/positive.tcl"
));
const UNKNOWN: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../experiments/name-handling/patterns/composed-callback-prefix/probes/unknown-writer.tcl"
));
const PRIVATE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../experiments/name-handling/patterns/composed-callback-prefix/fixtures/private-positive.tcl"
));

fn positions(source: &str) -> (u32, u32, u32, u32) {
    let declaration = source
        .lines()
        .position(|line| line.contains("method tick "))
        .unwrap();
    let selector = source
        .lines()
        .position(|line| line.contains("::makePrefix my tick"))
        .unwrap();
    let col = source
        .lines()
        .nth(declaration)
        .unwrap()
        .find("tick")
        .unwrap();
    let selector_col = source
        .lines()
        .nth(selector)
        .unwrap()
        .find("my tick")
        .unwrap()
        + 3;
    (
        u32::try_from(declaration).unwrap(),
        u32::try_from(col).unwrap(),
        u32::try_from(selector).unwrap(),
        u32::try_from(selector_col).unwrap(),
    )
}

#[test]
fn composed_callback_prefix_references_keep_public_and_private_original_selectors() {
    super::super::install_surfaces();
    for release in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for source in [POSITIVE, PRIVATE] {
            let analysis = Analyser::new().analyse(source, release);
            let profile =
                tcl_registry::model::ingress::resolve_environment(release).analyser_profile();
            let (line, col, selector, selector_col) = positions(source);
            for include in [true, false] {
                let refs = references(source, profile, line, col, &analysis, include);
                assert_eq!(
                    refs.iter().any(|r| r.start_line == line),
                    include,
                    "{release}: {refs:?}"
                );
                assert!(
                    refs.iter().any(|r| r.start_line == selector
                        && r.start_character == selector_col
                        && r.end_character == selector_col + 4),
                    "{release}: {refs:?}"
                );
            }
        }
    }
}

#[test]
fn composed_callback_prefix_stored_sink_withdraws_unknown_and_opaque_writers() {
    super::super::install_surfaces();
    let opaque = POSITIVE.replacen("after idle $cb", "opaque $cb; after idle $cb", 1);
    let nested = POSITIVE.replacen(
        "after idle $cb",
        "if 1 {set cb {my unrelated}}; after idle $cb",
        1,
    );
    for release in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for source in [UNKNOWN, opaque.as_str(), nested.as_str()] {
            let analysis = Analyser::new().analyse(source, release);
            let profile =
                tcl_registry::model::ingress::resolve_environment(release).analyser_profile();
            let (line, col, selector, _) = positions(source);
            let refs = references(source, profile, line, col, &analysis, true);
            assert!(
                refs.iter().any(|r| r.start_line == line),
                "{release}: {refs:?}"
            );
            assert!(
                refs.iter().all(|r| r.start_line != selector),
                "{release}: {refs:?}"
            );
        }
    }
}
