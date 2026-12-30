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

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;

use tcl_binding::command_binding::ir::{Module, ProcedureId, for_each_statement};
use tcl_binding::ir_helpers::{CommandWord, evaluated_command_substitutions};
use tcl_registry::Traits;
use tcl_registry::facts::FactView;
use tcl_source::words::WordExpr;
use tcl_syntax::naming::written_command_tail;

use tcl_unit::api::CompilationUnit;
use tcl_unit::taint::is_irules_dialect;

use super::helpers::spans::original_statement_rewrite_span;
use super::{Optimisation, PassContext};

/// The procedures each body names.
type Mentions = HashMap<ProcedureId, HashSet<ProcedureId>>;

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
            .map(tcl_registry::CommandRegistry::facts)
    }) else {
        return;
    };
    let mut event_procs: HashSet<ProcedureId> = HashSet::new();
    let mut event_names: HashSet<String> = HashSet::new();
    let mut user_procs: Vec<ProcedureId> = Vec::new();
    for (id, procedure) in ir_module.procedures.iter() {
        if let Some(event) =
            tcl_unit::source_graph::event_body_for_procedure(ir_module, id, procedure, registry)
        {
            event_procs.insert(*id);
            event_names.insert(event.event().to_owned());
        } else if procedure.body_kind == tcl_binding::command_binding::ir::ProcedureBodyKind::Event
        {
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

    // Reachability from any event handler. A computed call may name any
    // procedure, so nothing is unused beside one.
    let Some(mentions) = mentioned_procs(ir_module, registry) else {
        return;
    };
    let reachable = reachable_procs(&event_procs, &ctx.interproc, &mentions);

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
    let mut unused: Vec<&ProcedureId> = user_procs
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

/// The procedures the commands of each body name, those in a `[…]` included.
/// `None` where a command that runs a procedure it is given computes its name.
fn mentioned_procs(ir_module: &Module, registry: FactView<'_>) -> Option<Mentions> {
    let mut by_name: HashMap<&[u8], Vec<ProcedureId>> = HashMap::new();
    for (id, procedure) in ir_module.procedures.iter() {
        let tail = written_command_tail(procedure.name.as_bytes());
        by_name.entry(tail).or_default().push(*id);
    }
    let mut mentions = Mentions::new();
    let mut computed = false;
    for (id, procedure) in ir_module.procedures.iter() {
        let named = mentions.entry(*id).or_default();
        for_each_statement(&procedure.body, &mut |statement| {
            let substitutions = evaluated_command_substitutions(statement, registry);
            computed |= substitutions.opaque;
            let mut note = |words: &[Option<&str>]| {
                computed |= names_computed_procedure(words, registry);
                for word in words.iter().flatten() {
                    let tail = written_command_tail(word.as_bytes());
                    named.extend(by_name.get(tail).into_iter().flatten());
                }
            };
            if let Some(tokens) = statement.tokens() {
                note(&tokens.words().iter().map(literal_text).collect::<Vec<_>>());
            }
            for words in substitutions.all_commands() {
                note(&words.iter().map(CommandWord::literal).collect::<Vec<_>>());
            }
        });
    }
    (!computed).then_some(mentions)
}

fn literal_text(word: &WordExpr) -> Option<&str> {
    match word {
        WordExpr::Literal { text, .. } | WordExpr::BracedLiteral { text, .. } => Some(text),
        _ => None,
    }
}

/// Whether these words, `None` for a computed one, run a procedure whose name
/// is computed.
fn names_computed_procedure(words: &[Option<&str>], registry: FactView<'_>) -> bool {
    let [Some(command), arguments @ ..] = words else {
        return !words.is_empty();
    };
    registry
        .get(command)
        .is_some_and(|spec| spec.traits.contains(Traits::INVOKES_USER_PROC))
        && arguments.first().is_some_and(Option::is_none)
}

fn reachable_procs(
    roots: &HashSet<ProcedureId>,
    interproc: &tcl_unit::interprocedural::InterproceduralAnalysis,
    mentions: &Mentions,
) -> HashSet<ProcedureId> {
    let mut visited: HashSet<ProcedureId> = HashSet::new();
    let mut stack: Vec<ProcedureId> = roots.iter().copied().collect();
    while let Some(current) = stack.pop() {
        if !visited.insert(current) {
            continue;
        }
        if let Some(summary) = interproc.procedures.get(&current) {
            stack.extend(&summary.calls);
        }
        stack.extend(mentions.get(&current).into_iter().flatten());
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
    use super::*;
    use tcl_unit::interprocedural::{InterproceduralAnalysis, ProcSummary};

    fn fixture_id(procedures: &HashMap<ProcedureId, ProcSummary>, name: &str) -> ProcedureId {
        let mut ids = procedures
            .iter()
            .filter(|(_, summary)| summary.qualified_name == name)
            .map(|(id, _)| *id);
        let id = ids.next().expect("fixture procedure declared");
        assert!(ids.next().is_none(), "fixture procedure {name:?} ambiguous");
        id
    }

    fn summary_with_calls(name: &str, calls: &[ProcedureId], barrier: bool) -> ProcSummary {
        let mut s = ProcSummary::unknown(name);
        s.calls = calls.to_vec();
        s.has_barrier = barrier;
        s
    }

    fn ip_with(procs: &[(&str, &[&str], bool)]) -> InterproceduralAnalysis {
        let issuer = tcl_binding::command_binding::ir::Module::default().procedure_ids;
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
        let reached = reachable_procs(&roots, &ip, &Mentions::new());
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
        let reached = reachable_procs(&roots, &ip, &Mentions::new());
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
}
