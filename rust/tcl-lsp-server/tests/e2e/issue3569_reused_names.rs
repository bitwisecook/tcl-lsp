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

//! #3569: another file's calls when a `rename` frees a procedure's name for a
//! second one. tclsh 9.0 loads the whole file first, so there the name is
//! always the last procedure, and only the renamed name is the first.

use crate::common::{Lsp, unique_uri};
use crate::issue2992_ensembles::{edit_sites, reference_sites};

type Site = (usize, u64, u64);

/// Two files and the sites of each procedure that `p` stands for in turn: file 0
/// is `owner` and file 1 is `caller`.
struct Program {
    owner: &'static str,
    caller: &'static str,
    /// The sites named `p`, then those that name it otherwise.
    procedures: &'static [(&'static [Site], &'static [Site])],
}

const PROGRAMS: &[Program] = &[
    Program {
        owner: "proc p {} {return old}\nputs [p]\nrename p oldp\nproc p {} {return new}\nputs [p][oldp]\n",
        caller: "puts [p][oldp]\nproc q {} {return [p][oldp]}\n",
        procedures: &[
            (
                &[(0, 0, 5), (0, 1, 6), (0, 2, 7)],
                &[(0, 4, 9), (1, 0, 9), (1, 1, 22)],
            ),
            (&[(0, 3, 5), (0, 4, 6), (1, 0, 6), (1, 1, 19)], &[]),
        ],
    },
    Program {
        owner: "proc p {} {return old}\nputs [p]\nrename p {}\nproc p {} {return new}\nputs [p]\n",
        caller: "puts [p]\n",
        procedures: &[
            (&[(0, 0, 5), (0, 1, 6), (0, 2, 7)], &[]),
            (&[(0, 3, 5), (0, 4, 6), (1, 0, 6)], &[]),
        ],
    },
    Program {
        owner: "namespace eval a {\nproc p {} {return old}\nrename p oldp\nproc p {} {return new}\nputs [p][oldp]\n}\n",
        caller: "namespace eval a {puts [p][oldp]}\n",
        procedures: &[
            (&[(0, 1, 5), (0, 2, 7)], &[(0, 4, 9), (1, 0, 27)]),
            (&[(0, 3, 5), (0, 4, 6), (1, 0, 24)], &[]),
        ],
    },
    Program {
        owner: "proc p {} {return 1}\nrename p p1\nproc p {} {return 2}\nrename p p2\nproc p {} {return 3}\nputs [p][p1][p2]\n",
        caller: "puts [p][p1][p2]\n",
        procedures: &[
            (&[(0, 0, 5), (0, 1, 7)], &[(0, 5, 9), (1, 0, 9)]),
            (&[(0, 2, 5), (0, 3, 7)], &[(0, 5, 13), (1, 0, 13)]),
            (&[(0, 4, 5), (0, 5, 6), (1, 0, 6)], &[]),
        ],
    },
    // One procedure, declared twice.
    Program {
        owner: "proc p {} {return old}\nputs [p]\nproc p {} {return new}\nputs [p]\n",
        caller: "puts [p]\n",
        procedures: &[(
            &[(0, 0, 5), (0, 1, 6), (0, 2, 5), (0, 3, 6), (1, 0, 6)],
            &[],
        )],
    },
];

#[test]
fn a_reused_name_is_the_last_procedure_in_another_file_3569() {
    for Program {
        owner,
        caller,
        procedures,
    } in PROGRAMS
    {
        let mut lsp = Lsp::tcl();
        let uris = [unique_uri("tcl"), unique_uri("tcl")];
        lsp.open_ready(&uris[0], owner);
        lsp.open_ready(&uris[1], caller);
        let located = |sites: &[Site]| {
            let mut sites: Vec<_> = sites
                .iter()
                .map(|&(file, line, ch)| (uris[file].clone(), line, ch))
                .collect();
            sites.sort();
            sites
        };
        for (named, moved) in *procedures {
            for &(file, line, ch) in named.iter().chain(*moved) {
                let (line, ch) = (u32::try_from(line).unwrap(), u32::try_from(ch).unwrap());
                let from = format!("from {file}:{line}:{ch} of\n{owner}---\n{caller}");
                let found = lsp.references(&uris[file], line, ch, true);
                assert_eq!(
                    reference_sites(&found),
                    located(&[*named, *moved].concat()),
                    "{from}"
                );
                let renamed = lsp.rename(&uris[file], line, ch, "fresh");
                assert_eq!(edit_sites(&renamed), located(named), "{from}");
            }
        }
    }
}
