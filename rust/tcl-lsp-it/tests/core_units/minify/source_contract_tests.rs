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

use super::{
    CommandRegistry, LexerConfig, MinifyOptions, MinifyRefusal, MinifyTier, analysis_for_profile,
    lexical_profile, minify_with_analysis,
};

#[test]
fn lexical_head_value_checks_whole_image_config_and_tokens() {
    crate::install_surfaces();
    let profile = lexical_profile();
    let registry = CommandRegistry::build_default();
    let source = "if {1} {puts   payload}\n";
    let analysis = analysis_for_profile(source, profile, &registry);
    let options = MinifyOptions::default();

    let result = minify_with_analysis(source, &analysis, options);
    assert!(result.refusals.is_empty(), "{:?}", result.refusals);
    assert!(
        result.source.ends_with("{puts payload}"),
        "{}",
        result.source
    );

    let foreign = "if {1} {puts   another}\n";
    let result = minify_with_analysis(foreign, &analysis, options);
    assert_eq!(result.refusals, [MinifyRefusal::StaleSource]);
    assert_eq!(result.source, foreign);

    let context = std::sync::Arc::new(
        tcl_catalogue::context_for_dialect_profile(profile)
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let mut config = LexerConfig::for_profile(Some(profile));
    config.strict_quoting = !config.strict_quoting;
    let input = tcl_model::input::ResolvedAnalysisInput::new(profile, profile, context, config);
    let configured = super::analysis_with_input(source, &input);
    let result = minify_with_analysis(source, &configured, options);
    assert_eq!(
        result.refusals,
        [MinifyRefusal::UnsupportedLexicalConfiguration]
    );
    assert_eq!(result.source, source);

    let data = "list if {1} {puts   payload}\n";
    let result = minify_with_analysis(
        data,
        &analysis_for_profile(data, profile, &registry),
        options,
    );
    assert!(result.refusals.is_empty(), "{:?}", result.refusals);
    assert!(
        result.source.ends_with("{puts   payload}"),
        "{}",
        result.source
    );
}

#[test]
fn lexical_head_value_keeps_expansion_and_opaque_units_unavailable() {
    crate::install_surfaces();
    let mut profile = lexical_profile().clone();
    profile.grammar.expand_syntax = true;
    let profile = profile.intern();
    let registry = CommandRegistry::build_default();
    for head in ["{*}$head", r"i\uD800", "é"] {
        let source = format!("{head} {{1}} {{puts   payload}}\n");
        let analysis = analysis_for_profile(&source, profile, &registry);
        let result = minify_with_analysis(&source, &analysis, MinifyOptions::default());
        assert!(
            result.source.starts_with(head) && result.source.contains("{puts   payload}"),
            "{head}: {}",
            result.source
        );
    }
}

#[test]
fn string_alias_reference_rejects_escaped_insertion_and_split_unicode() {
    crate::install_surfaces();
    let profile = lexical_profile();
    let registry = CommandRegistry::build_default();
    let source = r#"list "\ALIAS! éALIAS! \ALIAS! éALIAS!""#;
    let analysis = analysis_for_profile(source, profile, &registry);
    let result = minify_with_analysis(
        source,
        &analysis,
        MinifyOptions {
            tier: MinifyTier::Aggressive,
            ..MinifyOptions::default()
        },
    );
    assert!(
        result
            .refusals
            .contains(&MinifyRefusal::MissingAliasInsertionContract)
    );
    assert!(result.symbol_map.string_aliases.is_empty());
    let default = minify_with_analysis(source, &analysis, MinifyOptions::default());
    assert_eq!(result.source, default.source);
}
