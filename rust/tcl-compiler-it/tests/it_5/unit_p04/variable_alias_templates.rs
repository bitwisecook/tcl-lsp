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

//! Moved from `tcl-compiler/src/analyser/variable_alias_templates.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use std::collections::HashSet;
use tcl_compiler::analyser::AnalysisResult;

use tcl_compiler::analyser::*;
use tcl_compiler::command_binding::SourceOriginalVariableFrame;
use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
use tcl_compiler::signature_scan::variable_symbol::OriginalVariableAliasAdvice;

use tcl_compiler::signature_scan::variable_symbol::OriginalVariableAliasTemplate;
use tcl_compiler::signature_scan::variable_symbol::OriginalVariableSymbolReceiver;

use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;
use tcl_names::origin::ExecutedScriptMapping;

use tcl_compiler::analyser::Analyser;
use tcl_compiler::signature_scan::variable_symbol::{
    OriginalVariableAliasTemplateObligation, SignatureSourceVariableSlot,
};

#[test]
fn logical_alias_templates_keep_actual_procedure_and_namespace_source_frames() {
    crate::install_surfaces();
    for source in [
        "proc p {i} {upvar ::N::array($i) local; puts $local}; proc other {} {puts $local}",
        "namespace eval N {namespace upvar ::other remote local; puts $local}; namespace eval N {puts $local}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let image = SourceImage::document(source);
        let config = analysis.body_lexer_config.unwrap();
        let templates = analysis
            .original_variable_alias_templates_in_source(&image, config)
            .unwrap();
        let read = u32::try_from(source.find("$local").unwrap()).unwrap();
        let other = u32::try_from(source.rfind("$local").unwrap()).unwrap();
        let template = templates
            .iter()
            .find(|template| template.span().start() == read)
            .unwrap_or_else(|| panic!("genuine Logical source alias: {source}: {templates:?}"));
        assert_eq!(template.local_name().as_bytes(), b"local");
        assert_ne!(template.obligations(), []);
        assert!(
            templates
                .iter()
                .all(|template| template.span().start() != other)
        );
        assert_source_guards(source, &analysis, config, &image);
    }
    let source = "proc p {} {upvar ::one value; upvar ::two value; puts $value}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let templates = analysis
        .original_variable_alias_templates_in_source(
            &SourceImage::document(source),
            analysis.body_lexer_config.unwrap(),
        )
        .unwrap();
    let read = u32::try_from(source.find("$value").unwrap()).unwrap();
    let template = templates
        .iter()
        .find(|template| template.span().start() == read)
        .unwrap();
    assert_eq!(
        template
            .target_symbol()
            .checked_c_namespace_key()
            .as_deref(),
        Some("::two")
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn logical_alias_templates_reborrow_source_cards_without_ordinary_alias_authority() {
    crate::install_surfaces();
    let source = "proc p {i} {upvar ::n::a($i) data; puts $data}; proc q {i} {upvar ::n::b($i) data; puts $data}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    assert_eq!(
        analysis.original_variable_alias_receipts,
        [] as [tcl_compiler::signature_scan::variable_symbol::OriginalVariableAliasReceipt; 0]
    );
    let templates = analysis
        .original_variable_alias_templates_in_source(&image, config)
        .unwrap();
    let reads = [
        source.find("$data").unwrap(),
        source.rfind("$data").unwrap(),
    ]
    .map(|offset| {
        templates
            .iter()
            .find(|template| template.span().start() == u32::try_from(offset).unwrap())
            .unwrap()
    });
    assert_ne!(reads[0].original_frame(), reads[1].original_frame());
    for (read, target) in reads.into_iter().zip(["::n::a", "::n::b"]) {
        assert_eq!(
            read.target_symbol().checked_c_namespace_key().as_deref(),
            Some(target)
        );
        assert!(read.target_name_input().original_word_key().is_none());
        assert!(read.target_name_input().produced_value().is_none());
        assert_eq!(read.obligations().len(), 3);
        let ordinary = analysis
            .original_variable_symbol_in_source(&image, config, read.span().start())
            .unwrap();
        assert_ne!(ordinary.symbol(), read.target_symbol());
        assert!(ordinary.original_alias_declaration_span().is_none());
    }
    let mut missing_source = analysis.clone();
    missing_source
        .original_variable_alias_source_operands
        .clear();
    assert_eq!(
        missing_source
            .original_variable_alias_templates_in_source(&image, config)
            .unwrap(),
        [] as [tcl_compiler::signature_scan::variable_symbol::OriginalVariableAliasTemplate; 0]
    );
    assert_source_guards(source, &analysis, config, &image);
}

#[cfg(any())] // P04-TODO
#[test]
fn logical_alias_templates_veto_newer_unknown_locals_and_dynamic_targets() {
    crate::install_surfaces();
    for body in [
        "upvar ::n::a data; upvar ::n::b $which; puts $data",
        "upvar ::n::a data; upvar $target data; puts $data",
        "upvar ::n::a data; if 1 {upvar ::n::b data}; puts $data",
    ] {
        let source = format!("proc p {{which target}} {{{body}}}");
        let analysis = Analyser::new().analyse(&source, "tcl");
        let templates = analysis
            .original_variable_alias_templates_in_source(
                &SourceImage::document(&source),
                analysis.body_lexer_config.unwrap(),
            )
            .unwrap();
        let read = u32::try_from(source.find("$data").unwrap()).unwrap();
        assert!(
            templates
                .iter()
                .all(|template| template.span().start() != read),
            "{body}"
        );
        assert_eq!(
            analysis.original_variable_alias_receipts,
            [] as [tcl_compiler::signature_scan::variable_symbol::OriginalVariableAliasReceipt; 0]
        );
    }
}

#[cfg(any())] // P04-TODO
#[test]
fn original_alias_source_templates_keep_unknown_elements_and_source_order_separate() {
    crate::install_surfaces();
    // Implementation contract: naming.variable.original-alias-source-template
    // docs/design/analysis/name-resolution-proofs/original-alias-source-template.md
    let source = "proc p {i} {upvar ::n::a($i) data; lappend data value; puts $data}; proc sibling {} {puts $data}";
    for version in tcl_dialect::TclVersion::ALL {
        let analysis = Analyser::new().analyse(source, version.dialect_profile_name());
        let config = analysis.body_lexer_config.unwrap();
        let image = SourceImage::document(source);
        let templates = analysis
            .original_variable_alias_templates_in_source(&image, config)
            .unwrap_or_else(|| panic!("{}", version.dialect_profile_name()));
        let expected = [
            source.find(" data;").unwrap() + 1,
            source.find("data value").unwrap(),
            source.find("$data").unwrap(),
        ];
        assert_eq!(
            templates
                .iter()
                .map(|template| usize::try_from(template.span().start()).unwrap())
                .collect::<Vec<_>>(),
            expected,
            "{}",
            version.dialect_profile_name()
        );
        for template in &templates {
            assert_eq!(template.local_name().as_bytes(), b"data");
            let SignatureSourceVariableSlot::C { namespace, simple } =
                template.target_symbol().slot()
            else {
                panic!("wrong naming domain");
            };
            assert_eq!(
                namespace.as_segments(),
                [tcl_core_types::NameBytes::from(&b"n"[..])]
            );
            assert_eq!(simple.as_bytes(), b"a");
            assert!(template.target_name_input().original_word_key().is_none());
            assert!(template.target_name_input().produced_value().is_none());
            assert!(
                template
                    .obligations()
                    .contains(&OriginalVariableAliasTemplateObligation::UnavailableTargetCell)
            );
        }
        assert!(templates[0].is_declaration());
        assert!(!templates[1].is_declaration() && !templates[2].is_declaration());
        assert_source_guards(source, &analysis, config, &image);
        assert_source_order_guards(version);
    }
}
#[test]
fn original_alias_templates_join_qualified_targets_in_their_current_source_frame() {
    crate::install_surfaces();
    // naming.variable.original-alias-source-template
    // docs/design/analysis/name-resolution-proofs/original-alias-source-template.md
    let source = "namespace eval ns {variable foo 1}; proc p {} {global ::ns::foo; puts $foo; puts $::ns::foo; puts $::other::foo}; proc sibling {} {puts $foo}";
    let logical = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        logical,
        logical,
        tcl_registry::model::resolve_environment("tcl9.0").default_context_registry(),
        LexerConfig::for_file_grammar(logical.grammar),
    );
    let mut analyses = tcl_dialect::TclVersion::ALL
        .into_iter()
        .map(|version| Analyser::new().analyse(source, version.dialect_profile_name()))
        .collect::<Vec<_>>();
    analyses.push(
        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, logical.name),
    );
    let declaration =
        u32::try_from(source.find("global ::ns::foo").unwrap() + "global ".len()).unwrap();
    let local = u32::try_from(source.find("$foo").unwrap()).unwrap();
    let qualified = u32::try_from(source.find("$::ns::foo").unwrap()).unwrap();
    let other = u32::try_from(source.find("$::other::foo").unwrap()).unwrap();
    let sibling = u32::try_from(source.rfind("$foo").unwrap()).unwrap();
    let image = SourceImage::document(source);
    for analysis in analyses {
        let config = analysis.body_lexer_config.unwrap();
        let templates = analysis
            .original_variable_alias_templates_in_source(&image, config)
            .expect("current complete source");
        for offset in [declaration, local, qualified] {
            let template = templates
                .iter()
                .find(|template| template.span().start() == offset)
                .unwrap_or_else(|| {
                    panic!("{} missing {offset}: {:?}", analysis.dialect, templates)
                });
            assert_eq!(template.declaration_span().start(), declaration);
            let SignatureSourceVariableSlot::C { namespace, simple } =
                template.target_symbol().slot()
            else {
                panic!("source namespace geometry");
            };
            assert_eq!(
                namespace.as_segments(),
                [tcl_core_types::NameBytes::from(&b"ns"[..])]
            );
            assert_eq!(simple.as_bytes(), b"foo");
        }
        assert!(
            templates
                .iter()
                .all(|template| ![other, sibling].contains(&template.span().start()))
        );
        assert_source_guards(source, &analysis, config, &image);
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(
            missing
                .original_variable_alias_templates_in_source(&image, config)
                .is_none()
        );
        let mut unavailable = analysis;
        unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
            environment: "tcl9.0".to_owned(),
            overlay: u64::MAX,
        });
        assert!(
            unavailable
                .original_variable_alias_templates_in_source(&image, config)
                .is_none()
        );
    }
}

fn assert_source_guards(
    source: &str,
    analysis: &AnalysisResult,
    config: LexerConfig,
    image: &SourceImage,
) {
    assert!(
        analysis
            .original_variable_alias_templates_in_source(
                &SourceImage::document(&format!("{source}\n")),
                config
            )
            .is_none()
    );
    let mut changed_config = config;
    changed_config.leading_bom = match config.leading_bom {
        tcl_lexer::LeadingBom::Content => tcl_lexer::LeadingBom::Skip,
        tcl_lexer::LeadingBom::Skip => tcl_lexer::LeadingBom::Content,
    };
    assert!(
        analysis
            .original_variable_alias_templates_in_source(image, changed_config)
            .is_none()
    );
    let mut foreign = analysis.clone();
    foreign.resolved_input = Some(
        Analyser::new()
            .analyse(source, "jim")
            .resolved_input
            .unwrap(),
    );
    assert!(
        foreign
            .original_variable_alias_templates_in_source(image, config)
            .is_none()
    );
}

fn assert_source_order_guards(version: tcl_dialect::TclVersion) {
    for transition in ["upvar 0 $target data", "if {$flag} {upvar ::n::b($i) data}"] {
        let source = format!(
            "proc p {{i target flag}} {{upvar ::n::a($i) data; {transition}; lappend data after}}"
        );
        let analysis = Analyser::new().analyse(&source, version.dialect_profile_name());
        let templates = analysis
            .original_variable_alias_templates_in_source(
                &SourceImage::document(&source),
                analysis.body_lexer_config.unwrap(),
            )
            .unwrap();
        let after = u32::try_from(source.find("data after").unwrap()).unwrap();
        assert!(
            templates
                .iter()
                .all(|template| template.span().start() != after),
            "{}: {transition}",
            version.dialect_profile_name()
        );
    }
    let source = "proc p {i} {upvar ::n::a($i) data; upvar ::n::b($i) data; lappend data after}";
    let analysis = Analyser::new().analyse(source, version.dialect_profile_name());
    let templates = analysis
        .original_variable_alias_templates_in_source(
            &SourceImage::document(source),
            analysis.body_lexer_config.unwrap(),
        )
        .unwrap();
    let after = u32::try_from(source.find("data after").unwrap()).unwrap();
    let template = templates
        .iter()
        .find(|template| template.span().start() == after)
        .expect("latest direct source alias");
    let SignatureSourceVariableSlot::C { simple, .. } = template.target_symbol().slot() else {
        panic!("wrong target");
    };
    assert_eq!(simple.as_bytes(), b"b");
}
