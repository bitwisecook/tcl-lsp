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

//! Moved from `tcl-compiler/src/analyser/authenticated_report.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::AnalysisReportComparison;
use tcl_compiler::analyser::AnalysisReportUnavailable;
use tcl_compiler::analyser::AuthenticatedAnalysisReport;
use tcl_compiler::analyser::*;
mod capture_controls {
    use std::sync::Arc;
    use std::sync::Mutex;
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::analyser::AnalysisReportComparison;
    use tcl_compiler::analyser::AnalysisReportUnavailable;
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_compiler::analyser::AuthenticatedAnalysisReport;
    use tcl_compiler::analyser::ResolvedAnalysisInput;
    use tcl_compiler::analyser::*;
    use tcl_compiler::command_binding::RetainedSourceModuleBindings;
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_compiler::compilation_unit::OriginalOptimiserSourceOrigin;
    use tcl_lexer::SourceImage;
    use tcl_registry::CommandRegistry;
    use tcl_registry::RegistrySnapshot;

    #[test]
    fn recursive_call_keeps_the_unused_empty_procedures_actual_report_owner() {
        crate::install_surfaces();
        const DECLARATIONS: &str = r"proc fib {n} {
    if {$n < 2} { return $n }
    return [expr {[fib [expr {$n - 1}]] + [fib [expr {$n - 2}]]}]
}
proc empty {} {}
";
        for call in ["", "puts [fib 0]", "puts [fib 20]"] {
            let source = format!("{DECLARATIONS}{call}\n");
            let first = Analyser::new().analyse_for_report(&source, "tcl8.6");
            let second = Analyser::new().analyse_for_report(&source, "tcl8.6");
            assert_eq!(
                first.compare(&first),
                AnalysisReportComparison::Equal,
                "{call}"
            );
            assert_eq!(
                second.compare(&second),
                AnalysisReportComparison::Equal,
                "{call}"
            );
            assert_eq!(
                first.compare(&second),
                AnalysisReportComparison::Equal,
                "{call}"
            );
        }
    }

    fn native_dispatch_original_prefix(command_count: Option<usize>) -> &'static str {
        let source =
            include_str!("../../../../../samples/wasm/t3-procs/35_native_dispatch_matrix.tcl");
        let config = tcl_lexer::LexerConfig::from_grammar(
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6)
                .lexer_grammar,
        );
        let commands =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
        assert!(
            commands.len() > 17,
            "complete original native dispatch fixture"
        );
        let first_call = usize::try_from(commands[16].span.start()).unwrap();
        let following = usize::try_from(commands[17].span.start()).unwrap();
        assert_eq!(&source[first_call..following], "puts [fib 20]\n\n");
        let end = command_count.map_or(source.len(), |count| {
            usize::try_from(commands[count].span.start()).unwrap()
        });
        &source[..end]
    }
}
