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

use super::*;
use tcl_lsp_core::semantic_tokens::{SemanticTokens, full_with_cu_and_analysis};
fn token_kind(name: &str) -> u32 {
    u32::try_from(
        legend_token_types()
            .iter()
            .position(|item| *item == name)
            .unwrap(),
    )
    .unwrap()
}
fn decode_semantic(st: &SemanticTokens) -> Vec<(u32, u32, u32, u32, u32)> {
    let mut line = 0u32;
    let mut col = 0u32;
    let mut out = Vec::new();
    for c in st.data.chunks(5) {
        let (dl, dc, len, kind, mods) = (c[0], c[1], c[2], c[3], c[4]);
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.push((line, col, len, kind, mods));
    }
    out
}
use std::sync::Arc;
use tcl_compiler::{
    analyser::{Analyser, AnalysisResult},
    compilation_unit::{CompilationUnit, UnitBuildOptions},
    registry_invocation::source_structure::{
        OriginalProjectClassCards, original_project_receiver_class_in_unit,
    },
};
use tcl_model::input::ResolvedAnalysisInput;

fn analyse(source: &str, environment: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let driver =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let actual =
        tcl_registry::model::ingress::resolve_environment(environment).default_context_registry();
    let context =
        Arc::new(actual.with_command_store(driver.commands().snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, "presentation-only")
}

fn method_at(
    source: &str,
    analysis: &AnalysisResult,
    cu: Option<&CompilationUnit>,
    needle: &str,
) -> bool {
    let tokens = decode_semantic(&full_with_cu_and_analysis(
        source,
        analysis.resolved_profile().unwrap(),
        analysis.resolved_registry().unwrap(),
        cu,
        Some(analysis),
    ));
    let offset = u32::try_from(source.rfind(needle).unwrap()).unwrap();
    let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
    // A braced or quoted selector is one token that includes its delimiters.
    let character = position.character.get();
    tokens.iter().any(|&(line, column, length, kind, _)| {
        line == position.line
            && (column..column + length).contains(&character)
            && kind == token_kind("method")
    })
}

#[test]
fn original_receiver_heads_keep_canonical_class_and_actual_availability() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    for source in [
        "oo::class create C {method ping {} {}}; [::C new] ping",
        "oo::class create C {method ping {} {}}; interp alias {} make {} C new; [make] ping",
        "oo::class create C {method ping {} {}}; rename C Held; [Held new] ping",
    ] {
        let current = analyse(source, "tcl8.6");
        assert!(method_at(source, &current, None, "ping"), "{source}");
        let unavailable = analyse(source, "tcl8.4");
        assert!(!method_at(source, &unavailable, None, "ping"), "{source}");
    }
    for source in [
        "oo::class create C {method ping {} {}}; proc C args {}; [C new] ping",
        "oo::class create C {method ping {} {}}; [C new; C new] ping",
        "oo::class create C {method ping {} {}}; [C new]suffix ping",
        "oo::class create C {}; [C new] new",
    ] {
        let selector = source.rsplit_once(' ').unwrap().1;
        assert!(
            !method_at(source, &analyse(source, "tcl8.6"), None, selector),
            "{source}"
        );
    }
}

#[test]
fn original_registry_and_collection_receivers_keep_selected_child_operands() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let source = "# tcl-lsp: requires Tk\npackage require Tk\n[listbox .l] curselection";
    let current = analyse(source, "tcl8.6");
    assert!(method_at(source, &current, None, "curselection"));
    let unknown = "# tcl-lsp: requires Tk\npackage require Tk\nproc listbox args {}; [listbox .l] curselection";
    assert!(!method_at(
        unknown,
        &analyse(unknown, "tcl8.6"),
        None,
        "curselection"
    ));

    let collision = "# tcl-lsp: requires Tk\npackage require Tk\noo::class create listbox {}; [listbox new] curselection";
    assert!(!method_at(
        collision,
        &analyse(collision, "tcl8.6"),
        None,
        "curselection"
    ));

    let source = "oo::class create C {method ping {} {}}; dict set items key [C new]; [dict get $items key] ping";
    let analysis = analyse(source, "tcl8.6");
    let input = analysis.resolved_input.as_ref().unwrap();
    let registry = input.borrowed_context_registry().commands();
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        input,
    );
    assert!(tcl_compiler::object_types::object_collection_classes(&unit).contains_key("items"));
    assert!(method_at(source, &analysis, Some(&unit), "ping"));
    let nested = source.replace("get $items key]", "get $items key inner]");
    assert!(!method_at(
        &nested,
        &analyse(&nested, "tcl8.6"),
        None,
        "ping"
    ));
}

#[test]
fn project_collection_receiver_refusal_is_not_recovered_without_providers() {
    super::super::install_surfaces();
    let source = "oo::class create C {method ping {} {}}; dict set items key [C new]; [dict get $items key] ping";
    let analysis = Analyser::new().analyse(source, "tcl");
    let input = analysis.resolved_input.as_ref().unwrap();
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: analysis.resolved_registry().unwrap(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        input,
    );
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    )
    .pop()
    .unwrap();
    let foreign = Analyser::new().analyse("oo::class create C {method ping {} {}}", "tcl");
    let providers = [OriginalProjectClassCards::capture(&foreign).unwrap()];
    // The same owner selects the local element class without providers, and
    // refuses it once an independent equal-name provider is present.
    assert!(
        original_project_receiver_class_in_unit(source, &analysis, &command, &[], Some(&unit))
            .is_some_and(|class| class.collection_source().is_some())
    );
    assert!(
        original_project_receiver_class_in_unit(
            source,
            &analysis,
            &command,
            &providers,
            Some(&unit)
        )
        .is_none()
    );
    let tokens = decode_semantic(&tcl_lsp_core::semantic_tokens::full_with_cu_and_facts(
        source,
        analysis.resolved_profile().unwrap(),
        analysis.resolved_registry().unwrap(),
        Some(&unit),
        tcl_lsp_core::semantic_tokens::WorkspaceTokenFacts {
            classes: Some(analysis.class_hierarchy()),
            proc_roles: None,
            named_instances: None,
            project_classes: Some(&providers),
            analysis: Some(&analysis),
        },
    ));
    let offset = u32::try_from(source.rfind("ping").unwrap()).unwrap();
    let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
    assert!(!tokens.iter().any(|&(line, column, _, kind, _)| {
        line == position.line && column == position.character.get() && kind == token_kind("method")
    }));
}

#[test]
fn original_receiver_class_receipt_cannot_be_replaced_by_foreign_hierarchy_metadata() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let source = "oo::class create C {method ping {} {}}; [C new] ping";
    let current = analyse(source, "tcl8.6");
    assert!(method_at(source, &current, None, "ping"));
    let foreign = analyse(
        "oo::class create C {method ping {} {return FOREIGN}}",
        "tcl8.6",
    );
    assert!(
        foreign
            .class_hierarchy()
            .method_target("::C", "ping")
            .is_some()
    );
    let tokens = decode_semantic(&tcl_lsp_core::semantic_tokens::full_with_cu_and_facts(
        source,
        current.resolved_profile().unwrap(),
        current.resolved_registry().unwrap(),
        None,
        tcl_lsp_core::semantic_tokens::WorkspaceTokenFacts {
            classes: Some(foreign.class_hierarchy()),
            proc_roles: None,
            named_instances: None,
            project_classes: None,
            analysis: Some(&current),
        },
    ));
    let offset = u32::try_from(source.rfind("ping").unwrap()).unwrap();
    let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
    assert!(!tokens.iter().any(|&(line, column, _, kind, _)| {
        line == position.line && column == position.character.get() && kind == token_kind("method")
    }));
}

#[test]
fn original_receiver_heads_keep_actual_leading_bom_policy() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let source = "\u{feff}oo::class create C {method ping {} {}}; [C new] ping";
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    for (leading_bom, expected) in [
        (tcl_lexer::LeadingBom::Skip, true),
        (tcl_lexer::LeadingBom::Content, false),
    ] {
        let config = tcl_lexer::LexerConfig {
            leading_bom,
            ..tcl_lexer::LexerConfig::for_profile(Some(profile))
        };
        let input = ResolvedAnalysisInput::new(profile, profile, Arc::clone(&context), config);
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, "presentation-only");
        assert_eq!(method_at(source, &analysis, None, "ping"), expected);
    }
}

#[test]
fn original_receiver_public_tokens_refuse_populated_unavailable_and_stale_source() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let source = "oo::class create C {method ping {} {}}; [C new] ping";
    let analysis = analyse(source, "tcl8.6");
    assert!(method_at(source, &analysis, None, "ping"));
    for withdrawn in [
        {
            let mut next = analysis.clone();
            next.resolved_input = None;
            next
        },
        {
            let mut next = analysis.clone();
            next.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
                environment: "tcl8.6".into(),
                overlay: 999,
            });
            next
        },
        {
            let mut next = analysis.clone();
            next.body_lexer_config = Some(tcl_lexer::LexerConfig::for_profile(Some(
                tcl_catalogue::profile_for_dialect("jim"),
            )));
            next
        },
    ] {
        assert_eq!(
            full_with_cu_and_analysis(
                source,
                tcl_dialect::DialectProfile::plain_tcl(),
                analysis.resolved_registry().unwrap(),
                None,
                Some(&withdrawn)
            )
            .data,
            [] as [u32; 0]
        );
    }
    assert_eq!(
        full_with_cu_and_analysis(
            &source.replace("new]", "create other]"),
            analysis.resolved_profile().unwrap(),
            analysis.resolved_registry().unwrap(),
            None,
            Some(&analysis)
        )
        .data,
        [] as [u32; 0]
    );
}

#[test]
fn logical_receiver_method_requires_original_static_whole_selector() {
    super::super::install_surfaces();
    for selector in ["ping", "{ping}", "\"ping\""] {
        let source = format!("oo::class create C {{method ping {{}} {{}}}}; [C new] {selector}");
        assert!(
            method_at(&source, &analyse(&source, "tcl8.6"), None, "ping"),
            "{source}"
        );
    }
    for selector in ["ping$suffix", "ping[set suffix]", "{*}{ping}"] {
        let source = format!("oo::class create C {{method ping {{}} {{}}}}; [C new] {selector}");
        assert!(
            !method_at(&source, &analyse(&source, "tcl8.6"), None, "ping"),
            "{source}"
        );
    }
}
