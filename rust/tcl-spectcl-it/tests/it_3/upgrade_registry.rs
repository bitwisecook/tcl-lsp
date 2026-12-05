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

//! `tcl spec upgrade --restyle` against the live registry: a pack that is a
//! program is refused whole, byte-identical.

use tcl_spectcl::upgrade::{UpgradeOptions, UpgradeStatus, upgrade_source};

/// D13 / E-R12: a programmed pack is never rewritten. Its rows are not
/// translated either — the whole file is refused, byte-identical.
#[test]
fn restyle_refuses_a_programmed_pack() {
    crate::install_surfaces();
    let source = "speclib probe 2.3 {\n\
                      set version 1.0\n\
                      foreach name {alpha beta} {\n\
                      \x20   command $name { arity 0 }\n\
                      }\n\
                      }\n";
    let outcome = upgrade_source(
        source,
        &UpgradeOptions {
            restyle: true,
            ..UpgradeOptions::default()
        },
    );
    assert_eq!(outcome.status, UpgradeStatus::Refused, "{outcome:#?}");
    assert_eq!(outcome.source, source, "nothing is rewritten");
    assert!(!outcome.restyled);
    assert!(
        outcome
            .refusals
            .iter()
            .any(|refusal| refusal.message.contains("E-R12")),
        "{:?}",
        outcome.refusals
    );
    // Without `--restyle` the same file is simply current.
    let plain = upgrade_source(source, &UpgradeOptions::default());
    assert_eq!(plain.status, UpgradeStatus::AlreadyCurrent, "{plain:#?}");
}

/// E-R12, per word: a computed word anywhere in the pack — a `[list …]`
/// body, a `$var` in a nested option row, a substituting quoted word —
/// makes it a program, and a program is never rewritten, whatever its
/// head words look like.
#[test]
fn restyle_refuses_a_computed_word_at_any_depth() {
    crate::install_surfaces();
    let programmed = [
        "speclib probe 2.3 {\n command demo [list arity 1]\n}\n",
        "speclib probe 2.3 {\n\
             set flag -nocase\n\
             command demo {\n\
             \x20   arity 1\n\
             \x20   option $flag -takes none\n\
             }\n\
             }\n",
        "speclib probe 2.3 {\n\
             command demo {\n\
             \x20   arity 1\n\
             \x20   subcommand sub {\n\
             \x20       option [list -nocase] -takes none\n\
             \x20   }\n\
             }\n\
             }\n",
        "speclib probe 2.3 {\n\
             set x 1\n\
             command demo {\n\
             \x20   arity \"$x..\"\n\
             }\n\
             }\n",
    ];
    for source in programmed {
        let outcome = upgrade_source(
            source,
            &UpgradeOptions {
                restyle: true,
                ..UpgradeOptions::default()
            },
        );
        assert_eq!(
            outcome.status,
            UpgradeStatus::Refused,
            "{source}\n{outcome:#?}"
        );
        assert_eq!(outcome.source, source, "nothing is rewritten");
        assert!(
            outcome
                .refusals
                .iter()
                .any(|refusal| refusal.message.contains("E-R12")),
            "{source}\n{:?}",
            outcome.refusals
        );
    }
    // Braced bodies at every level are verbatim data, so a canonical pack
    // with nested blocks and braced prose still restyles.
    let canonical = "speclib probe 2.3 {\n\
                         command demo {\n\
                         \x20   arity 1\n\
                         \x20   hover { summary {Costs $5 [really].} }\n\
                         \x20   subcommand sub {\n\
                         \x20       option -nocase -takes none\n\
                         \x20   }\n\
                         }\n\
                         }\n";
    let outcome = upgrade_source(
        canonical,
        &UpgradeOptions {
            restyle: true,
            ..UpgradeOptions::default()
        },
    );
    assert_eq!(outcome.status, UpgradeStatus::Restyled, "{outcome:#?}");
    assert!(outcome.restyled);
    assert!(
        outcome.source.contains("summary {Costs $5 [really].}"),
        "{}",
        outcome.source
    );
}
