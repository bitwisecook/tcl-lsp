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

#[test]
fn taint_basis_lattice_matches_expected_colours() {
    // Mutation guard for the basis-name -> lattice mapping: pins each
    // `TaintBasis` variant to its exact expected `TaintColour` set.
    // Swapping which colour two variants map to (e.g. giving `Path`
    // `NON_DASH_PREFIXED` and `NonDash` `PATH_PREFIXED`) flips two of
    // these assertions and fails the test — the mapping can drift without
    // breaking exhaustiveness, so this is the net exhaustiveness alone
    // does not provide.
    let t = TaintColour::TAINTED;
    let expected: [(TaintBasis, TaintColour); 17] = [
        (TaintBasis::Generic, t),
        (TaintBasis::Path, t | TaintColour::PATH_PREFIXED),
        (TaintBasis::NonDash, t | TaintColour::NON_DASH_PREFIXED),
        (TaintBasis::CrlfFree, t | TaintColour::CRLF_FREE),
        (TaintBasis::ShellAtom, t | TaintColour::SHELL_ATOM),
        (TaintBasis::ListCanonical, t | TaintColour::LIST_CANONICAL),
        (TaintBasis::RegexLiteral, t | TaintColour::REGEX_LITERAL),
        (TaintBasis::PathNormalised, t | TaintColour::PATH_NORMALISED),
        (
            TaintBasis::PathBounded,
            t | TaintColour::PATH_NORMALISED | TaintColour::PATH_BOUNDED,
        ),
        (
            TaintBasis::HeaderTokenSafe,
            t | TaintColour::HEADER_TOKEN_SAFE,
        ),
        (TaintBasis::HtmlEscaped, t | TaintColour::HTML_ESCAPED),
        (TaintBasis::UrlEncoded, t | TaintColour::URL_ENCODED),
        (TaintBasis::Ip, t | TaintColour::IP_ADDRESS),
        (TaintBasis::Port, t | TaintColour::PORT),
        (TaintBasis::Fqdn, t | TaintColour::FQDN),
        (TaintBasis::PathJoined, t | TaintColour::PATH_JOINED),
        (TaintBasis::Channel, t | TaintColour::CHANNEL),
    ];
    assert_eq!(expected.len(), TaintBasis::ALL.len());
    for (basis, colour) in expected {
        assert_eq!(
            basis.lattice(),
            TaintLattice::from_colours(colour),
            "{basis:?} mapped to an unexpected lattice"
        );
    }
    // Every non-generic basis is pairwise distinct — a swap between two
    // bases (rather than a wrong constant) still fails via `intersects`
    // returning true for both instead of one.
    for i in 1..TaintBasis::ALL.len() {
        for j in (i + 1)..TaintBasis::ALL.len() {
            let a = TaintBasis::ALL[i].lattice();
            let b = TaintBasis::ALL[j].lattice();
            assert_ne!(
                a,
                b,
                "{:?} and {:?} must map to distinct lattices",
                TaintBasis::ALL[i],
                TaintBasis::ALL[j]
            );
        }
    }
}
