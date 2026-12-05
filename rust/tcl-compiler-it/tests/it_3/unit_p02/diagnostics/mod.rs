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

//! Moved from `tcl-compiler/src/analyser/diagnostics.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

mod complete_cu_input_tests {
    use super::support::{code_spans, reports};
    use tcl_core_types::DiagCode;
    use tcl_diagnostics::analyser::Analyser;
    use tcl_model::input::ResolvedAnalysisInput;

    const SOURCE: &str = "proc f {} {set path literal.tcl; source $path}";

    fn input() -> ResolvedAnalysisInput {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        )
    }

    #[test]
    fn actual_diagnostic_cu_construction_retains_the_complete_source_input() {
        crate::install_surfaces();
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        // Conditional source contents only, independently of Native execution.
        let input = input();
        let result = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(SOURCE, "display-only");
        assert_eq!(result.resolved_input.as_ref(), Some(&input));
        assert!(
            result.diagnostics.iter().all(|d| d.code != DiagCode::W300),
            "the retained Logical setter contents refine its own original read"
        );
        // The same read with no retained setter stays a dynamic source path.
        let dynamic = "proc f {path} {source $path}";
        let result = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(dynamic, "display-only");
        assert_eq!(result.resolved_input.as_ref(), Some(&input));
        assert_eq!(code_spans(dynamic, "tcl8.6", DiagCode::W300), ["$path"]);
        assert!(reports(dynamic, "tcl8.6", DiagCode::W300));
    }
}

mod original_logical_command_availability_tests {
    use super::support::code_spans;
    use tcl_core_types::DiagCode;

    /// Whether a read of `name` straight after `call` (in a procedure, after
    /// `prefix`) is reported as read-before-set. A call whose body the unit
    /// holds cannot create the name it is handed; a call it does not hold
    /// might, so the report is withdrawn for that name.
    pub(super) fn read_after_call_reported(prefix: &str, call: &str, name: &str) -> bool {
        let source = format!("{prefix}proc subject {{}} {{{call}; puts ${name}}}");
        code_spans(&source, "tcl8.6", DiagCode::W210)
            .iter()
            .any(|span| *span == format!("${name}"))
    }

    #[test]
    fn original_logical_body_availability_uses_closed_root_and_nested_captured_targets() {
        crate::install_surfaces();
        // naming.compiler.original-positioned-callee-body-availability
        // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
        for (prefix, call) in [
            ("", "package require Tcl"),
            ("interp alias {} ensure {} package require; ", "ensure Tcl"),
        ] {
            assert!(
                read_after_call_reported(prefix, call, "Tcl"),
                "{prefix}{call}: a known registry callee does not create `Tcl`"
            );
        }
    }

    #[test]
    fn original_logical_procedure_body_availability_keeps_the_selected_declaration_separate_from_allocation()
     {
        crate::install_surfaces();
        // naming.compiler.original-positioned-callee-body-availability
        // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
        for (prefix, call) in [
            ("proc available {a} {}; ", "available local_name"),
            (
                "proc available {a} {}; interp alias {} ensure {} available; ",
                "ensure local_name",
            ),
        ] {
            assert!(
                read_after_call_reported(prefix, call, "local_name"),
                "{prefix}{call}: a held procedure body does not create the name it is handed"
            );
        }
    }

    #[test]
    fn original_logical_body_availability_refuses_absent_and_opaque_original_callees() {
        crate::install_surfaces();
        // naming.compiler.original-positioned-callee-body-availability
        // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
        for (prefix, call) in [
            ("rename puts hidden; ", "puts local_name"),
            (
                "proc available {a} {}; rename available {}; ",
                "available local_name",
            ),
        ] {
            assert!(
                !read_after_call_reported(prefix, call, "local_name"),
                "{prefix}{call}: the callee is withdrawn, so the name may be created"
            );
        }
        // An unrelated unresolved call spells no name, so the read still reports.
        assert!(read_after_call_reported(
            "",
            "mystery; puts local_name",
            "local_name"
        ));
    }
}

mod dataflow;
mod fp;
mod helpers;
mod original_control_advice;
mod original_positioned_callee;
mod original_roles;
mod proven;
mod security;
mod support;
mod unresolved;
mod usage;
mod validity;
mod var_command;
mod version_gate;
mod widget_command;
