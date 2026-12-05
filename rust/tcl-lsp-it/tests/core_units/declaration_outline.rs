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

use tcl_catalogue::{profile_for_dialect, registry_for_dialect_profile};
use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_dialect::DialectProfile;
use tcl_ide_names::declaration_outline::{
    BlockDeclaration, declarations, declarations_from_analysis,
};
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;

const DOC: &str = "sslictcl 1\n\
                   endpoint /Common/www {\n\
                   \x20   hostname www.example.test\n\
                   \x20   hsts {\n\
                   \x20       enabled true\n\
                   \x20   }\n\
                   }\n\
                   policy corporate {\n\
                   \x20   check modern {\n\
                   \x20       severity error\n\
                   \x20   }\n\
                   \x20   grade {\n\
                   \x20       minimum A\n\
                   \x20   }\n\
                   }\n";

fn sslictcl() -> &'static DialectProfile {
    profile_for_dialect("sslictcl")
}

#[test]
fn every_block_is_an_outline_entry_under_the_block_that_contains_it() {
    crate::install_surfaces();
    let outline = declarations(DOC, sslictcl());
    let labels: Vec<String> = outline.iter().map(BlockDeclaration::label).collect();
    assert_eq!(labels, vec!["endpoint /Common/www", "policy corporate"]);
    assert_eq!(
        outline[0]
            .children
            .iter()
            .map(BlockDeclaration::label)
            .collect::<Vec<_>>(),
        vec!["hsts"],
    );
    assert_eq!(
        outline[1]
            .children
            .iter()
            .map(BlockDeclaration::label)
            .collect::<Vec<_>>(),
        vec!["check modern", "grade"],
    );
}

/// A `.tclspec` pack is a declaration document on the same registry
/// footing as a `.sslictcl` one: `SpecTcl` declares a document grammar
/// too, so the pack's blocks are its outline with nothing dialect-specific
/// in this module.
#[test]
fn a_spec_pack_outlines_as_its_own_declaration_blocks() {
    const PACK: &str = "speclib mylib 1 {\n\
                        \x20   command mylib::x {\n\
                        \x20       arity 1\n\
                        \x20       hover {\n\
                        \x20           summary {Do a thing.}\n\
                        \x20       }\n\
                        \x20   }\n\
                        }\n";
    crate::install_surfaces();
    let outline = declarations(PACK, profile_for_dialect("spectcl"));
    let labels: Vec<String> = outline.iter().map(BlockDeclaration::label).collect();
    assert_eq!(labels, vec!["speclib mylib"]);
    assert_eq!(
        outline[0]
            .children
            .iter()
            .map(BlockDeclaration::label)
            .collect::<Vec<_>>(),
        vec!["command mylib::x"],
    );
    assert_eq!(
        outline[0].children[0]
            .children
            .iter()
            .map(BlockDeclaration::label)
            .collect::<Vec<_>>(),
        vec!["hover"],
    );
}

#[test]
fn a_script_document_has_no_block_outline() {
    crate::install_surfaces();
    let script = "oo::class create Greeter {\n    method hi {} { return 1 }\n}\n";
    assert_eq!(
        declarations(script, profile_for_dialect("tcl9.0")),
        [] as [BlockDeclaration; 0]
    );
}

fn analyse_document(
    source: &str,
    profile: &'static DialectProfile,
    registry: tcl_registry::facts::FactView<'_>,
    config: LexerConfig,
) -> AnalysisResult {
    let generation = tcl_catalogue::context_for_dialect_profile(profile);
    let context =
        std::sync::Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    Analyser::new()
        .with_resolved_input(ResolvedAnalysisInput::new(
            profile, profile, context, config,
        ))
        .analyse(source, profile.name)
}

fn configured_analysis(source: &str, config: LexerConfig) -> AnalysisResult {
    let profile = sslictcl();
    let registry = registry_for_dialect_profile(profile);
    analyse_document(source, profile, registry.facts(), config)
}

#[test]
fn server_outline_uses_the_current_full_configured_analysis() {
    crate::install_surfaces();
    let profile = sslictcl();
    let registry = registry_for_dialect_profile(profile);
    let mut config = LexerConfig::from_grammar(profile.grammar);
    config.strict_quoting = !config.strict_quoting;
    let analysis = analyse_document(DOC, profile, registry.facts(), config);
    let outline = declarations_from_analysis(DOC, &analysis);
    assert_eq!(outline, declarations(DOC, profile));
    assert_eq!(outline[0].children[0].label(), "hsts");

    let stale = DOC.replace("www.example.test", "stale.example.test");
    assert_eq!(
        declarations_from_analysis(&stale, &analysis),
        [] as [BlockDeclaration; 0]
    );
}

#[test]
fn server_outline_uses_the_selected_workspace_overlay_registry() {
    crate::install_surfaces();
    let profile = sslictcl();
    let registry = tcl_registry::registry_for_profile_with_overlay(profile, 0xD0C1_AA71, |_| {});
    let config = LexerConfig::from_grammar(profile.grammar);
    let analysis = analyse_document(DOC, profile, registry.as_ref().facts(), config);
    assert_eq!(
        analysis
            .resolved_registry()
            .unwrap()
            .snapshot()
            .semantic_key(),
        registry.snapshot().semantic_key()
    );
    let outline = declarations_from_analysis(DOC, &analysis);
    assert_eq!(
        outline
            .iter()
            .map(BlockDeclaration::label)
            .collect::<Vec<_>>(),
        vec!["endpoint /Common/www", "policy corporate"]
    );
}

#[test]
fn server_outline_keeps_unicode_names_and_declines_incomplete_bodies() {
    crate::install_surfaces();
    let source = DOC.replace("/Common/www", "/Common/日本語");
    let analysis = configured_analysis(&source, LexerConfig::from_grammar(sslictcl().grammar));
    let outline = declarations_from_analysis(&source, &analysis);
    assert_eq!(outline[0].label(), "endpoint /Common/日本語");

    let malformed = "sslictcl 1\nendpoint /Common/broken {\n  hsts {\n";
    let malformed_analysis =
        configured_analysis(malformed, LexerConfig::from_grammar(sslictcl().grammar));
    assert_eq!(
        declarations_from_analysis(malformed, &malformed_analysis),
        [] as [BlockDeclaration; 0]
    );
}
