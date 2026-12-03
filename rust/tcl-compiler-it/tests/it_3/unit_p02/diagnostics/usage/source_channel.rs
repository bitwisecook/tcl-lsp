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

//! Moved from `tcl-compiler/src/analyser/diagnostics/usage/source_channel.rs` (item 264a): these tests read the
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
        .filter(|diagnostic| diagnostic.code == DiagCode::W311)
        .collect()
}

#[test]
fn original_channel_configuration_keeps_available_aliases_prefixes_and_captured_values() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    for (source, argument, written, value) in [
        (
            "fconfigure $channel -encoding binary -translation crlf",
            4,
            Some(4),
            "crlf",
        ),
        (
            "chan configure $channel -encoding binary -translation {é[$literal]}",
            5,
            Some(5),
            "{é[$literal]}",
        ),
        (
            "rename fconfigure Held; Held $channel -enc binary -trans crlf",
            4,
            Some(4),
            "crlf",
        ),
        (
            "interp alias {} configure {} chan configure; configure $channel -encoding binary -translation crlf",
            5,
            Some(4),
            "crlf",
        ),
        (
            "interp alias {} configure {} fconfigure stdout -encoding binary -translation crlf; rename configure moved; moved",
            4,
            None,
            "crlf",
        ),
        (
            "fconfigure stdout -encoding utf-8 -translation auto -encoding binary -translation crlf",
            8,
            Some(8),
            "crlf",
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
            panic!("original channel option subject")
        };
        assert_eq!(
            subject.kind(),
            RegistrySourceDiagnosticKind::ChannelConfiguration
        );
        assert_eq!(subject.argument(), Some(argument));
        assert_eq!(subject.written_argument(), written);
        assert_eq!(subject.supplemental_literals(), []);
    }
}

#[test]
fn original_channel_configuration_refuses_replacements_and_unclosed_or_dynamic_values() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    for source in [
        "proc fconfigure args {}; fconfigure stdout -encoding binary -translation crlf",
        "namespace eval custom {proc fconfigure args {}}; custom::fconfigure stdout -encoding binary -translation crlf",
        "interp alias {} configure {} fconfigure; rename fconfigure Held; configure stdout -encoding binary -translation crlf",
        "interp alias {} configure {} fconfigure; rename fconfigure {}; configure stdout -encoding binary -translation crlf",
        "chan $selector stdout -encoding binary -translation crlf",
        "fconfigure stdout -encoding binary -translation $mode",
        "fconfigure stdout -encoding $mode -translation crlf",
        "fconfigure stdout -encoding binary -translation crlf -encoding $mode",
        "fconfigure stdout -encoding binary -translation crlf -translation binary",
        "fconfigure stdout -encoding binary -translation crlf -encoding utf-8",
        "fconfigure stdout -encoding binary -translation",
        "fconfigure stdout -encoding binary -translation crlf $option value",
        "fconfigure stdout -encoding binary -translation crlf -unknown value",
        "fconfigure stdout -encoding binary -translation crlf {*}$options",
    ] {
        assert!(
            findings(&analyse(source, &input).result).is_empty(),
            "{source}"
        );
    }
}

#[test]
fn original_channel_configuration_keeps_actual_availability_and_source_grammar() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut registry = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut configured = registry.get("fconfigure").unwrap().clone();
    configured.name = "configuration_current";
    configured.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    registry.insert(configured);
    let current = Arc::new(baseline.with_command_store(Arc::new(registry)));
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(current.commands())),
    );
    assert!(Arc::ptr_eq(current.commands(), older.commands()));
    let source = "configuration_current stdout -encoding binary -translation crlf";
    let input = self::input(current);
    assert_eq!(findings(&analyse(source, &input).result).len(), 1);
    assert_eq!(
        findings(&analyse(source, &self::input(older)).result),
        [] as [&tcl_compiler::analyser::types::Diagnostic; 0]
    );
}
