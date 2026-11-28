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
use tcl_lexer::Span;

/// Dialect-invariant optimiser contract (Tcl 8.4–9.1, no interpreter): message
/// wording never selects between competing replacements (#2426).
#[test]
fn rewording_a_candidate_does_not_change_the_surviving_replacement() {
    let winner = |first: &str, second: &str| {
        let mut opts = vec![
            Optimisation::new(DiagCode::O100, first, Span::new(6, 7), "z"),
            Optimisation::new(DiagCode::O100, second, Span::new(6, 7), "y"),
        ];
        sort_optimisations(&mut opts);
        let selected = select_non_overlapping(&opts);
        assert_eq!(selected.len(), 1);
        selected[0].replacement.clone()
    };
    assert_eq!(winner("a", "b"), "y");
    assert_eq!(winner("b", "a"), "y");
}

#[test]
fn multipass_reports_only_edits_that_change_source() {
    let source = "set x 5";
    let mut hint = Optimisation::new(DiagCode::O102, "hint", Span::new(0, 7), "set x 6");
    hint.hint_only = true;
    let unchanged = Optimisation::new(DiagCode::O100, "unchanged", Span::new(0, 7), source);
    let invalid = Optimisation::new(DiagCode::O100, "invalid", Span::new(0, 99), "");
    let changed = Optimisation::new(DiagCode::O100, "changed", Span::new(6, 7), "6");
    let candidates = vec![hint, unchanged, invalid, changed.clone(), changed];
    let (text, applied, iterations) = optimise_source_multipass_using(
        source,
        1,
        |_| candidates.clone(),
        |_, candidates| candidates,
    );
    assert_eq!(text, "set x 6");
    assert_eq!(iterations, 1);
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].message, "changed");
    let (text, applied, _) = optimise_source_multipass_using(
        source,
        1,
        |_| candidates[..3].to_vec(),
        |_, candidates| candidates,
    );
    assert_eq!(text, source);
    assert_eq!(applied.len(), 0);
}

fn registry() -> CommandRegistry {
    // `when` is registry-resolved (no
    // string-pattern fallback in `lower_command`), so any
    // test that lowers iRule code through `optimise_*` must
    // carry the iRules dialect.  Loading it here keeps the
    // helper a one-call site; tests that only lower plain
    // Tcl don't notice the extra commands.
    let mut r = CommandRegistry::build_default();
    r.load_irules();
    r
}

fn optimised(src: &str) -> String {
    let opts = optimise(src, &registry());
    apply_optimisations(src, &opts)
}

fn native_existence_optimisations(source: &str) -> Vec<Optimisation> {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let capture = crate::environment_ingress::captured_native_entry(profile);
    let entry = crate::command_binding::SourceAnalysisEntry {
        native_entry: Some(std::sync::Arc::new(capture.as_entry().clone())),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
            mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
            ..Default::default()
        },
        ..crate::command_binding::SourceAnalysisEntry::default()
    };
    let unit = CompilationUnit::build_with_source_entry(
        source,
        crate::compilation_unit::UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        &entry,
    );
    optimise_unit(&unit, registry, Some(profile))
}

/// The two members of one O125 sink group over `source`: the deletion of
/// the leading assignment, and the insertion that replays it into the
/// branch that consumes it.
fn sink_group(source: &str) -> Vec<Optimisation> {
    let set_end = u32::try_from(source.find('\n').expect("two-line source")).unwrap();
    let body_start = u32::try_from(source.rfind("log $msg").expect("target statement")).unwrap();
    let mut del = Optimisation::new(DiagCode::O125, "delete original", Span::new(0, set_end), "");
    del.group = Some(0);
    let mut ins = Optimisation::new(
        DiagCode::O125,
        "prepend in target body",
        Span::new(body_start, body_start + 8),
        "set msg \"error\"; log $msg",
    );
    ins.group = Some(0);
    vec![del, ins]
}

#[test]
fn group_mate_replacement_does_not_resurrect_a_paired_deletion() {
    // The insertion's replacement holds both the sunk `set msg …` and the
    // `$msg` consuming it, so it reads as a resurrection unless group-mates
    // are exempt. Both members must survive, or the assignment lands twice.
    let source = "set msg \"error\"\nif {$ok} { return } else { log $msg }";
    let mut selected = sink_group(source);
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let cu = CompilationUnit::build_for_dialect(source, registry, false, "f5-irules");
    drop_def_elims_resurrected_by_replacements(&cu, registry, &mut selected);
    assert_eq!(
        selected.len(),
        2,
        "both grouped members must survive, got {selected:?}",
    );
}

#[test]
fn a_dropped_deletion_takes_its_whole_group_with_it() {
    // Control for the exemption above: a resurrecting reference from
    // *outside* the group still drops the deletion, and a group is
    // all-or-nothing, so its other members go with it.
    let source = "set msg \"error\"\nif {$ok} { return } else { log $msg }";
    let mut selected = sink_group(source);
    selected.push(Optimisation::new(
        DiagCode::O100,
        "unrelated rewrite that keeps $msg alive",
        Span::new(
            u32::try_from(source.len()).unwrap(),
            u32::try_from(source.len()).unwrap(),
        ),
        "puts $msg",
    ));
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let cu = CompilationUnit::build_for_dialect(source, registry, false, "f5-irules");
    drop_def_elims_resurrected_by_replacements(&cu, registry, &mut selected);
    assert_eq!(
        selected.len(),
        1,
        "the whole O125 group must go, leaving only the unrelated rewrite, got {selected:?}",
    );
    assert_eq!(selected[0].code, DiagCode::O100);
}
/// Manufactured proposals test only finalisation's safety gate; they do
/// not assert that an optimiser pass emits these proposals for the source.
fn guarded_removal(source: &str, command: &str, replacement: &str) -> Vec<Optimisation> {
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let cu =
        CompilationUnit::build_for_profile(source, registry, false, registry.profile().unwrap());
    let start = u32::try_from(source.find(command).unwrap()).unwrap();
    let end = start + u32::try_from(command.len()).unwrap();
    let raw = vec![
        Optimisation::new(
            DiagCode::O109,
            "definition removal",
            Span::new(start, end),
            "",
        ),
        Optimisation::new(
            DiagCode::O100,
            "surviving source",
            Span::new(
                u32::try_from(source.len()).unwrap(),
                u32::try_from(source.len()).unwrap(),
            ),
            replacement,
        ),
    ];
    finalise_optimisations(&raw, &cu, registry, registry.profile())
}

#[test]
fn original_definition_guard_declines_foreign_source_registry_and_missing_carrier() {
    // naming.optimiser.original-definition-resurrection-guard
    // docs/design/analysis/name-resolution-proofs/optimiser-original-definition-resurrection-guard.md
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let source = "set {b c} 0\n";
    let cu =
        CompilationUnit::build_for_profile(source, registry, false, registry.profile().unwrap());
    let span = Span::new(0, u32::try_from(source.trim_end().len()).unwrap());
    assert!(
        elim_target_vars(&cu, registry, span, false)
            .unwrap()
            .contains(&"b c".to_owned())
    );
    let mut stale = cu.clone();
    stale.source.replace_range(..3, "put");
    assert_eq!(elim_target_vars(&stale, registry, span, false), None);
    let foreign = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    assert_eq!(elim_target_vars(&cu, foreign, span, false), None);
    stale = cu.clone();
    stale.ir_module.lexer_config.strict_quoting ^= true;
    assert_eq!(elim_target_vars(&stale, registry, span, false), None);
    stale = cu;
    stale.top_level.cfg.command_binding_sites.clear();
    for block in stale.top_level.cfg.blocks.values_mut() {
        for statement in &mut block.statements {
            if let Some(tokens) = statement.tokens_mut() {
                tokens.source_binding = None;
            }
        }
    }
    assert_eq!(elim_target_vars(&stale, registry, span, false), None);
}
