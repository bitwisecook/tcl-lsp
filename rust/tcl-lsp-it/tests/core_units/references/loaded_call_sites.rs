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

use std::sync::Arc;
use tcl_binding::command_binding::SourceAnalysisEntry;
use tcl_diagnostics::analyser::Analyser;
use tcl_ide_edit::rename::prepare_rename;
use tcl_model::input::TrustedSourceModuleLoader;

#[test]
fn loaded_terminal_can_report_an_external_call_without_local_edit_authority() {
    super::super::install_surfaces();
    let source = "proc greet {} {return local}\nsource provider.tcl\nset cmd greet\n$cmd\n";
    let entry = Arc::new(SourceAnalysisEntry {
        trusted_source_modules: vec![TrustedSourceModuleLoader::new(
            tcl_dialect::model::Family::Tcl,
            "provider.tcl".to_owned(),
            None,
            "loaded-provider".to_owned(),
            &Arc::from("proc greet {} {return loaded}"),
        )],
        native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
            mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
            ..Default::default()
        },
        ..Default::default()
    });
    let analysis = Analyser::new()
        .with_source_analysis_entry(entry)
        .analyse(source, "tcl8.6");
    assert!(prepare_rename(source, 2, 9, &analysis).is_none());

    let local = "proc greet {} {return local}\nset cmd greet\n$cmd\n";
    let local_analysis = Analyser::new().analyse(local, "tcl8.6");
    assert!(prepare_rename(local, 1, 9, &local_analysis).is_some());
}
