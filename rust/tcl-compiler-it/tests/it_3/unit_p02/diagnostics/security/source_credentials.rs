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

//! Moved from `tcl-compiler/src/analyser/diagnostics/security/source_credentials.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::analyser::Analyser;
use tcl_compiler::analyser::Diagnostic;
use tcl_compiler::analyser::RegistrySourceDiagnosticKind;
use tcl_compiler::analyser::{AnalysisResult, DiagnosticSubject};
use tcl_core_types::DiagCode;
use tcl_model::input::ResolvedAnalysisInput;

fn input(context: Arc<tcl_registry::model::ContextRegistry>) -> ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(input.has_logical_source_name_context());
    input
}
fn current_input() -> ResolvedAnalysisInput {
    input(tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry())
}
fn analyse(source: &str, input: &ResolvedAnalysisInput) -> Analyser {
    let mut analyser = Analyser::new().with_resolved_input(input.clone());
    analyser.result = analyser.analyse(source, "tcl");
    analyser
}
fn findings(result: &AnalysisResult) -> Vec<&Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagCode::W310)
        .collect()
}
fn credential_input() -> ResolvedAnalysisInput {
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut registry = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    registry.insert(tcl_registry::CommandSpec {
        name: "credential_current",
        surface: Some(tcl_dialect::model::SpecSurface::TCL86_PLUS),
        arity: tcl_registry::Arity::at_least(0),
        options: Box::leak(
            vec![tcl_registry::hover::OptionSpec {
                name: "-headers",
                value: tcl_registry::hover::OptionValue::value("value"),
                ..tcl_registry::hover::OptionSpec::DEFAULT
            }]
            .into_boxed_slice(),
        ),
        credential_options: &["-headers"],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    registry.insert(tcl_registry::CommandSpec {
        name: "header_current",
        surface: Some(tcl_dialect::model::SpecSurface::TCL86_PLUS),
        subcommands: Box::leak(
            vec![tcl_registry::SubCommand {
                name: "insert",
                arity: tcl_registry::Arity::exact(2),
                credential_arg: Some(2),
                sensitive_headers: &["authorization"],
                ..tcl_registry::SubCommand::DEFAULT
            }]
            .into_boxed_slice(),
        ),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    input(Arc::new(baseline.with_command_store(Arc::new(registry))))
}

#[test]
fn original_credential_metadata_keeps_alias_ordinals_and_original_literal_spans() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = credential_input();
    for (source, value, argument, written) in [
        (
            "credential_current -headers {é[$literal]}",
            "{é[$literal]}",
            1,
            Some(1),
        ),
        (
            "interp alias {} take {} credential_current -headers; take {é[$literal]}",
            "{é[$literal]}",
            1,
            Some(0),
        ),
        (
            "interp alias {} take {} credential_current -headers {é[$literal]}; rename take moved; moved",
            "{é[$literal]}",
            1,
            None,
        ),
        (
            "rename credential_current Held; Held -he VALUE",
            "VALUE",
            1,
            Some(1),
        ),
        (
            "header_current insert AUTHORIZATION {é[$literal]}",
            "{é[$literal]}",
            2,
            Some(2),
        ),
        (
            "interp alias {} insert {} header_current insert authorization; insert {é[$literal]}",
            "{é[$literal]}",
            2,
            Some(0),
        ),
        (
            "interp alias {} insert {} header_current insert authorization {é[$literal]}; insert",
            "{é[$literal]}",
            2,
            None,
        ),
    ] {
        let analyser = analyse(source, &input);
        let found = findings(&analyser.result);
        assert_eq!(
            found.len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        assert_eq!(&source[found[0].span.as_range()], value);
        assert_eq!(
            found[0].fixes,
            [] as [tcl_compiler::irules_checks::CodeFix; 0]
        );
        let Some(DiagnosticSubject::RegistrySource(subject)) = found[0].subject() else {
            panic!("original credential subject")
        };
        assert_eq!(
            subject.kind(),
            RegistrySourceDiagnosticKind::CredentialLiteral
        );
        assert_eq!(subject.argument(), Some(argument));
        assert_eq!(subject.written_argument(), written);
        assert_eq!(subject.supplemental_literals(), []);
    }
}

#[test]
fn original_credential_metadata_refuses_replaced_targets_and_unknown_option_windows() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = credential_input();
    for source in [
        "proc credential_current args {return CUSTOM}; credential_current -headers VALUE",
        "namespace eval custom {proc credential_current args {return CUSTOM}}; custom::credential_current -headers VALUE",
        "interp alias {} take {} credential_current -headers; rename credential_current Held; take VALUE",
        "interp alias {} take {} credential_current -headers; rename credential_current {}; take VALUE",
        "credential_current $option -headers VALUE",
        "credential_current {*}$options -headers VALUE",
        "credential_current -unknown -headers VALUE",
        "credential_current -headers $value",
        "credential_current -headers prefix$value",
        "credential_current -headers [produce]",
        "header_current $selector authorization VALUE",
        "header_current insert $header VALUE",
        "header_current insert other VALUE",
        "header_current insert authorization $value",
        "header_current {*}$args insert authorization VALUE",
    ] {
        assert!(
            findings(&analyse(source, &input).result).is_empty(),
            "{source}"
        );
    }
}

#[test]
fn original_credential_metadata_keeps_actual_availability_and_source_correspondence() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = credential_input();
    let current = input.context_registry();
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(current.commands())),
    );
    assert!(Arc::ptr_eq(current.commands(), older.commands()));
    let source = "credential_current -headers VALUE";
    assert_eq!(findings(&analyse(source, &input).result).len(), 1);
    assert_eq!(
        findings(&analyse(source, &self::input(older)).result),
        [] as [&tcl_compiler::analyser::types::Diagnostic; 0]
    );
    // The same literal is reported on its original word under the current
    // availability, and only there.
    assert_eq!(findings(&analyse(source, &input).result).len(), 1);
    assert_eq!(
        findings(&analyse("credential_current -headers OTHER", &input).result).len(),
        1
    );
}

#[test]
fn lexical_credential_defaults_remain_independent_of_registry_selection() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    for source in [
        "mycmd -Password VALUE",
        "mycmd -token {[produced]}",
        "mycmd -token {$fixed}",
        "proc set args {}; set -secret VALUE",
    ] {
        let analyser = analyse(source, &input);
        let found = findings(&analyser.result);
        assert_eq!(found.len(), 1, "{source}");
        assert!(
            found[0].subject().is_none(),
            "lexical policy supplies no selected command proof"
        );
    }
    for source in [
        "mycmd -password $value",
        "mycmd -token pre${secret}post",
        "mycmd -token \"prefix$secret\"",
    ] {
        assert!(
            findings(&analyse(source, &input).result).is_empty(),
            "{source}"
        );
    }
    assert_eq!(
        findings(&analyse("mycmd -token [produce]", &input).result),
        [] as [&tcl_compiler::analyser::types::Diagnostic; 0]
    );
}
