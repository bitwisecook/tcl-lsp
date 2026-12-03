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

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lexer::{LexerConfig, LineIndex, Span};
use tcl_lsp_core::declaration::declaration;
use tcl_lsp_core::definition::{LspRange, span_to_range};
use tcl_registry::CommandRegistry;

fn analyse(source: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(source, "tcl8.6").clone()
}

fn reg() -> CommandRegistry {
    CommandRegistry::build_default()
}

fn pos_of(src: &str, needle: &str, occurrence: usize) -> (u32, u32) {
    let mut start = 0;
    for _ in 0..occurrence {
        let idx = src[start..].find(needle).expect("needle not found") + start;
        start = idx + 1;
    }
    let idx = start - 1;
    let prefix = &src[..idx];
    let line = u32::try_from(prefix.matches('\n').count()).unwrap();
    let col = u32::try_from(idx - prefix.rfind('\n').map_or(0, |n| n + 1)).unwrap();
    (line, col)
}

#[test]
fn original_declaration_navigation_declines_unowned_analysis_without_recapture() {
    crate::install_surfaces();
    // Implementation contract: naming.core.original-declaration-navigation
    // docs/design/analysis/name-resolution-proofs/core-original-declaration-navigation.md
    let source = "set x 1; proc p {} {global x; puts $x}";
    let analysis = analyse(source);
    let (line, character) = pos_of(source, "$x", 1);
    let profile = analysis.resolved_profile().unwrap();
    let registry = analysis.resolved_registry().unwrap();
    let selected = declaration(source, line, character + 1, profile, &analysis, registry);
    assert_eq!(selected.len(), 1);
    let alias = source.find("global x").unwrap() + "global ".len();
    assert_eq!(selected[0].start_character, u32::try_from(alias).unwrap());
    let mut unowned = AnalysisResult::default();
    unowned.body_lexer_config = analysis.body_lexer_config;
    unowned.resolved_input = analysis.resolved_input.clone();
    unowned.global_scope = analysis.global_scope.clone();
    assert!(!unowned.allows_lexical_declaration_advice());
    assert!(unowned.retained_command_realm().is_none());
    assert_eq!(
        declaration(source, line, character + 1, profile, &unowned, registry),
        [] as [tcl_lsp_core::definition::LspRange; 0]
    );
    assert_eq!(
        declaration(
            &format!("#{source}"),
            line,
            character + 1,
            profile,
            &analysis,
            registry
        ),
        [] as [tcl_lsp_core::definition::LspRange; 0]
    );
}

#[test]
fn logical_declaration_navigation_keeps_its_explicit_compatibility_scan() {
    crate::install_surfaces();
    // Implementation contract: naming.core.original-declaration-navigation
    // docs/design/analysis/name-resolution-proofs/core-original-declaration-navigation.md
    let source = "proc p {} {global x; puts $x}";
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        config,
    );
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    assert!(analysis.allows_lexical_declaration_advice());
    let (line, character) = pos_of(source, "$x", 1);
    let selected = declaration(
        source,
        line,
        character + 1,
        profile,
        &analysis,
        analysis.resolved_registry().unwrap(),
    );
    assert_eq!(selected.len(), 1);
    let alias = source.find("global x").unwrap() + "global ".len();
    assert_eq!(selected[0].start_character, u32::try_from(alias).unwrap());
}

fn logical_source_analysis(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::resolve_environment("tcl9.0").default_context_registry(),
        LexerConfig::for_file_grammar(profile.grammar),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

fn declaration_at_read(source: &str, analysis: &AnalysisResult, reference: &str) -> Vec<LspRange> {
    let (line, character) = pos_of(source, reference, 1);
    declaration(
        source,
        line,
        character + 1,
        analysis.resolved_profile().unwrap(),
        analysis,
        analysis.resolved_registry().unwrap(),
    )
}

#[test]
fn original_logical_declarations_join_global_aliases_without_local_root_stripping() {
    crate::install_surfaces();
    // naming.core.original-declaration-navigation
    // docs/design/analysis/name-resolution-proofs/core-original-declaration-navigation.md
    let source = "set foo 1; proc p {} {global foo; puts $::foo; puts $foo}";
    let analysis = logical_source_analysis(source);
    let expected = u32::try_from(source.find("global foo").unwrap() + "global ".len()).unwrap();
    for reference in ["$::foo", "$foo"] {
        let selected = declaration_at_read(source, &analysis, reference);
        assert_eq!(selected.len(), 1, "{reference}: {selected:?}");
        assert_eq!(selected[0].start_character, expected);
    }
    let qualified = "namespace eval ns {variable foo 1}; proc p {} {global ::ns::foo; puts $foo; puts $::ns::foo}";
    let analysis = logical_source_analysis(qualified);
    let expected =
        u32::try_from(qualified.find("global ::ns::foo").unwrap() + "global ".len()).unwrap();
    for reference in ["$foo", "$::ns::foo"] {
        let selected = declaration_at_read(qualified, &analysis, reference);
        assert_eq!(selected.len(), 1, "{reference}: {selected:?}");
        assert_eq!(selected[0].start_character, expected);
    }
    let collision = "set foo 1; proc p {} {set foo local; puts $foo; puts $::foo}";
    let analysis = logical_source_analysis(collision);
    let local = declaration_at_read(collision, &analysis, "$foo");
    let global = declaration_at_read(collision, &analysis, "$::foo");
    assert_eq!(local.len(), 1);
    assert_eq!(global.len(), 1);
    assert_eq!(
        local[0].start_character,
        u32::try_from(collision.find("set foo local").unwrap() + "set ".len()).unwrap()
    );
    assert_eq!(global[0].start_character, 4);
}

#[test]
fn original_qualified_alias_declarations_keep_the_target_and_body_frame() {
    crate::install_surfaces();
    // naming.core.original-declaration-navigation
    // docs/design/analysis/name-resolution-proofs/core-original-declaration-navigation.md
    let source = "namespace eval ns {variable foo 1}; proc p {} {global ::ns::foo; puts $foo; puts $::ns::foo; puts $::other::foo}; proc sibling {} {puts $foo}";
    let expected =
        u32::try_from(source.find("global ::ns::foo").unwrap() + "global ".len()).unwrap();
    for version in tcl_dialect::TclVersion::ALL {
        let analysis = Analyser::new().analyse(source, version.dialect_profile_name());
        for reference in ["$foo", "$::ns::foo"] {
            let locations = declaration_at_read(source, &analysis, reference);
            assert_eq!(
                locations.len(),
                1,
                "{} {reference}: {locations:?}",
                version.dialect_profile_name()
            );
            assert_eq!(locations[0].start_character, expected);
        }
        assert_eq!(
            declaration_at_read(source, &analysis, "$::other::foo"),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        let offset = source.rfind("$foo").unwrap();
        let locations = declaration_at_read(&source[offset..], &analysis, "$foo");
        assert!(
            locations.is_empty(),
            "a stale sliced image cannot borrow the body"
        );
        let (line, character) = pos_of(source, "$foo", 2);
        assert!(
            declaration(
                source,
                line,
                character + 1,
                analysis.resolved_profile().unwrap(),
                &analysis,
                analysis.resolved_registry().unwrap(),
            )
            .is_empty(),
            "sibling body cannot borrow p's declaration"
        );
    }
}

#[test]
fn original_logical_declarations_keep_qualified_targets_and_current_source_owners() {
    crate::install_surfaces();
    // naming.core.original-declaration-navigation
    // docs/design/analysis/name-resolution-proofs/core-original-declaration-navigation.md
    let source =
        "namespace eval ns {variable foo 1; proc p {} {variable foo; puts $::ns::foo; puts $foo}}";
    let mut analysis = logical_source_analysis(source);
    let expected = u32::try_from(
        source.find("proc p {} {variable foo").unwrap() + "proc p {} {variable ".len(),
    )
    .unwrap();
    for reference in ["$::ns::foo", "$foo"] {
        let selected = declaration_at_read(source, &analysis, reference);
        assert!(
            selected
                .iter()
                .any(|range| range.start_character == expected),
            "{reference}: {selected:?}"
        );
    }
    let input = analysis.resolved_input.as_ref().unwrap().clone();
    let (line, character) = pos_of(source, "$foo", 1);
    let registry = input.borrowed_context_registry().commands();
    let select = |analysis: &AnalysisResult, source: &str| {
        declaration(
            source,
            line,
            character + 1,
            input.analyser_profile(),
            analysis,
            registry.facts(),
        )
    };
    assert_eq!(
        select(&analysis, &format!("#{source}")),
        [] as [tcl_lsp_core::definition::LspRange; 0]
    );
    analysis.resolved_input = None;
    assert_eq!(
        select(&analysis, source),
        [] as [tcl_lsp_core::definition::LspRange; 0]
    );
    analysis.resolved_input = Some(input.clone());
    analysis.body_lexer_config.as_mut().unwrap().strict_quoting =
        !input.lexer_config().strict_quoting;
    assert_eq!(
        select(&analysis, source),
        [] as [tcl_lsp_core::definition::LspRange; 0]
    );
    analysis.body_lexer_config = Some(input.lexer_config());
    let older = tcl_registry::model::resolve_environment("tcl8.4").default_context_registry();
    analysis.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        std::sync::Arc::new(
            older.with_command_store(
                input
                    .borrowed_context_registry()
                    .commands()
                    .snapshot()
                    .shared_registry(),
            ),
        ),
        input.lexer_config(),
    ));
    assert_eq!(
        select(&analysis, source),
        [] as [tcl_lsp_core::definition::LspRange; 0]
    );
    analysis.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        older,
        input.lexer_config(),
    ));
    assert_eq!(
        select(&analysis, source),
        [] as [tcl_lsp_core::definition::LspRange; 0]
    );
    analysis.resolved_input = Some(input.clone());
    analysis.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
        environment: "tcl9.0".to_owned(),
        overlay: u64::MAX,
    });
    assert_eq!(
        select(&analysis, source),
        [] as [tcl_lsp_core::definition::LspRange; 0]
    );
}

#[test]
fn global_declaration_in_proc_body() {
    crate::install_surfaces();
    let src = "proc bump {} {\n\
                   global counter\n\
                   incr counter\n\
                   puts $counter\n\
                   }\n";
    let analysis = analyse(src);
    // Cursor on the `$counter` reference in the proc body.
    let (l, c) = pos_of(src, "$counter", 1);
    let locs = declaration(
        src,
        l,
        c + 1,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &analysis,
        reg().facts(),
    );
    assert_eq!(locs.len(), 1, "{locs:?}");
    // The `global counter` declaration is on line 1.
    assert_eq!(locs[0].start_line, 1);
}

#[test]
fn variable_declaration_in_namespace() {
    crate::install_surfaces();
    let src = "namespace eval ns {\n\
                   variable config 1\n\
                   proc get {} {\n\
                   variable config\n\
                   return $config\n\
                   }\n\
                   }\n";
    let analysis = analyse(src);
    // Cursor on `$config` inside `get`.
    let (l, c) = pos_of(src, "$config", 1);
    let locs = declaration(
        src,
        l,
        c + 1,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &analysis,
        reg().facts(),
    );
    // The `variable config` inside the proc body is the visible
    // declaration (the namespace-level one may also be visible).
    assert!(!locs.is_empty(), "{locs:?}");
}

#[test]
fn upvar_local_alias_is_a_declaration() {
    crate::install_surfaces();
    // The caller side must be a static name (not a `$`-substituted
    // reference) for the upvar grammar helper to treat the pair as a
    // resolvable declaration — same gate the memory-SSA pass uses.
    let src = "proc wrap {} {\n\
                   upvar 1 other local\n\
                   return $local\n\
                   }\n";
    let analysis = analyse(src);
    let (l, c) = pos_of(src, "$local", 1);
    let locs = declaration(
        src,
        l,
        c + 1,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &analysis,
        reg().facts(),
    );
    assert_eq!(locs.len(), 1, "{locs:?}");
    // `upvar 1 other local` declares `local` on line 1.
    assert_eq!(locs[0].start_line, 1);
}

#[test]
fn global_declared_inside_control_flow_body_is_found() {
    crate::install_surfaces();
    // A `global` nested in an `if` body (no scope of its own) must be
    // reached via body recursion, not just the top-level proc scan.
    let src = "proc p {} {\n\
                   if {[gets stdin] ne \"\"} { global x }\n\
                   puts $x\n\
                   }\n";
    let analysis = analyse(src);
    let (l, c) = pos_of(src, "$x", 1);
    let locs = declaration(
        src,
        l,
        c + 1,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &analysis,
        reg().facts(),
    );
    assert_eq!(locs.len(), 1, "{locs:?}");
    // `global x` is on line 1 (the `if` line).
    assert_eq!(locs[0].start_line, 1);
}

#[test]
fn global_declared_inside_apply_lambda_body_is_found() {
    crate::install_surfaces();
    // `apply`'s lambda-literal argument is
    // `ArgRole::LambdaLiteral`, not `Body` — recursing the whole
    // `{argList} {body}` blob as a script would misread the parameter
    // word as a command name and never reach a `global` declared
    // *inside* the real body.
    let src = "apply {dir {\n\
                   global x\n\
                   puts $x\n\
                   }} /tmp\n";
    let analysis = analyse(src);
    let (l, c) = pos_of(src, "$x", 1);
    let locs = declaration(
        src,
        l,
        c + 1,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &analysis,
        reg().facts(),
    );
    assert_eq!(locs.len(), 1, "{locs:?}");
    // `global x` is on line 1 (inside the lambda body).
    assert_eq!(locs[0].start_line, 1);
}

/// An `apply` body runs in a *fresh*
/// call frame, so a `global x` declared inside it must not leak out as a
/// visible declaration for an unrelated `$x` reference sitting outside
/// the lambda in the enclosing proc.
#[test]
fn global_declared_inside_apply_lambda_body_is_not_visible_outside_it() {
    crate::install_surfaces();
    let src = "proc p {} {\n\
                   apply {{} {global x}}\n\
                   puts $x\n\
                   }\n";
    let analysis = analyse(src);
    let (l, c) = pos_of(src, "$x", 1);
    let locs = declaration(
        src,
        l,
        c + 1,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &analysis,
        reg().facts(),
    );
    assert!(
        !locs.iter().any(|loc| loc.start_line == 1),
        "the lambda's `global x` (line 1) must not resolve as `p`'s own \
             declaration site for the unrelated `$x` on line 2; got {locs:?}"
    );
}

#[test]
fn namespace_variable_declaration_does_not_supply_a_global_bare_read() {
    crate::install_surfaces();
    let src = "namespace eval ns {\n\
                   variable cfg 1\n\
                   }\n\
                   puts $cfg\n";
    let analysis = analyse(src);
    let (l, c) = pos_of(src, "$cfg", 1);
    let locs = declaration(
        src,
        l,
        c + 1,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &analysis,
        reg().facts(),
    );
    assert!(
        locs.is_empty(),
        "the namespace cfg declaration cannot supply global cfg: {locs:?}"
    );
}

#[test]
fn original_alias_declaration_navigation_keeps_the_independent_local_operand() {
    crate::install_surfaces();
    let src = r"set ::v\uD800 VALUE
proc p {} {upvar #0 ::v\uD800 local; puts $local}";
    for profile in ["tcl8.6", "tcl9.0", "jimtcl"] {
        let mut analysis = tcl_compiler::analyser::Analyser::new().analyse(src, profile);
        analysis.global_scope.variables.clear();
        for scope in &mut analysis.global_scope.children {
            scope.variables.clear();
        }
        let dialect = tcl_registry::model::ingress::resolve_known_environment(profile)
            .unwrap()
            .unit_profile();
        let (line, character) = pos_of(src, "$local", 1);
        let actual = declaration(src, line, character + 1, dialect, &analysis, reg().facts());
        let start = u32::try_from(src.find("local;").unwrap()).unwrap();
        assert_eq!(
            actual,
            vec![span_to_range(
                src,
                &LineIndex::new(src),
                Span::new(start, start + 5)
            )],
            "{profile}"
        );
        assert!(
            declaration(
                &src.replace("VALUE", "OTHER"),
                line,
                character + 1,
                dialect,
                &analysis,
                reg().facts(),
            )
            .is_empty(),
            "stale consumer source cannot borrow the alias declaration"
        );
    }
}

#[test]
fn non_variable_falls_back_to_definition() {
    crate::install_surfaces();
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    // Cursor on the `greet` call — not a variable, so this defers
    // to go-to-definition (the proc name span on line 0).
    let locs = declaration(
        src,
        1,
        2,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &analysis,
        reg().facts(),
    );
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 0);
}

#[test]
fn declaration_does_not_resolve_an_unclosed_braced_reference() {
    crate::install_surfaces();
    let src = "proc p {} {\n    global x\n    puts ${x\n}\n";
    let analysis = analyse(src);
    let locs = declaration(
        src,
        2,
        9,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &analysis,
        reg().facts(),
    );
    assert!(
        locs.is_empty(),
        "malformed `${{x` must not resolve to the real `x`: {locs:?}"
    );
}

#[test]
fn declaration_body_regions_keep_braced_command_names_and_lambda_data() {
    crate::install_surfaces();
    let source = "proc p {} {{global x}; global y; puts $y}";
    let analysis = logical_source_analysis(source);
    let selected = declaration_at_read(source, &analysis, "$y");
    assert_eq!(selected.len(), 1);
    assert_eq!(
        selected[0].start_character,
        u32::try_from(source.find("global y").unwrap() + "global ".len()).unwrap()
    );
    assert_eq!(
        declaration_at_read(&format!("{source}#changed"), &analysis, "$y"),
        [] as [tcl_lsp_core::definition::LspRange; 0]
    );
    let source = "apply {{} {{global x}; puts $x}}";
    let analysis = logical_source_analysis(source);
    let literal = u32::try_from(source.find("global x").unwrap() + "global ".len()).unwrap();
    assert!(
        declaration_at_read(source, &analysis, "$x")
            .iter()
            .all(|range| range.start_character != literal)
    );
}

fn original_scope_roles(
    source: &str,
    config: LexerConfig,
    command: &tcl_source::segment::SegmentedCommand,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    registry: &CommandRegistry,
) -> Option<tcl_compiler::registry_invocation::OriginalDeclarationAssistance> {
    let mut tokens = tcl_compiler::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        command,
    );
    identities.stamp_original_tokens(&mut tokens);
    identities.original_declaration_assistance(&tokens, registry.facts())
}

fn authored_body_commands(
    source: &str,
    config: LexerConfig,
    command: &tcl_source::segment::SegmentedCommand,
    roles: &tcl_compiler::registry_invocation::OriginalDeclarationAssistance,
) -> Vec<tcl_source::segment::SegmentedCommand> {
    let plan = tcl_lexer::native_script_words_in(
        tcl_lexer::SourceImage::document(source),
        command.execution_span(source),
        config,
    )
    .unwrap();
    let original = &plan.commands[0];
    roles
        .body_arguments
        .iter()
        .flat_map(|position| {
            let span = original.words[position + 1].content_span().unwrap();
            tcl_source::segment::segment_commands_with_offset_and_config(
                &source[span.as_range()],
                span.start(),
                config.nested(),
            )
        })
        .collect()
}

fn scanned_declaration_lines(src: &str, target: &str) -> Vec<u32> {
    let registry = reg();
    let profile = tcl_lsp_core::profile_for_dialect("tcl8.6");
    let config = LexerConfig::for_profile(Some(profile));
    let identities = tcl_compiler::realm::document_realm_bindings(src, profile, registry.facts());
    let roots = tcl_source::segment::segment_commands_with_offset_and_config(src, 0, config);
    let procedure = roots.last().expect("fixture procedure");
    let Some(roles) = original_scope_roles(src, config, procedure, &identities, &registry) else {
        return Vec::new();
    };
    let commands = authored_body_commands(src, config, procedure, &roles);
    let index = LineIndex::new(src);
    let mut lines = Vec::new();
    for command in &commands {
        let Some(roles) = original_scope_roles(src, config, command, &identities, &registry) else {
            continue;
        };
        for declaration in roles.declarations.iter().filter(|row| row.name == target) {
            lines.push(index.line_at(command.argv[declaration.argument + 1].span.start()));
        }
        for nested in authored_body_commands(src, config, command, &roles) {
            let Some(nested_roles) =
                original_scope_roles(src, config, &nested, &identities, &registry)
            else {
                continue;
            };
            for declaration in nested_roles
                .declarations
                .iter()
                .filter(|row| row.name == target)
            {
                lines.push(index.line_at(nested.argv[declaration.argument + 1].span.start()));
            }
        }
    }
    lines.sort_unstable();
    lines
}

/// `proc wrap` whose body declares `local` through `declarator`, preceded
/// by `prelude`.  The declarator always lands on line `prelude_lines + 1`.
fn upvar_body(prelude: &str, declarator: &str) -> String {
    format!(
        "{prelude}proc wrap {{}} {{\n\
         {declarator} 1 other local\n\
         return $local\n\
         }}\n"
    )
}

#[test]
fn declaration_scan_follows_an_aliased_scoping_command() {
    crate::install_surfaces();
    let src = upvar_body("interp alias {} decl {} upvar\n", "decl");
    assert_eq!(scanned_declaration_lines(&src, "local"), vec![2]);
    // The `::`-qualified spelling of the alias classifies alike.
    let src = upvar_body("interp alias {} decl {} upvar\n", "::decl");
    assert_eq!(scanned_declaration_lines(&src, "local"), vec![2]);
    // Guard: an unbound `decl` declares nothing.
    let src = upvar_body("set y 1\n", "decl");
    assert_eq!(scanned_declaration_lines(&src, "local"), [] as [u32; 0]);
}

#[test]
fn declaration_scan_maps_alias_prefixes_to_original_local_operands() {
    crate::install_surfaces();
    let src = upvar_body("interp alias {} decl {} upvar 1 other\n", "decl");
    // The captured prefix supplies the level and target. Only the written
    // local argument can be a source declaration position.
    let src = src.replace("decl 1 other local", "decl local");
    assert_eq!(scanned_declaration_lines(&src, "local"), vec![2]);
    assert_eq!(scanned_declaration_lines(&src, "other"), [] as [u32; 0]);
}

#[test]
fn declaration_scan_maps_a_prefixed_body_without_reparsing_alias_argv() {
    crate::install_surfaces();
    let src = "interp alias {} body {} if 1\nproc f {} {\nbody {global x}\nputs $x\n}\n";
    assert_eq!(scanned_declaration_lines(src, "x"), vec![2]);
}

#[test]
fn declaration_scan_uses_the_declared_local_tail_of_a_global_name() {
    crate::install_surfaces();
    let src = "namespace eval ::n {variable x 1}\nproc f {} {\nglobal ::n::x\nputs $x\n}\n";
    assert_eq!(scanned_declaration_lines(src, "x"), vec![2]);
    assert_eq!(scanned_declaration_lines(src, "n::x"), [] as [u32; 0]);
}

#[test]
fn declaration_scan_follows_a_renamed_scoping_command() {
    crate::install_surfaces();
    let src = upvar_body("rename upvar decl\n", "decl");
    assert_eq!(scanned_declaration_lines(&src, "local"), vec![2]);
    // The old spelling is gone from the rename onwards.
    let src = upvar_body("rename upvar decl\n", "upvar");
    assert!(
        scanned_declaration_lines(&src, "local").is_empty(),
        "a renamed-away `upvar` must not keep the built-in's grammar"
    );
}

#[test]
fn declaration_scan_abstains_for_a_builtin_shadowed_by_a_user_proc() {
    crate::install_surfaces();
    let src = upvar_body("proc upvar {args} { return 1 }\n", "upvar");
    assert!(
        scanned_declaration_lines(&src, "local").is_empty(),
        "a user `proc upvar` takes the name over; no scope-alias grammar applies"
    );
    // Guard: the unshadowed built-in still declares.
    let src = upvar_body("set y 1\n", "upvar");
    assert_eq!(scanned_declaration_lines(&src, "local"), vec![2]);
}

#[test]
fn declaration_scan_keeps_conditional_lexical_advice_after_a_dynamic_binding() {
    crate::install_surfaces();
    let src = upvar_body("rename $old decl\n", "decl");
    assert!(
        scanned_declaration_lines(&src, "local").is_empty(),
        "a dynamic rename must not make `decl` a scoping statement"
    );
    let src = upvar_body("rename $old decl\n", "upvar");
    assert_eq!(
        scanned_declaration_lines(&src, "local"),
        vec![2],
        "retained original upvar grammar supplies conditional lexical navigation only"
    );
}

#[test]
fn conditional_declaration_preview_declines_explicit_body_replacements() {
    crate::install_surfaces();
    for replacement in ["rename upvar decl", "proc upvar args {}"] {
        let src = format!(
            "rename $old decl\nproc wrap {{}} {{\n{replacement}\nupvar 1 other local\nreturn $local\n}}\n"
        );
        assert_eq!(scanned_declaration_lines(&src, "local"), [] as [u32; 0]);
    }
    let src = upvar_body("rename $old decl\nproc proc args {}\n", "upvar");
    assert_eq!(scanned_declaration_lines(&src, "local"), [] as [u32; 0]);
}

/// The body recursion is registry-driven too: a `global` buried in an
/// aliased control-flow body is only reached if the alias resolves to the
/// command whose argument carries `ArgRole::Body`.
#[test]
fn declaration_scan_recurses_through_an_aliased_body_command() {
    crate::install_surfaces();
    let src = "interp alias {} maybe {} if\n\
               proc p {} {\n\
               maybe {[info exists x]} { global x }\n\
               puts $x\n\
               }\n";
    assert_eq!(scanned_declaration_lines(src, "x"), vec![2]);
    // Guard: an unbound `maybe` carries no body argument to recurse into.
    let src = "set y 1\n\
               proc p {} {\n\
               maybe {[info exists x]} { global x }\n\
               puts $x\n\
               }\n";
    assert_eq!(scanned_declaration_lines(src, "x"), [] as [u32; 0]);
}
