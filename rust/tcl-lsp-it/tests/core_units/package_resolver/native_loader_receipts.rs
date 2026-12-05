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

use std::path::Path;
use tcl_binding::registry_invocation::source_structure::OriginalSourceRegistryContext;
use tcl_ide_workspace::package_resolver::{
    OriginalIndexFilenameSurvey, survey_original_index_filename,
};
use tcl_lexer::{NativeWord, SourceImage, Span};

fn source_context(source: &str, version: tcl_dialect::TclVersion) -> OriginalSourceRegistryContext {
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let generation = tcl_catalogue::context_for_dialect_profile(profile);
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(generation.with_command_store(registry.snapshot().shared_registry())),
        config,
    );
    tcl_diagnostics::analyser::registry_context::capture_standalone_structure(source, input)
}

fn original_loader(source: &str, config: tcl_lexer::LexerConfig, row: usize) -> NativeWord {
    tcl_lexer::native_script_words_in(
        SourceImage::document(source),
        Span::new(0, u32::try_from(source.len()).unwrap()),
        config,
    )
    .unwrap()
    .commands[row]
        .words[2]
        .clone()
}

#[test]
fn invalid_layout_receipt_keeps_original_loader_and_directory() {
    crate::install_surfaces();
    let source = "set auto_index(a) [list source -encoding utf-8 [file join $dir a.tcl]]\nset auto_index(b) [list source -encoding utf-8 [file join $dir b.tcl]]\n";
    let context = source_context(source, tcl_dialect::TclVersion::V8_4);
    let config = context.editing_input().lexer_config();
    let first = original_loader(source, config, 0);
    let second = original_loader(source, config, 1);
    let directory = Path::new("/library");
    let OriginalIndexFilenameSurvey::InvalidLayout(receipt) =
        survey_original_index_filename(source, &context, &first, directory)
    else {
        panic!("authenticated invalid file-layout prerequisite")
    };
    assert!(receipt.matches_current_query(&first, directory));
    assert!(!receipt.matches_current_query(&second, directory));
    assert!(!receipt.matches_current_query(&first, Path::new("/other")));
    let native = tcl_lexer::native_script_words_in(
        SourceImage::from_bytes(source.as_bytes(), tcl_lexer::SourceChannel::NativeValue),
        Span::new(0, u32::try_from(source.len()).unwrap()),
        config,
    )
    .unwrap();
    assert!(!receipt.matches_current_query(&native.commands[0].words[2], directory));
    let changed_config = tcl_lexer::LexerConfig {
        strict_quoting: !config.strict_quoting,
        ..config
    };
    let changed_word = original_loader(source, changed_config, 0);
    assert!(!receipt.matches_current_query(&changed_word, directory));
    assert!(matches!(
        survey_original_index_filename(source, &context, &changed_word, directory),
        OriginalIndexFilenameSurvey::Unavailable
    ));
    let general = tcl_diagnostics::analyser::registry_context::capture(
        source,
        context.editing_input().clone(),
    );
    assert!(matches!(
        survey_original_index_filename(source, &general, &first, directory),
        OriginalIndexFilenameSurvey::Unavailable
    ));
    let changed = format!("{source}# changed");
    assert!(matches!(
        survey_original_index_filename(&changed, &context, &first, directory),
        OriginalIndexFilenameSurvey::Unavailable
    ));
}

#[test]
fn invalid_layout_survey_preserves_unknown_path_and_constructor_refusals() {
    crate::install_surfaces();
    for source in [
        "set auto_index(a) [list source $missing]",
        "set auto_index(a) [list source [file dirname $dir]]",
        "set auto_index(a) {source -encoding utf-8 a.tcl}",
        "set auto_index(a) [list source -encoding utf-8 a.tcl; list]",
        "set auto_index(a) \"prefix[list source -encoding utf-8 a.tcl]\"",
        "unavailable; set auto_index(a) [list source -encoding utf-8 a.tcl]",
        "rename list saved; set auto_index(a) [list source -encoding utf-8 a.tcl]",
        "interp alias {} make {} list; set auto_index(a) [make source -encoding utf-8 a.tcl]",
    ] {
        let context = source_context(source, tcl_dialect::TclVersion::V8_4);
        let plan = tcl_lexer::native_script_words_in(
            SourceImage::document(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            context.editing_input().lexer_config(),
        )
        .unwrap();
        let word = plan.commands.last().unwrap().words[2].clone();
        assert!(
            matches!(
                survey_original_index_filename(source, &context, &word, Path::new("/library")),
                OriginalIndexFilenameSurvey::Unavailable
            ),
            "{source}"
        );
    }
    for source in [
        "set auto_index(a) [list source $option utf-8 a.tcl]",
        "set auto_index(a) [list source -encoding utf-8 $missing]",
        "set auto_index(a) [list source {*}$unknown]",
    ] {
        let context = source_context(source, tcl_dialect::TclVersion::V8_5);
        let word = original_loader(source, context.editing_input().lexer_config(), 0);
        assert!(
            matches!(
                survey_original_index_filename(source, &context, &word, Path::new("/library")),
                OriginalIndexFilenameSurvey::Unavailable
            ),
            "{source}"
        );
    }
}

#[test]
fn source_filename_abstention_keeps_exact_query_and_directory() {
    crate::install_surfaces();
    let source = "set auto_index(a) [list source [file join $dir a.tcl]]\nset auto_index(b) [list source [file join $dir b.tcl]]\n";
    for version in tcl_dialect::TclVersion::ALL {
        let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
        let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
        let generation = tcl_catalogue::context_for_dialect_profile(profile);
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                generation.with_command_store(generation.commands().snapshot().shared_registry()),
            ),
            config,
        );
        let context = tcl_diagnostics::analyser::registry_context::capture_standalone_structure(
            source, input,
        );
        let plan = tcl_lexer::native_script_words_in(
            SourceImage::document(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let directory = Path::new("/library");
        let first = &plan.commands[0].words[2];
        let second = &plan.commands[1].words[2];
        assert!(
            matches!(
                survey_original_index_filename(source, &context, first, directory),
                OriginalIndexFilenameSurvey::Filename(_)
            ),
            "{version:?}"
        );
        let OriginalIndexFilenameSurvey::NoContribution(certificate) =
            survey_original_index_filename(source, &context, second, directory)
        else {
            panic!("exact source abstention prerequisite: {version:?}")
        };
        assert!(certificate.matches_current_query(second, directory));
        assert!(!certificate.matches_current_query(first, directory));
        assert!(!certificate.matches_current_query(second, Path::new("/other")));
        assert!(
            matches!(
                survey_original_index_filename(
                    source,
                    &context,
                    &plan.commands[1].words[1],
                    directory
                ),
                OriginalIndexFilenameSurvey::Unavailable
            ),
            "a failed literal loader query cannot inherit a prior certificate"
        );
        assert!(
            matches!(
                survey_original_index_filename(source, &context, first, directory),
                OriginalIndexFilenameSurvey::Filename(_)
            ),
            "an earlier abstention cannot suppress a valid loader"
        );
        let native = tcl_lexer::native_script_words_in(
            SourceImage::from_bytes(source.as_bytes(), tcl_lexer::SourceChannel::NativeValue),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        assert!(
            matches!(
                survey_original_index_filename(
                    source,
                    &context,
                    &native.commands[1].words[2],
                    directory
                ),
                OriginalIndexFilenameSurvey::Unavailable
            ),
            "a previous query cannot donate its certificate to another channel"
        );
    }
}

#[test]
fn fresh_source_loader_keeps_complete_image_channel_and_configuration() {
    crate::install_surfaces();
    let source = "set auto_index(p) [list source [file join $dir p.tcl]]";
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let generation = tcl_catalogue::context_for_dialect_profile(profile);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(
            generation.with_command_store(generation.commands().snapshot().shared_registry()),
        ),
        config,
    );
    let context =
        tcl_diagnostics::analyser::registry_context::capture_standalone_structure(source, input);
    let directory = Path::new("/library");
    let plan = |image, config| {
        tcl_lexer::native_script_words_in(
            image,
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap()
    };
    let actual = plan(SourceImage::document(source), config);
    assert!(matches!(
        survey_original_index_filename(source, &context, &actual.commands[0].words[2], directory),
        OriginalIndexFilenameSurvey::Filename(path) if path == *"/library/p.tcl"
    ));
    let native = plan(
        SourceImage::from_bytes(source.as_bytes(), tcl_lexer::SourceChannel::NativeValue),
        config,
    );
    assert!(matches!(
        survey_original_index_filename(source, &context, &native.commands[0].words[2], directory),
        OriginalIndexFilenameSurvey::Unavailable
    ));
    let changed = plan(
        SourceImage::document(source),
        tcl_lexer::LexerConfig {
            strict_quoting: !config.strict_quoting,
            ..config
        },
    );
    assert!(matches!(
        survey_original_index_filename(source, &context, &changed.commands[0].words[2], directory),
        OriginalIndexFilenameSurvey::Unavailable
    ));
}
