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

//! Moved from `tcl-compiler/src/analyser/diagnostic_subject.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

mod tests {}

mod user_source_call_controls {

    use tcl_diagnostics::analyser::Analyser;
    use tcl_model::input::ResolvedAnalysisInput;

    #[test]
    fn conditional_user_signature_keeps_real_alias_prefix_and_written_extents() {
        crate::install_surfaces();
        for logical in [false, true] {
            let source =
                "proc target {a b c} {}; interp alias {} selected {} target first second; selected";
            let profile = if logical {
                tcl_dialect::DialectProfile::plain_tcl()
            } else {
                tcl_dialect::DialectProfile::find("tcl8.6").unwrap()
            };
            let input = ResolvedAnalysisInput::new(
                profile,
                profile,
                tcl_registry::model::ingress::resolve_environment("tcl8.6")
                    .default_context_registry(),
                tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            );
            let result = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, "tcl");
            let subject = result
                .diagnostics
                .iter()
                .find_map(|diagnostic| diagnostic.user_source_arity())
                .unwrap();
            assert_eq!(subject.is_logical_source(), logical);
            assert_eq!(subject.captured_argument_count(), 2);
            assert_eq!(subject.declared_arity().min, 3);
            assert_eq!(subject.original_words().len(), 1);
            assert!(subject.matches_source(source, &result));
            assert!(!subject.matches_source(&format!("{source} changed"), &result));
            assert!(subject.obligations().contains(
                &tcl_binding::command_binding::SourceCommandTransitionObligation::UnavailableActualLookup
            ));
            let complete = Analyser::new()
                .with_resolved_input(input)
                .analyse(&format!("{source} third"), "tcl");
            assert!(
                !complete
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.user_source_arity().is_some())
            );
        }
    }
}
