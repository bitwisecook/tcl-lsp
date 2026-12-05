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

fn retained_registry_text(source: &str, cursor: u32, environment: &str) -> Option<String> {
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-logical-registry-cards";
    let profile = profile.intern();
    let context =
        tcl_registry::model::ingress::resolve_environment(environment).default_context_registry();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    let analysis = tcl_irules::analyser()
        .with_resolved_input(input)
        .analyse(source, "presentation-only");
    tcl_ide_assist::hover::hover(source, 0, cursor, &analysis, None).map(|hover| hover.value)
}

fn native_subcommand(source: &str, cursor: u32) -> Option<String> {
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let registry = tcl_registry::CommandRegistry::build_default();
    tcl_ide_assist::hover::hover(source, 0, cursor, &analysis, Some(registry.facts()))
        .map(|card| card.value)
}

#[test]
fn subcommand_hover_surfaces_for_string_length() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let text = native_subcommand("string length $name\n", 10).expect("subcommand hover");
    assert!(text.contains("`string length`"), "{text}");
    assert!(text.contains("subcommand"), "{text}");
}

#[test]
fn subcommand_hover_resolves_unique_prefix_abbreviation() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let text = native_subcommand("string le $name\n", 8).expect("prefix hover");
    assert!(text.contains("`string length`"), "{text}");
}

#[test]
fn subcommand_hover_prefix_is_dialect_aware() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let source = "info class def ::C\n";
    assert!(
        retained_registry_text(source, 13, "tcl8.6")
            .is_some_and(|text| text.contains("`info class definition`"))
    );
    assert!(retained_registry_text(source, 13, "tcl9.0").is_none());
    let source = "string rev abc\n";
    assert!(retained_registry_text(source, 8, "tcl8.6").is_some());
    assert!(retained_registry_text(source, 8, "tcl8.4").is_none());
}

#[test]
fn subcommand_hover_skips_unknown_subcommand() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    assert!(retained_registry_text("string bogusSubcommand\n", 12, "tcl8.6").is_none());
}

#[test]
fn option_hover_resolves_subcommand_scoped_option() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let text = retained_registry_text("chan configure $chan -inputmode raw\n", 26, "tcl9.0")
        .expect("configure-scoped option");
    assert!(text.contains("`-inputmode`"), "{text}");
    assert!(text.contains("chan configure"), "{text}");
}

#[test]
fn option_hover_notes_dialect_unavailability() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let source = "chan configure $chan -inputmode raw\n";
    let old = retained_registry_text(source, 26, "tcl8.6").expect("excluded exact option metadata");
    assert!(old.contains("Not available in the active dialect"), "{old}");
    let new = retained_registry_text(source, 26, "tcl9.0").expect("admitted option");
    assert!(
        !new.contains("Not available in the active dialect"),
        "{new}"
    );
}

#[test]
fn option_hover_falls_back_to_top_level_options_for_simple_command() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let text = retained_registry_text("lsearch -exact {a b} x\n", 11, "tcl8.6")
        .expect("root option metadata");
    assert!(text.contains("`-exact`"), "{text}");
    assert!(text.contains("of `lsearch`"), "{text}");
}

#[test]
fn sub_subcommand_hover_surfaces_for_info_object_class() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let text = retained_registry_text("info object class $obj\n", 14, "tcl8.6")
        .expect("nested subcommand");
    assert!(text.contains("`info object class`"), "{text}");
    assert!(text.contains("subcommand"), "{text}");
    let text =
        retained_registry_text("info class super $cls\n", 13, "tcl8.6").expect("nested prefix");
    assert!(text.contains("`info class superclasses`"), "{text}");
    // The first selector is described by its own retained subcommand row.
    let parent =
        retained_registry_text("info object class\n", 6, "tcl8.6").expect("parent selector");
    assert!(parent.contains("`info object`"), "{parent}");
    assert!(!parent.contains("`info object class`"), "{parent}");
}

#[test]
fn builtin_command_hover_surfaces_summary_from_registry() {
    super::super::install_surfaces();
    let source = "puts hello";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let card = tcl_ide_assist::hover::hover(source, 0, 1, &analysis, None).unwrap();
    assert!(card.value.contains("built-in command"), "{}", card.value);
    assert!(card.value.contains("`puts`"), "{}", card.value);
}

#[test]
fn builtin_command_hover_lists_subcommands() {
    super::super::install_surfaces();
    let source = "string length value";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let card = tcl_ide_assist::hover::hover(source, 0, 1, &analysis, None).unwrap();
    assert!(card.value.contains("Subcommands:"), "{}", card.value);
    assert!(card.value.contains("length"), "{}", card.value);
}

#[test]
fn builtin_command_hover_returns_none_for_unknown() {
    super::super::install_surfaces();
    let source = "totallyMadeUpCommand";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    assert!(tcl_ide_assist::hover::hover(source, 0, 1, &analysis, None).is_none());
}

#[test]
fn irules_command_hover_lists_valid_events() {
    super::super::install_surfaces();
    let source = "ASM::is_authenticated";
    let analysis = tcl_irules::analyser().analyse(source, "f5-irules");
    let card = tcl_ide_assist::hover::hover(source, 0, 1, &analysis, None).unwrap();
    assert!(card.value.contains("**Valid events**"), "{}", card.value);
    assert!(
        card.value.contains("ASM_REQUEST_BLOCKING"),
        "{}",
        card.value
    );
    assert!(
        card.value.contains("**Requires**: profile ASM"),
        "{}",
        card.value
    );
}

#[test]
fn irules_namespace_backed_profiles_injected_into_hover() {
    super::super::install_surfaces();
    let source = "DIAMETER::retransmission_default";
    let analysis = tcl_irules::analyser().analyse(source, "f5-irules");
    let card = tcl_ide_assist::hover::hover(source, 0, 1, &analysis, None).unwrap();
    assert!(
        card.value
            .contains("**Requires**: profile DIAMETER or DIAMETERSESSION or DIAMETER_ENDPOINT"),
        "{}",
        card.value
    );
}

#[test]
fn logical_registry_hover_keeps_actual_context_and_source_currency() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let source = "string cat A B";
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-logical-hover-context";
    let profile = profile.intern();
    let driver =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    for (environment, expected) in [("tcl9.1", true), ("tcl8.4", false)] {
        let actual = tcl_registry::model::ingress::resolve_environment(environment)
            .default_context_registry();
        let context = std::sync::Arc::new(
            actual.with_command_store(driver.commands().snapshot().shared_registry()),
        );
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            context.clone(),
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let mut analysis = tcl_irules::analyser()
            .with_resolved_input(input.clone())
            .analyse(source, "presentation-only");
        analysis.command_invocations.clear();
        let answer = tcl_ide_assist::hover::hover(source, 0, 8, &analysis, None);
        assert_eq!(answer.is_some(), expected, "{environment}: {answer:?}");
        assert!(tcl_ide_assist::hover::hover("string cat C D", 0, 8, &analysis, None).is_none());
        analysis.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                context.with_command_store(context.commands().snapshot().shared_registry()),
            ),
            input.lexer_config(),
        ));
        assert!(tcl_ide_assist::hover::hover(source, 0, 8, &analysis, None).is_none());
    }
}

#[test]
fn logical_registry_hover_preserves_whole_alias_operands_and_declines_data() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    for (source, needle, expected) in [
        (
            "interp alias {} length {} string; length length value",
            "length value",
            "`string length`",
        ),
        (
            "interp alias {} rx {} regexp; rx -nocase pattern text",
            "-nocase",
            "option of `regexp`",
        ),
        (
            "proc p {} {string length value}",
            "length",
            "`string length`",
        ),
        (
            r"string \u006cength value",
            r"\u006cength",
            "`string length`",
        ),
    ] {
        let offset = u32::try_from(source.rfind(needle).unwrap() + 1).unwrap();
        let text = retained_registry_text(source, offset, "tcl8.6").expect(source);
        assert!(text.contains(expected), "{source}: {text}");
    }
    for (source, needle) in [
        (
            "interp alias {} rx {} regexp -nocase; rx pattern -nocase",
            "-nocase",
        ),
        ("puts {string length value}", "length"),
        ("proc string args {}; string length value", "length value"),
        ("string $selector value", "$selector"),
    ] {
        let offset = u32::try_from(source.rfind(needle).unwrap() + 1).unwrap();
        assert!(
            retained_registry_text(source, offset, "tcl8.6").is_none(),
            "{source}"
        );
    }
}

#[test]
fn hover_valid_events_follow_the_documents_configured_release() {
    super::super::install_surfaces();
    for version in ["9.4.0", "16.1.0"] {
        let source = "ASM::is_authenticated";
        let analysis = tcl_irules::analyser()
            .with_bigip_version(Some(version.to_owned()))
            .analyse(source, "f5-irules");
        let card = tcl_ide_assist::hover::hover(source, 0, 1, &analysis, None)
            .expect("iRules source hover");
        assert!(
            card.value
                .contains(&format!("**Valid events** (BIG-IP {version})")),
            "{}",
            card.value
        );
    }
}
