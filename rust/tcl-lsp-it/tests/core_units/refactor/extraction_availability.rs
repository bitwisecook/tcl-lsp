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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_edit::refactor::{RefactorEdit, extract_variable};
use tcl_lexer::{LexerConfig, LineIndex};
use tcl_registry::CommandRegistry;

#[test]
fn logical_extraction_keeps_supplied_availability_and_source_configuration() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let mut registry = CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        surface: registry.get("dict").unwrap().surface,
        ..registry.get("set").unwrap().clone()
    });
    let commands = registry.snapshot().shared_registry();
    let current = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .with_command_store(std::sync::Arc::clone(&commands)),
    );
    let older = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4").with_command_store(commands),
    );
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = LexerConfig {
        braced_var: tcl_dialect::BracedVarStyle::FirstClose,
        ..LexerConfig::for_file_grammar(profile.grammar)
    };
    let source = "puts {salt and pepper}";
    let index = LineIndex::new(source);
    let end = u32::try_from(source.len()).unwrap();
    let analyse = |context| {
        let input = tcl_model::input::ResolvedAnalysisInput::new(profile, profile, context, config);
        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name)
    };
    let analysis = analyse(std::sync::Arc::clone(&current));
    let action = extract_variable(source, (5, end), "seasoning", &analysis, &index)
        .expect("available source setter");
    assert!(action.disabled.is_none());
    assert_eq!(
        action.try_apply(source).unwrap(),
        "set seasoning {salt and pepper}\nputs $seasoning"
    );
    assert!(extract_variable(source, (5, end), "seasoning", &analyse(older), &index).is_none());
    assert!(analysis.allows_retained_logical_declaration_advice());

    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(extract_variable(source, (5, end), "seasoning", &missing, &index).is_none());
    let mut foreign = analysis.clone();
    foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
        config,
    ));
    assert!(extract_variable(source, (5, end), "seasoning", &foreign, &index).is_none());
    let mut stale = analysis;
    stale.body_lexer_config.as_mut().unwrap().braced_var = tcl_dialect::BracedVarStyle::Tcl9Nesting;
    assert!(extract_variable(source, (5, end), "seasoning", &stale, &index).is_none());
}

#[test]
fn original_variable_extraction_needs_the_stock_setter_and_a_literal_prefix() {
    crate::install_surfaces();
    // Implementation contract: naming.refactor.original-variable-extraction-permission
    // docs/design/analysis/name-resolution-proofs/refactor-original-variable-extraction-permission.md
    for (source, allowed) in [
        ("proc p {} {puts literal}; p", true),
        ("proc p {} {puts literal; puts $result}; p", true),
        ("proc p {} {proc set {args} {}; puts literal}; p", false),
        ("proc p {} {puts [unknown]}; p", true),
        ("proc p {} {list [first] [unknown]}; p", false),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let start = u32::try_from(
            source
                .find("literal")
                .or_else(|| source.find("[unknown]"))
                .unwrap(),
        )
        .unwrap();
        let length = if source.get(start as usize..).unwrap().starts_with("literal") {
            7
        } else {
            9
        };
        let action = extract_variable(
            source,
            (start, start + length),
            "café",
            &analysis,
            &LineIndex::new(source),
        )
        .unwrap();
        assert_eq!(action.disabled.is_none(), allowed, "{source}");
        assert_eq!(action.edits != [] as [RefactorEdit; 0], allowed, "{source}");
        assert!(
            extract_variable(
                &format!("#{source}"),
                (start, start + length),
                "result",
                &analysis,
                &LineIndex::new(source)
            )
            .is_none()
        );
    }
}
