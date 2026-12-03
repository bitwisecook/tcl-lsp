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

use super::{analyse, references};

#[test]
fn retained_proc_redefinitions_keep_original_reference_sets_separate() {
    super::super::install_surfaces();
    let source = "proc p {} {return OLD}\np\nrename p old\nproc p {} {return NEW}\nold\np\n";
    let analysis = analyse(source);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let old = references(source, profile, 0, 5, &analysis, true);
    assert!(old.iter().any(|r| r.start_line == 4), "{old:?}");
    assert!(old.iter().all(|r| r.start_line != 5), "{old:?}");
    let new = references(source, profile, 3, 5, &analysis, true);
    assert!(new.iter().any(|r| r.start_line == 5), "{new:?}");
    assert!(new.iter().all(|r| r.start_line != 4), "{new:?}");
}

#[test]
fn retained_builtin_wrapper_cannot_borrow_an_old_class_name() {
    super::super::install_surfaces();
    let source = "oo::class create C {}\nrename C saved\ninterp alias {} C {} list\nC VALUE\n";
    let analysis = analyse(source);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let refs = references(source, profile, 0, 17, &analysis, true);
    assert!(refs.iter().all(|r| r.start_line != 3), "{refs:?}");
}
