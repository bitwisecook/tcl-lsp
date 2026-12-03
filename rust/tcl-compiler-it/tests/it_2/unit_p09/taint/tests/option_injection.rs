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

//! T102: option positions, `--` terminators, tight spans, fixes, and calls reached through aliases and renames.

use super::*;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;

fn source_option_context() -> std::sync::Arc<tcl_registry::model::ContextRegistry> {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut catalogue = baseline.commands().project_for_profile(profile);
    let mut descriptor = catalogue.get("regexp").unwrap().clone();
    let options = descriptor
        .options
        .iter()
        .cloned()
        .map(|mut option| {
            if option.name == "--" {
                option.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
            }
            option
        })
        .collect::<Vec<_>>();
    descriptor.options = Box::leak(options.into_boxed_slice());
    catalogue.insert(descriptor);
    std::sync::Arc::new(baseline.with_command_store(std::sync::Arc::new(catalogue)))
}

#[test]
fn actual_option_advice_keeps_selected_terminator_availability_and_source_vector() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Conditional descriptor/operand admission, independently of the kept
    // Native entry. No regexp handler or option value is executed here.
    let current = source_option_context();
    let registry = current.commands();
    let (_owner, unit) = retained_warning_unit(
        "set payload [gets stdin]\nregexp $payload haystack",
        &current,
    );
    let warnings = find_taint_warnings_for_cu(&unit, registry.facts(), None);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.code == DiagCode::T102 && warning.variable == "payload"),
        "the selected regexp schema puts the payload in an option position: {warnings:?}"
    );
}

#[test]
fn actual_option_terminator_withdraws_possible_source_positions() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let current = source_option_context();
    let registry = current.commands();
    let (_owner, terminated) = retained_warning_unit(
        "set payload [gets stdin]\nregexp -- $payload haystack",
        &current,
    );
    let warnings = find_taint_warnings_for_cu(&terminated, registry.facts(), None);
    assert!(
        warnings
            .iter()
            .all(|warning| warning.code != DiagCode::T102),
        "{warnings:?}"
    );
}

/// T102: tainted variable passed to `regexp` without `--` terminator.
#[test]
fn t102_emitted_for_tainted_regexp_pattern() {
    crate::install_surfaces();
    let current =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let (_owner, unit) = retained_warning_unit(
        "set pattern [gets stdin]\nregexp $pattern haystack_value",
        &current,
    );
    let warnings = find_taint_warnings_for_cu(&unit, current.commands().facts(), None);
    assert!(
        warnings
            .iter()
            .any(|w| w.code == DiagCode::T102 && w.variable == "pattern"),
        "expected T102 for tainted $pattern passed to regexp, got {warnings:?}"
    );
}

#[test]
fn t102_suppressed_with_terminator() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    // regexp -- $pattern $haystack  (safe: -- terminates option parsing)
    let warnings = source_warnings(
        "set pattern [gets stdin]\nregexp -- $pattern haystack_value",
        &registry,
        None,
    );
    assert!(
        warnings.iter().all(|w| w.code != DiagCode::T102),
        "-- terminates option parsing: {warnings:?}"
    );
}

#[test]
fn t102_uses_ensemble_subcommand_label_and_t103_for_regexp() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    for (release, registry) in release_registries() {
        // `file delete $u` → T102 labelled "file delete" (ensemble
        // subcommand, via resolve_option_terminator). `regexp $u …` →
        // T103 (regex injection) then T102 (regexp also takes `--`).
        let cu = CompilationUnit::build_for(
            "set u [gets stdin]\nfile delete $u\nregexp $u \"abc\"",
            registry.facts(),
            false,
        );
        let fu = cu.function("::top").unwrap();
        let warnings = find_taint_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.taints,
            &fu.sccp.executable_blocks,
            registry.facts(),
            Some(tcl_registry::model::ingress::resolve_environment(release).analyser_profile()),
            &HashSet::new(),
        );
        let t102 = warnings.iter().find(|w| w.code == DiagCode::T102);
        assert!(
            t102.is_some_and(|w| w.sink_command == "file delete"),
            "{release}: expected a T102 with ensemble label 'file delete', got {warnings:?}",
        );
        assert!(
            warnings
                .iter()
                .any(|w| w.code == DiagCode::T103 && w.sink_command == "regexp"),
            "{release}: expected T103 for tainted regexp pattern, got {warnings:?}",
        );
        // T103 must precede the regexp T102 (the pattern check is
        // emitted before the sink loop).
        let regexp_codes: Vec<&str> = warnings
            .iter()
            .filter(|w| w.sink_command == "regexp")
            .map(|w| w.code.as_str())
            .collect();
        assert_eq!(
            regexp_codes,
            vec!["T103", "T102"],
            "{release}: regexp warnings must be ordered T103 then T102",
        );
    }
}

#[test]
fn t102_suppressed_after_double_dash_terminator() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    // `file delete -- $u`: the `--` terminator protects the path
    // position, so no T102 (W313 still fires elsewhere).
    let cu = CompilationUnit::build_for(
        "set u [gets stdin]\nfile delete -- $u",
        registry.facts(),
        false,
    );
    let fu = cu.function("::top").unwrap();
    let warnings = find_taint_warnings(
        &fu.cfg,
        &fu.ssa,
        &fu.taints,
        &fu.sccp.executable_blocks,
        registry.facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        &HashSet::new(),
    );
    assert!(
        warnings.iter().all(|w| w.code != DiagCode::T102),
        "no T102 when `--` precedes the tainted path, got {warnings:?}",
    );
}

/// FN regression (see `emit_statement_warnings`): T102 must fire for
/// a `set matched [regexp $pattern $s]` capture exactly as it does for
/// the bare `regexp $pattern $s` call it wraps — the earlier code only
/// ran the option-injection check on `Statement::Call`, silently
/// skipping the (dominant, in real Tcl) `set x [cmd ...]` idiom.
#[test]
fn t102_fires_for_assign_value_wrapped_call() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let cu = CompilationUnit::build_for(
        "set haystack text\nset pattern [gets stdin]\nset result [regexp $pattern $haystack]",
        registry.facts(),
        false,
    );
    let fu = cu.function("::top").unwrap();
    let warnings = find_taint_warnings(
        &fu.cfg,
        &fu.ssa,
        &fu.taints,
        &fu.sccp.executable_blocks,
        registry.facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        &HashSet::new(),
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.code == DiagCode::T102 && w.variable == "pattern"),
        "expected T102 for tainted $pattern inside `set result [regexp ...]`, got {warnings:?}"
    );
}

/// T102's diagnostic span must cover only the offending argument
/// (`$pattern`), not the whole statement — tight enough that the
/// editor squiggle sits on the actual problem, matching what W304
/// already does for the same position.
#[test]
fn t102_span_is_tight_around_the_tainted_argument_bare_call() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let src = "set pattern [gets stdin]\nregexp $pattern $haystack";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let fu = cu.function("::top").unwrap();
    let warnings = find_taint_warnings(
        &fu.cfg,
        &fu.ssa,
        &fu.taints,
        &fu.sccp.executable_blocks,
        registry.facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        &HashSet::new(),
    );
    let t102 = warnings
        .iter()
        .find(|w| w.code == DiagCode::T102)
        .expect("expected a T102 warning");
    let slice = &src[t102.span.start() as usize..t102.span.end() as usize];
    assert_eq!(
        slice, "$pattern",
        "T102 span should cover exactly the tainted argument, got {slice:?} from {t102:?}"
    );
}

/// Same tight-span requirement for the `set x [cmd ...]` shape: the
/// embedded command's argument has no token of its own on the
/// `AssignValue` statement, so the span is re-derived from the
/// bracketed value text — this pins that derivation to the exact
/// same byte range as the bare-call case above.
#[test]
fn t102_span_is_tight_around_the_tainted_argument_assign_value() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let src = "set haystack text\nset pattern [gets stdin]\nset result [regexp $pattern $haystack]";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let fu = cu.function("::top").unwrap();
    let warnings = find_taint_warnings(
        &fu.cfg,
        &fu.ssa,
        &fu.taints,
        &fu.sccp.executable_blocks,
        registry.facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        &HashSet::new(),
    );
    let t102 = warnings
        .iter()
        .find(|w| w.code == DiagCode::T102)
        .expect("expected a T102 warning");
    let slice = &src[t102.span.start() as usize..t102.span.end() as usize];
    assert_eq!(
        slice, "$pattern",
        "T102 span should cover exactly the tainted argument, got {slice:?} from {t102:?}"
    );
}

/// T102 must carry a `--`-insertion fix anchored immediately before
/// the tainted argument, so applying it turns the flagged call into
/// the documented safe form (`regexp -- $pattern ...`).
#[test]
fn t102_carries_insert_terminator_fix_at_the_argument_start() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let src = "set pattern [gets stdin]\nregexp $pattern $haystack";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let fu = cu.function("::top").unwrap();
    let warnings = find_taint_warnings(
        &fu.cfg,
        &fu.ssa,
        &fu.taints,
        &fu.sccp.executable_blocks,
        registry.facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        &HashSet::new(),
    );
    let t102 = warnings
        .iter()
        .find(|w| w.code == DiagCode::T102)
        .expect("expected a T102 warning");
    assert_eq!(t102.fixes.len(), 1, "expected exactly one fix: {t102:?}");
    let fix = &t102.fixes[0];
    assert_eq!(
        fix.span.start(),
        fix.span.end(),
        "fix must be a pure insertion"
    );
    assert_eq!(fix.span.start(), t102.span.start());
    assert_eq!(fix.new_text, "-- ");
    let mut fixed = src.to_owned();
    fixed.insert_str(fix.span.start() as usize, &fix.new_text);
    assert_eq!(
        fixed,
        "set pattern [gets stdin]\nregexp -- $pattern $haystack"
    );
}

/// `interp alias {} myregexp {} regexp` makes `myregexp` behave
/// exactly like `regexp` at runtime (tclsh 9.0.4-verified), including
/// its option parsing — so a tainted argument reaching `myregexp`
/// must trip T102 just as it would through the bare `regexp` name.
/// `emit_statement_warnings`'s `canonical_command_or_source()` dispatch
/// (shared by the whole sink family, see the `t100_fires_through_*`
/// tests) resolves the alias for registry classification, while the
/// message and span still anchor on the alias call the source
/// actually wrote.
#[test]
fn t102_fires_through_an_interp_alias() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let src =
        "interp alias {} myregexp {} regexp\nset pattern [gets stdin]\nmyregexp $pattern $haystack";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let fu = cu.function("::top").unwrap();
    let warnings = find_taint_warnings(
        &fu.cfg,
        &fu.ssa,
        &fu.taints,
        &fu.sccp.executable_blocks,
        registry.facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        &HashSet::new(),
    );
    let t102 = warnings
        .iter()
        .find(|w| w.code == DiagCode::T102)
        .unwrap_or_else(|| panic!("expected a T102 warning through the alias, got {warnings:?}"));
    assert_eq!(t102.variable, "pattern");
    assert!(
        t102.message.contains("'regexp'"),
        "message should name the resolved target command, got {:?}",
        t102.message
    );
    // The span/fix still anchor on the alias call's own argument,
    // not some fabricated position for the aliased-to command.
    assert_eq!(t102.fixes.len(), 1);
    let fix = &t102.fixes[0];
    let mut fixed = src.to_owned();
    fixed.insert_str(fix.span.start() as usize, &fix.new_text);
    assert_eq!(
        fixed,
        "interp alias {} myregexp {} regexp\nset pattern [gets stdin]\nmyregexp -- $pattern $haystack"
    );
}

/// `rename regexp myregexp` resolves through the same `CommandAliasMap`
/// mechanism as `interp alias` (see the T100 sibling
/// tests `t100_fires_through_rename_indirection` /
/// `t100_silent_for_unaliased_lookalike_command`), so T102 must also
/// fire through a renamed command name, not just an `interp alias`.
#[test]
fn t102_fires_through_a_rename() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let src = "rename regexp myregexp\nset pattern [gets stdin]\nmyregexp $pattern $haystack";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let fu = cu.function("::top").unwrap();
    let warnings = find_taint_warnings(
        &fu.cfg,
        &fu.ssa,
        &fu.taints,
        &fu.sccp.executable_blocks,
        registry.facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        &HashSet::new(),
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.code == DiagCode::T102 && w.variable == "pattern"),
        "expected T102 for tainted $pattern through the `myregexp` rename, got {warnings:?}"
    );
}

#[test]
fn native_source_option_warnings_keep_original_schema_and_terminator() {
    crate::install_surfaces();
    let context =
        tcl_compiler::environment_ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    for (command, expected) in [
        ("exec $value", true),
        ("exec -- $value", false),
        ("exec {$value}", false),
        ("exec {*}$value", false),
    ] {
        let source = format!("proc run {{value}} {{{command}}}");
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
            &source,
            tcl_compiler::compilation_unit::UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config,
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            &input,
        )
        .with_interprocedural(registry.facts(), Some(profile));
        assert!(unit.ir_module.source_entry().native_entry.is_none());
        assert_eq!(
            unit.ir_module
                .facts
                .original_native_declaration_body_units
                .len(),
            1
        );
        let warnings = find_taint_warnings_for_cu(&unit, registry.facts(), Some(profile));
        assert_eq!(
            warnings.iter().any(|warning| warning.code == DiagCode::T102
                && warning.variable == "value"
                && warning.sink_command == "exec"),
            expected,
            "{command}: {warnings:?}"
        );
        if expected {
            let mut missing = unit.clone();
            missing.ir_module.facts.retained_source_bindings = None;
            assert!(
                find_taint_warnings_for_cu(&missing, registry.facts(), Some(profile))
                    .iter()
                    .all(|warning| warning.code != DiagCode::T102)
            );
            let foreign = tcl_compiler::environment_ingress::resolve_environment("tcl9.0")
                .default_context_registry();
            assert!(
                find_taint_warnings_for_cu(&unit, foreign.commands().facts(), Some(profile))
                    .iter()
                    .all(|warning| warning.code != DiagCode::T102)
            );
        }
    }
}
