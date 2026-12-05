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

//! The diagnostics pipeline itself: the per-unit dispatcher and its memo, de-duplication and disabled codes.

use super::*;

#[test]
fn emit_cfg_ssa_diagnostics_runs_without_panicking_on_empty_source() {
    crate::install_surfaces();
    // Smoke test — the orchestrator handles empty input
    // gracefully (an empty CompilationUnit yields no
    // diagnostics).
    let mut a = tcl_irules::analyser();
    a.emit_document_cfg_ssa_diagnostics_for_test("");
    assert_eq!(
        a.result.diagnostics,
        [] as [tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
}
/// A memoised `CompilationUnit` (built via `build_for_memoized`
/// and fed through the `cu_override` seam) must yield **byte-identical**
/// diagnostics to the whole-file path — both on a cold cache (all misses,
/// proving the refactor) and a warm cache (all hits, proving the cache key
/// captures every lattice input).
const MEMOIZED_DIAGNOSTIC_SNIPPETS: [&str; 6] = [
    "proc a {x} {\n  if {$x} { set y 1 }\n  return $y\n}\nproc b {} { a 1 }\n",
    "set g 0\nproc inc {} { global g; incr g }\ninc\nputs $g\n",
    "proc f {n} {\n  set acc 0\n  for {set i 0} {$i < $n} {incr i} { set acc [expr {$acc + $i}] }\n  return $acc\n}\nproc g {} { set z 9; set z 10; return $z }\n",
    "namespace eval n {\n  proc p {a} { set b $a; return $b }\n}\nset r [n::p 3]\n",
    "oo::class create K {\n  method m {a} { set n $a; return $n }\n}\nproc top {} { set q 1; set q 2 }\n",
    // Constructor object typing through the memo: `set o [K new]` types
    // `o` as OBJECT(::K), so `$o gone` is validated (W308). Exercises
    // the `known_classes` thread on `LatticeRequest` + the memo key.
    "oo::class create K {\n  method m {} { return 1 }\n}\nproc top {} { set o [K new]; $o gone }\n",
];

fn memo_diagnostic_input() -> tcl_model::input::ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
            .expect("known Logical fixture metadata")
            .default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    )
}

#[derive(Default)]
struct MemoDiagnosticWorkerCache {
    entries: Vec<(
        tcl_compiler::body_analysis_capsule::BodyLatticeInputs,
        tcl_compiler::compilation_unit::FunctionUnit,
    )>,
    rebuilds: usize,
}

impl MemoDiagnosticWorkerCache {
    pub(super) fn function(
        &mut self,
        request: &tcl_compiler::compilation_unit::LatticeRequest<'_>,
        registry: &tcl_registry::CommandRegistry,
    ) -> tcl_compiler::compilation_unit::FunctionUnit {
        use tcl_compiler::body_analysis_capsule::{BodyLatticeCommandBindings, BodyLatticeInputs};
        let body = BodyLatticeInputs::retain_original_worker_request(request, registry.facts())
            .expect("the actual current declaration issued this lattice request");
        let bindings = BodyLatticeCommandBindings::from(request.command_bindings.clone());
        let metadata = request.original_metadata_context(registry.facts());
        let trust = request.command_trust.snapshot();
        let inputs = tcl_compiler::compilation_unit::OriginalFunctionLatticeInputs {
            qname: request.qname,
            params: request.params,
            upvar_procs: request.upvar_procs,
            proc_params: request.proc_params,
            global_write_procs: request.global_write_procs,
            command_bindings: &bindings,
            procedure_summary_owners: request.procedure_summary_owners,
            lexer_config: request.lexer_config,
            profile: request.dialect.map(tcl_dialect::DialectProfile::cache_key),
            dialect: request.dialect.map_or("", |profile| profile.name),
            param_constants: request.param_constants,
            known_classes: request.known_classes,
            traced_variables: request.traced_variables,
            has_dynamic_variable_trace: request.has_dynamic_variable_trace,
            original_declaration_body: request
                .original_source_procedure()
                .filter(|procedure| {
                    procedure.body_kind
                        == tcl_binding::command_binding::ir::ProcedureBodyKind::OriginalDeclaration
                })
                .map(|_| request.body_id),
            plain_command_dispatch: request.plain_command_dispatch,
            metadata_context: &metadata,
            source_metadata_input: request.source_metadata_input,
            event_body: request.irules_event_body,
            command_trust: &trust,
            analysis_context: request.analysis_context,
        };
        let unit = body
            .original_function_lattice(&inputs, registry.facts())
            .expect("the complete original worker accepts its unchanged request");
        self.rebuilds += 1;
        self.entries
            .retain(|(_, cached)| cached.name != request.qname);
        self.entries.push((body, unit.clone()));
        unit
    }
}

fn memo_diagnostic_unit(
    source: &str,
    input: &tcl_model::input::ResolvedAnalysisInput,
    settings: &std::sync::Arc<tcl_model::input::OriginalAnalyserSourceSettings>,
    cache: &mut MemoDiagnosticWorkerCache,
) -> tcl_compiler::compilation_unit::CompilationUnit {
    let context = input.context_registry();
    let registry = context.commands();
    let body_config = input.lexer_config().normalized();
    let body = |text: &str, namespace: &str| {
        tcl_lowering::lowering::OriginalBodyLoweringTemplate::lower(
            text,
            namespace,
            registry.facts(),
            body_config,
            Some(input.unit_profile()),
        )
    };
    let syntax =
        |request: &tcl_lowering::lowering::SourceBodySyntaxRequest| request.lower_neutral();
    let mut lattice = |request: &tcl_compiler::compilation_unit::LatticeRequest<'_>| {
        cache.function(request, registry)
    };
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_memoized_with_original_body_lowering_and_source_settings(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        &mut lattice,
        (&body, &syntax, None),
        None,
        (input, settings),
    );
    assert_eq!(unit.ir_module.source_metadata_input.as_ref(), Some(input));
    unit.with_interprocedural(registry.facts(), Some(input.unit_profile()))
}

fn analyse_memo_diagnostic_unit(
    source: &str,
    input: &tcl_model::input::ResolvedAnalysisInput,
    cache: &mut MemoDiagnosticWorkerCache,
) -> tcl_diagnostics::analyser::AnalysisResult {
    let mut analyser = tcl_irules::analyser().with_resolved_input(input.clone());
    let settings = analyser.source_compilation_settings();
    let unit = memo_diagnostic_unit(source, input, &settings, cache);
    analyser.set_cu_override(std::sync::Arc::from(unit));
    analyser.analyse(source, "tcl")
}

#[test]
fn memoized_compilation_unit_diagnostics_match_whole_file() {
    crate::install_surfaces();
    let input = memo_diagnostic_input();
    for source in MEMOIZED_DIAGNOSTIC_SNIPPETS {
        let want = tcl_irules::analyser()
            .with_resolved_input(input.clone())
            .analyse(source, "tcl");
        let mut cache = MemoDiagnosticWorkerCache::default();
        let cold = analyse_memo_diagnostic_unit(source, &input, &mut cache);
        assert!(
            want.diagnostics == cold.diagnostics,
            "cold diagnostic equality: {source}"
        );
        assert!(
            !cache.entries.is_empty(),
            "no issued lattice requests: {source}"
        );
        let entries = cache.entries.len();
        let callbacks = cache.rebuilds;
        let warm = analyse_memo_diagnostic_unit(source, &input, &mut cache);
        assert!(
            want.diagnostics == warm.diagnostics,
            "warm diagnostic equality: {source}"
        );
        assert_eq!(cache.entries.len(), entries);
        assert!(cache.rebuilds > callbacks);
    }
}
#[test]
fn memoized_compilation_unit_shift_correctness() {
    crate::install_surfaces();
    let input = memo_diagnostic_input();
    let bodies = "proc a {} { return $undef }\n\
             proc b {} { set y 1; set y 2; return $y }\n\
             proc c {x} {\n  if {$x} { set z 1; set z 2 }\n  for {set i 0} {$i < 3} {incr i} { set w $q }\n  return $z\n}\n\
             proc d {n} {\n  while {$n} { catch { set r $undef2 } }\n  switch -- $n { 1 { set s 1; set s 2 } default { return $missing } }\n}\n";
    let shifted = format!("set top 0\nset top2 1\n# a comment line\n{bodies}");
    let mut cache = MemoDiagnosticWorkerCache::default();
    let _ = analyse_memo_diagnostic_unit(bodies, &input, &mut cache);
    let entries = cache.entries.len();
    let callbacks = cache.rebuilds;
    let got = analyse_memo_diagnostic_unit(&shifted, &input, &mut cache);
    let want = tcl_irules::analyser()
        .with_resolved_input(input)
        .analyse(&shifted, "tcl");
    assert!(
        want.diagnostics == got.diagnostics,
        "shifted current-source diagnostic equality"
    );
    assert_eq!(cache.entries.len(), entries);
    assert!(cache.rebuilds > callbacks);
    assert!(
        !want.diagnostics.is_empty(),
        "exercise positioned diagnostics"
    );
    // A Logical declaration does not certify source-independent neutral reuse.
    // A shifted request must pass the original worker rebind or rebuild; entry
    // count alone is never treated as a cache hit.
}
#[test]
fn logical_for_condition_keeps_its_used_parameter_reference() {
    crate::install_surfaces();
    let source = MEMOIZED_DIAGNOSTIC_SNIPPETS[2];
    let input = memo_diagnostic_input();
    let whole = tcl_irules::analyser()
        .with_resolved_input(input.clone())
        .analyse(source, "tcl");
    let mut cache = MemoDiagnosticWorkerCache::default();
    let cold = analyse_memo_diagnostic_unit(source, &input, &mut cache);
    let warm = analyse_memo_diagnostic_unit(source, &input, &mut cache);
    for (kind, result) in [("whole", whole), ("cold", cold), ("warm", warm)] {
        assert!(
            !result.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == DiagCode::W214 && diagnostic.message.contains("Parameter 'n'")
            }),
            "{kind}: the original for condition references n",
        );
    }
}
