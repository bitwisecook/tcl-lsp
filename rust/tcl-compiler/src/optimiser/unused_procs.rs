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

//! Unused-proc commenting pass (O124) for iRules.
//!
//! When an iRule defines procs that are never called from any
//! event handler (transitively), this pass suggests commenting
//! them out. Only applies to iRules with at least one non-RULE_INIT
//! event — iRules that look like libraries (only procs, maybe a
//! `RULE_INIT` setting static variables) are excluded, since their
//! procs are called externally.
//!
//! The pass reports `O124` with a replacement that prefixes every
//! non-empty body line with `# ` and prepends an explanatory
//! header line. It runs only for the iRules dialect. If any
//! reachable proc has a `has_barrier` flag (dynamic dispatch —
//! `eval`, `uplevel`, etc.), the pass bails out to avoid false
//! positives.

use std::collections::HashSet;
use tcl_core_types::DiagCode;

use crate::compilation_unit::CompilationUnit;
use crate::taint::is_irules_dialect;

use super::helpers::spans::original_statement_rewrite_span;
use super::{Optimisation, PassContext};

/// Run the unused-procs pass.
///
/// No-op unless [`PassContext::dialect`] resolves to the iRules profile.  Both
/// spellings reach it: the canonical `f5-irules` (which
/// [`tcl_dialect::DialectProfile::irules`] returns directly) and the `irules`
/// alias, which the dialect catalogue resolves onto the same profile — the two
/// names `active_dialect()` accepts interchangeably.
pub fn run(ctx: &mut PassContext<'_>, cu: &CompilationUnit) {
    if !is_irules_dialect(ctx.dialect) {
        return;
    }

    let ir_module = &cu.ir_module;
    if ir_module.procedures.is_empty() {
        return;
    }

    let Some(registry) = ctx.registry.or_else(|| {
        ir_module
            .source_metadata_input
            .as_ref()
            .map(|input| input.borrowed_context_registry().commands().as_ref())
    }) else {
        return;
    };
    let mut event_procs: HashSet<crate::ir::ProcedureId> = HashSet::new();
    let mut event_names: HashSet<String> = HashSet::new();
    let mut user_procs: Vec<crate::ir::ProcedureId> = Vec::new();
    for (id, procedure) in ir_module.procedures.iter() {
        if let Some(event) =
            crate::source_graph::event_body_for_procedure(ir_module, id, procedure, registry)
        {
            event_procs.insert(*id);
            event_names.insert(event.event().to_owned());
        } else if procedure.body_kind == crate::ir::ProcedureBodyKind::Event {
            return;
        } else {
            user_procs.push(*id);
        }
    }

    if user_procs.is_empty() {
        return;
    }

    // Skip library iRules — only procs + optional RULE_INIT.
    if is_library_irule(&event_names) {
        return;
    }

    // Reachability from any event handler.
    let reachable = reachable_procs(&event_procs, &ctx.interproc);

    // Conservative escape hatch: any reachable proc with a
    // dynamic barrier could dynamically dispatch to an otherwise
    // "unused" proc, so suppress O124 entirely. `has_unknown_calls`
    // is deliberately not checked — it fires for impure built-in
    // commands (`pool`, `puts`, …) that cannot invoke user procs.
    for qname in &reachable {
        if let Some(summary) = ctx.interproc.procedures.get(qname)
            && summary.has_barrier
        {
            return;
        }
    }

    // Report user procs not reachable from any event.
    let mut unused: Vec<&crate::ir::ProcedureId> = user_procs
        .iter()
        .filter(|q| !reachable.contains(*q))
        .collect();
    unused.sort();

    for qname in unused {
        let Some(ir_proc) = ir_module.procedures.get(qname) else {
            continue;
        };
        let Some(span) = original_statement_rewrite_span(ctx, ir_proc.span) else {
            continue;
        };
        let range = span.as_range();
        if range.end > ctx.source.len() || range.start >= ctx.source.len() {
            continue;
        }
        let proc_text = &ctx.source[range];
        let replacement = comment_out(proc_text, &ir_proc.name);
        let message = format!(
            "Proc '{}' is not called from any event and can be removed",
            ir_proc.name,
        );

        ctx.report(Optimisation::new(
            DiagCode::O124,
            message,
            span,
            replacement,
        ));
    }
}

/// Return `true` when the set of event names looks like a library
/// iRule — nothing except optionally `RULE_INIT`.
fn is_library_irule(event_names: &HashSet<String>) -> bool {
    event_names.iter().all(|n| n == "RULE_INIT")
}

fn reachable_procs(
    roots: &HashSet<crate::ir::ProcedureId>,
    interproc: &crate::interprocedural::InterproceduralAnalysis,
) -> HashSet<crate::ir::ProcedureId> {
    let mut visited: HashSet<crate::ir::ProcedureId> = HashSet::new();
    let mut stack: Vec<crate::ir::ProcedureId> = roots.iter().copied().collect();
    while let Some(current) = stack.pop() {
        if !visited.insert(current) {
            continue;
        }
        if let Some(summary) = interproc.procedures.get(&current) {
            for callee in &summary.calls {
                if !visited.contains(callee) {
                    stack.push(*callee);
                }
            }
        }
    }
    visited
}

/// Comment every non-empty line of `text` (preserving empties as
/// `#`) and prepend an explanatory banner.
fn comment_out(text: &str, proc_name: &str) -> String {
    let mut out = format!("# [O124] Unused proc — '{proc_name}' is not called from any event\n");
    let line_count = text.split('\n').count();
    for (i, line) in text.split('\n').enumerate() {
        if line.trim().is_empty() {
            out.push('#');
        } else {
            out.push_str("# ");
            out.push_str(line);
        }
        if i + 1 < line_count {
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::interprocedural::test_body_identity::{edge_labels, fixture_id};
    use std::collections::HashMap;

    use super::*;
    use crate::interprocedural::{InterproceduralAnalysis, ProcSummary};

    fn summary_with_calls(
        name: &str,
        calls: &[crate::ir::ProcedureId],
        barrier: bool,
    ) -> ProcSummary {
        let mut s = ProcSummary::unknown(name);
        s.calls = calls.to_vec();
        s.has_barrier = barrier;
        s
    }

    fn ip_with(procs: &[(&str, &[&str], bool)]) -> InterproceduralAnalysis {
        let issuer = crate::ir::Module::default().procedure_ids;
        let ids: HashMap<_, _> = procs
            .iter()
            .map(|(name, _, _)| (*name, issuer.allocate()))
            .collect();
        assert_eq!(
            ids.len(),
            procs.len(),
            "synthetic analytical fixture labels are unique"
        );
        let mut ip = InterproceduralAnalysis::default();
        for (name, calls, barrier) in procs {
            let edges: Vec<_> = calls
                .iter()
                .map(|name| *ids.get(name).expect("fixture callee declared"))
                .collect();
            ip.procedures
                .insert(ids[name], summary_with_calls(name, &edges, *barrier));
        }
        ip
    }

    #[test]
    fn library_irule_detected_when_only_rule_init_events() {
        let mut s = HashSet::new();
        assert!(is_library_irule(&s));
        s.insert("RULE_INIT".into());
        assert!(is_library_irule(&s));
        s.insert("HTTP_REQUEST".into());
        assert!(!is_library_irule(&s));
    }

    #[test]
    fn reachable_procs_follows_call_chain() {
        let ip = ip_with(&[
            ("::when::HTTP_REQUEST", &["::a"], false),
            ("::a", &["::b"], false),
            ("::b", &[], false),
            ("::unused", &[], false),
        ]);
        let roots: HashSet<_> = [fixture_id(&ip.procedures, "::when::HTTP_REQUEST")]
            .into_iter()
            .collect();
        let reached = reachable_procs(&roots, &ip);
        assert!(reached.contains(&fixture_id(&ip.procedures, "::when::HTTP_REQUEST")));
        assert!(reached.contains(&fixture_id(&ip.procedures, "::a")));
        assert!(reached.contains(&fixture_id(&ip.procedures, "::b")));
        assert!(!reached.contains(&fixture_id(&ip.procedures, "::unused")));
    }

    #[test]
    fn reachable_procs_handles_cycles() {
        let ip = ip_with(&[
            ("::when::HTTP_REQUEST", &["::a"], false),
            ("::a", &["::b"], false),
            ("::b", &["::a"], false),
        ]);
        let roots: HashSet<_> = [fixture_id(&ip.procedures, "::when::HTTP_REQUEST")]
            .into_iter()
            .collect();
        let reached = reachable_procs(&roots, &ip);
        assert_eq!(reached.len(), 3);
    }

    #[test]
    fn comment_out_prefixes_every_line() {
        let out = comment_out("proc foo {} {\n  puts hi\n}\n", "foo");
        assert!(out.starts_with("# [O124] Unused proc — 'foo'"));
        assert!(out.contains("# proc foo {} {"));
        assert!(out.contains("#   puts hi"));
        // Empty trailing line becomes `#`.
        assert!(out.ends_with('#'));
    }

    #[test]
    fn dialect_gate_rejects_non_irules() {
        // The canonical spelling, straight from the profile accessor.
        assert!(is_irules_dialect(Some(
            tcl_dialect::DialectProfile::irules()
        )));
        // And the `irules` *alias*, which reaches the same profile only by
        // going through the catalogue lookup — the leg that can regress.
        assert!(is_irules_dialect(Some(
            tcl_registry::model::ingress::resolve_environment("irules").analyser_profile()
        )));
        assert_eq!(
            tcl_registry::model::ingress::resolve_environment("irules")
                .analyser_profile()
                .name,
            tcl_dialect::DialectProfile::irules().name,
            "the `irules` alias must still canonicalise onto the iRules profile"
        );
        assert!(!is_irules_dialect(Some(
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile()
        )));
        assert!(!is_irules_dialect(None));
    }

    fn run_pass(
        source: &str,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
        ip: InterproceduralAnalysis,
    ) -> Vec<Optimisation> {
        let result = run_pass_borrowed(source, dialect, &ip);
        drop(ip);
        result
    }

    fn run_pass_borrowed(
        source: &str,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
        ip: &InterproceduralAnalysis,
    ) -> Vec<Optimisation> {
        // `when` (and any other dialect-gated structured command)
        // is registry-resolved, so the test registry must carry the
        // dialect's command set before lowering iRule code. The shared
        // per-profile cache is the same one production resolves through,
        // and the profile catalogue canonicalises the `"irules"` alias, so
        // both spellings load the iRules pack exactly as
        // `is_irules_dialect` recognises both.
        let registry = tcl_registry::model::ingress::static_context_for(
            dialect.map_or("tcl", |profile| profile.name),
        )
        .commands();
        let cu = CompilationUnit::build_for(source, registry, false);
        let mut actual = InterproceduralAnalysis::default();
        for (id, summary) in &ip.procedures {
            let body_id = fixture_id(&cu.ir_module.procedures, &summary.qualified_name);
            let mut bound = summary.clone();
            bound.calls = edge_labels(ip, &ip.procedures[id].calls)
                .iter()
                .map(|label| fixture_id(&cu.ir_module.procedures, label))
                .collect();
            actual.procedures.insert(body_id, bound);
        }
        let mut ctx = super::super::manager::build_pass_context(&cu, registry, dialect);
        ctx.interproc = actual;
        run(&mut ctx, &cu);
        ctx.optimisations
    }
}
