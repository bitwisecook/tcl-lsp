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

//! A class definition that only declares members changes no command, unless
//! the program replaced a member's own command.

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_nav::definition::definition;

const VICTIM: &str = "proc victim {} {}\n";

/// The line of the definition of the `victim` call that ends `source`.
fn victim_line(source: &str, dialect: &str) -> Option<u32> {
    crate::install_surfaces();
    let analysis = Analyser::new().analyse(source, dialect);
    let line = u32::try_from(source.matches('\n').count()).unwrap();
    definition(source, line, 1, &analysis)
        .first()
        .map(|range| range.start_line)
}

#[test]
fn a_stock_member_keeps_every_command() {
    for body in [
        "method m {} {}",
        "constructor {} {}",
        "destructor {}",
        "variable v",
        "export m",
        "unexport m",
        "forward f m",
        "superclass B",
        "mixin B",
        "filter m",
        "deletemethod m",
        "renamemethod m n",
        "{method m {} {}; self {method n {} {}}}",
        "{self method n {} {}}",
        "self {method n {} {}}",
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            let source = format!(
                "{VICTIM}oo::class create B\nproc p {{c}} {{\n    oo::define $c {body}\n    victim\n}}\noo::define $argv {body}\nvictim"
            );
            assert_eq!(victim_line(&source, dialect), Some(0), "{dialect}: {body}");
        }
    }
}

/// tclsh 8.6 and 9.0: the second `victim` is `invalid command name "victim"`.
#[test]
fn a_replaced_member_may_delete_a_command() {
    for body in ["method m {} {}", "{method m {} {}}"] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            let source = format!(
                "{VICTIM}oo::class create C\nrename ::oo::define::method ::stock\nproc ::oo::define::method args {{rename ::victim {{}}}}\noo::define C {body}\nvictim"
            );
            assert_eq!(victim_line(&source, dialect), None, "{dialect}: {body}");
        }
    }
}
