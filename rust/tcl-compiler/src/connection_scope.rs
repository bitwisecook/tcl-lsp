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

//! Cross-event variable scope analysis for iRules connection
//! lifecycles.
//!
//! iRules ``when`` event handlers share a connection-scoped Tcl
//! stack — variables set in one event persist until the
//! connection closes or the variable is explicitly ``unset``.
//! This module computes which local variables flow across
//! ``when`` event boundaries so that per-procedure diagnostics
//! (dead stores, read-before-set, unused variables) can be
//! suppressed when the variable is actually live across events.
//!
//! Used by:
//!
//! - `analyser/diagnostics.rs::emit_racy_static_diagnostics`
//!   (IRULE4005 — ``static::`` cross-event flow from a
//!   non-RULE_INIT event).
//! - The CFG/SSA RBS / unused-var emitters (cross-event
//!   suppression).  The analyser threads
//!   `connection_scope.cross_event_defs` /
//!   `cross_event_imports` through
//!   `emit_cfg_ssa_diagnostics_for_function` so a
//!   ``set::ip [IP::client_addr]`` in `CLIENT_ACCEPTED` that's
//!   read in `HTTP_REQUEST` is not falsely flagged as unused.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};

use tcl_registry::CommandRegistry;
use tcl_registry::events::EventRegistry;

use crate::cfg::Terminator;
use crate::compilation_unit::FunctionUnit;
use crate::def_use::{UseKind, UseSite};
use crate::depth_guard::MAX_EXPR_NODE_DEPTH;
use crate::ir::{Statement, when_event_index, when_event_name};
use crate::naming::split_element_ref;
use crate::script_mentions::ScriptMentions;
use crate::ssa::{UseClass, ValueKey};

/// Variable summary for a single ``when`` event handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventVarSummary {
    /// Event name (e.g. ``"CLIENT_ACCEPTED"``).
    pub event: String,
    /// Variable names defined (set) on at least one path
    /// through the event.
    pub defs: HashSet<String>,
    /// Variable names used at SSA version 0 (read before any
    /// local def).  These are candidate cross-event imports.
    pub uses_before_def: HashSet<String>,
    /// Variable names explicitly ``unset`` in this event.
    pub unsets: HashSet<String>,
}

/// Cross-event variable scope analysis result.
///
/// Built once from
/// the ``::when::*`` subset of `CompilationUnit::procedures`
/// and cached on `CompilationUnit::connection_scope`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectionScope {
    /// Per-event summaries keyed by event name.
    pub summaries: HashMap<String, EventVarSummary>,
    /// Variables defined in one event AND used-before-def in a
    /// handler that may run after it: another one, or any that runs
    /// again on the connection.  Suppresses dead-store / unused-var
    /// diagnostics on the producer side.
    pub cross_event_defs: HashSet<String>,
    /// Variables used-before-def in one handler AND defined in
    /// another that fires no later.
    pub cross_event_imports: HashSet<String>,
    /// [`Self::cross_event_imports`] by the qualified name of the handler that
    /// reads them.  Suppresses W210 in that handler.
    pub handler_imports: HashMap<String, HashSet<String>>,
    /// ``static::`` vars defined in a non-RULE_INIT event and
    /// used cross-event — feeds the **IRULE4005** racy-static
    /// emitter.
    pub racy_static_defs: HashSet<String>,
}

/// The names `writer` defines that `reader` uses, each with the name it uses:
/// `array get v` reads what `set v(k) 1` wrote, and `$v(k)` what `array set v`
/// did (#3397).
fn reads_of_defs<'a>(
    writer: &'a EventVarSummary,
    reader: &'a EventVarSummary,
) -> impl Iterator<Item = (&'a String, &'a String)> {
    let array = |name: &'a str| split_element_ref(name).map(|(array, _)| array);
    writer.defs.iter().flat_map(move |def| {
        let uses = reader.uses_before_def.iter();
        uses.filter(move |used| {
            used == &def || array(def) == Some(used.as_str()) || array(used) == Some(def.as_str())
        })
        .map(move |used| (def, used))
    })
}

/// Build a [`ConnectionScope`] from compiled ``when``
/// procedures.
///
/// `when_procedures`
/// should be the subset of `CompilationUnit::procedures` whose
/// qualified names start with ``::when::``, and `priority` gives the BIG-IP
/// priority of each by that name.
///
/// The def-use chains supply an event's reads, so a branch condition's count
/// too, command substitutions included (#3010, #3166). They name only what the
/// event itself writes when a nested script does the reading, so those scripts
/// are asked about every variable some event writes (#3358).
#[must_use]
pub fn build_connection_scope<S: std::hash::BuildHasher>(
    when_procedures: &HashMap<String, FunctionUnit, S>,
    priority: impl Fn(&str) -> u32,
    commands: &CommandRegistry,
) -> ConnectionScope {
    let registry = EventRegistry::build();
    let turns: Vec<(u32, usize)> = when_procedures
        .keys()
        .map(|qname| (priority(qname), when_event_index(qname)))
        .collect();
    let mut handlers: Vec<EventVarSummary> = Vec::new();
    let mut written: HashSet<String> = HashSet::new();
    for (qname, fu) in when_procedures {
        let summary = extract_event_summary(when_event_name(qname), fu);
        written.extend(summary.defs.iter().cloned());
        handlers.push(summary);
    }
    let mut cross_defs: HashSet<String> = HashSet::new();
    for (fu, handler) in when_procedures.values().zip(&mut handlers) {
        let scripts = script_reads(fu, &written, commands);
        // A timer's script finds the last value any event stored.
        cross_defs.extend(scripts.timers);
        handler.uses_before_def.extend(scripts.entry);
        if reads_unlisted_names(fu) {
            let connection = written.iter().filter(|name| !name.starts_with("static::"));
            handler.uses_before_def.extend(connection.cloned());
        }
    }

    let mut cross_imports: HashSet<String> = HashSet::new();
    let mut handler_imports: HashMap<String, HashSet<String>> = HashMap::new();
    let names: Vec<&String> = when_procedures.keys().collect();
    let mut racy_statics: HashSet<String> = HashSet::new();
    for (i, writer) in handlers.iter().enumerate() {
        for (j, reader) in handlers.iter().enumerate() {
            let (set, read) = (writer.event.as_str(), reader.event.as_str());
            // Handlers of one event run by priority, then in file order.
            let first_run = if set == read {
                turns[i] < turns[j]
            } else {
                !registry.fires_before(read, set)
            };
            let later_run = registry.may_run_again(read);
            let unscoped = set != read && registry.variable_scope_note(set, read).is_none();
            for (var, used) in reads_of_defs(writer, reader) {
                let is_static = var.starts_with("static::");
                if first_run || later_run || is_static {
                    cross_defs.insert(var.clone());
                }
                if first_run {
                    cross_imports.insert(used.clone());
                    let imports = handler_imports.entry(names[j].clone()).or_default();
                    imports.insert(used.clone());
                }
                if is_static && unscoped && set != "RULE_INIT" {
                    racy_statics.insert(var.clone());
                }
            }
        }
    }

    let mut summaries: HashMap<String, EventVarSummary> = HashMap::new();
    for handler in handlers {
        match summaries.entry(handler.event.clone()) {
            Entry::Vacant(slot) => {
                slot.insert(handler);
            }
            Entry::Occupied(mut slot) => {
                let merged = slot.get_mut();
                merged.defs.extend(handler.defs);
                merged.uses_before_def.extend(handler.uses_before_def);
                merged.unsets.extend(handler.unsets);
            }
        }
    }

    ConnectionScope {
        summaries,
        cross_event_defs: cross_defs,
        cross_event_imports: cross_imports,
        handler_imports,
        racy_static_defs: racy_statics,
    }
}

/// Build a per-event variable summary from a compiled ``when``
/// procedure.
///
/// Walks the SSA
/// statements collecting:
///
/// - Names defined on at least one path (excluding global
///   ``::`` names and ``static::`` names destroyed by
///   ``unset``).
/// - Names used at SSA version 0 (i.e. read before any local
///   def — candidate cross-event imports).
/// - Names explicitly ``unset`` in this event.
///
/// Record every `info exists <name>` literal-variable read found in `text`
/// (the base name, namespace-global `::`-prefixed excluded — those aren't
/// connection-scoped). Catches the pattern wherever it appears: a bare
/// statement, a `[info exists …]` command substitution, or a branch condition.
pub(crate) fn scan_info_exists(text: &str, out: &mut HashSet<String>) {
    const NEEDLE: &str = "info exists";
    let mut search = text;
    while let Some(pos) = search.find(NEEDLE) {
        let after = search[pos + NEEDLE.len()..].trim_start();
        // The variable name runs until the first non-name byte (whitespace,
        // `(` array index, `]`/`}` closer, etc.). Keep the base (pre-`(`) name.
        let name: String = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
            .collect();
        let base = name.split('(').next().unwrap_or(&name);
        if !base.is_empty() && !base.starts_with("::") {
            out.insert(base.to_string());
        }
        search = &search[pos + NEEDLE.len()..];
    }
}

/// Walk an expression for embedded command substitutions / raw text and scan
/// each for `info exists` reads (branch conditions hold the `[info exists …]`
/// as a `Command` node).
fn scan_expr_info_exists(node: &crate::expr_ast::ExprNode, out: &mut HashSet<String>, depth: u32) {
    use crate::expr_ast::ExprNode;
    // Native-stack safety net: walks the `ExprNode` tree, one
    // native frame per level. Past the cap, stop descending — a collector
    // that returns the `info exists` reads gathered so far is the safe
    // fallback (reads buried deeper than the cap go unrecorded; never a
    // crash).
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return;
    }
    match node {
        ExprNode::Command { text, .. } | ExprNode::Raw { text } => scan_info_exists(text, out),
        ExprNode::Binary { left, right, .. } => {
            scan_expr_info_exists(left, out, depth + 1);
            scan_expr_info_exists(right, out, depth + 1);
        }
        ExprNode::Unary { operand, .. } => scan_expr_info_exists(operand, out, depth + 1),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            scan_expr_info_exists(condition, out, depth + 1);
            scan_expr_info_exists(true_branch, out, depth + 1);
            scan_expr_info_exists(false_branch, out, depth + 1);
        }
        ExprNode::Call { args, .. } => {
            for a in args {
                scan_expr_info_exists(a, out, depth + 1);
            }
        }
        _ => {}
    }
}

/// The variables a statement, condition or `return` of the event may find as
/// the event began: on some path to the read, the event has not written it.
fn entry_reads(fu: &FunctionUnit) -> HashSet<String> {
    let mut entry: HashSet<ValueKey> = HashSet::new();
    let from_entry = |entry: &HashSet<ValueKey>, symbol, version| {
        let version = fu.ssa.binding_version(symbol, version);
        version == 0 || entry.contains(&(symbol, version))
    };
    loop {
        let before = entry.len();
        for phi in fu.ssa.blocks.values().flat_map(|block| &block.phis) {
            if phi
                .incoming
                .values()
                .any(|&version| from_entry(&entry, phi.name, version))
            {
                entry.insert((phi.name, phi.version));
            }
        }
        if entry.len() == before {
            break;
        }
    }
    let mut names = HashSet::new();
    for chain in fu.def_use.chains.values() {
        let (name, version) = &chain.key;
        // `return {$v}` ends the event with the characters `$v`: no script runs
        // them later, as one may a statement's braced word.
        let is_read = |site: &UseSite| match site.kind {
            UseKind::PhiIncoming => false,
            UseKind::Terminator => {
                site.class != UseClass::Quoted || !returns_braced_word(fu, &site.block)
            }
            UseKind::Operand | UseKind::VariableName => true,
        };
        if name.starts_with("::") || !chain.uses.iter().any(is_read) {
            continue;
        }
        if fu
            .ssa
            .var_symbol(name)
            .is_none_or(|symbol| from_entry(&entry, symbol, *version))
        {
            names.extend(split_element_ref(name).map(|(array, _)| array.to_owned()));
            names.insert(name.clone());
        }
    }
    names
}

/// Whether the event may read a variable no list of its reads names: through a
/// computed name, a script or an unplaced `upvar` in a callee, or code the
/// module cannot see.
fn reads_unlisted_names(fu: &FunctionUnit) -> bool {
    fu.dynamic_names.reads
        || fu.cfg.alias_observations.has_opaque_scope_alias
        || !fu.unseen_effects.sites().is_empty()
        || fu
            .cfg
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .any(crate::ssa::may_read_any_name)
}

fn returns_braced_word(fu: &FunctionUnit, block: &str) -> bool {
    fu.cfg
        .block_id(block)
        .and_then(|id| fu.cfg.blocks.get(&id))
        .is_some_and(|block| {
            matches!(
                block.terminator,
                Some(Terminator::Return { braced: true, .. })
            )
        })
}

/// What the scripts an event's commands take may read, of the variables some
/// event writes.
#[derive(Default)]
struct ScriptReads {
    /// Read as the event runs, where it has not written them itself.
    entry: BTreeSet<String>,
    /// Read by a script left to a timer.
    timers: BTreeSet<String>,
}

fn script_reads(
    fu: &FunctionUnit,
    written: &HashSet<String>,
    commands: &CommandRegistry,
) -> ScriptReads {
    let mut found = ScriptReads::default();
    let names = || written.iter().map(String::as_str);
    for (id, block) in &fu.cfg.blocks {
        // A name with a version here has its reads in the def-use chains.
        let unversioned = |name: &str| {
            let versions = fu.ssa.blocks.get(id).map(|block| &block.exit_versions);
            fu.ssa
                .var_symbol(name)
                .is_none_or(|symbol| versions.is_none_or(|held| !held.contains_key(&symbol)))
        };
        let terminator = block.terminator.as_ref();
        let mut running = ScriptMentions::of_terminator(terminator, commands, false).among(names());
        found
            .timers
            .extend(ScriptMentions::of_terminator_timers(terminator, commands).among(names()));
        for stmt in &block.statements {
            running.extend(ScriptMentions::of_statement(stmt, commands, false).among(names()));
            found
                .timers
                .extend(ScriptMentions::of_statement_timers(stmt, commands).among(names()));
        }
        found
            .entry
            .extend(running.into_iter().filter(|name| unversioned(name)));
    }
    found
}

fn extract_event_summary(event: &str, fu: &FunctionUnit) -> EventVarSummary {
    let mut defs: HashSet<String> = HashSet::new();
    let mut uses_v0: HashSet<String> = HashSet::new();
    let mut unsets: HashSet<String> = HashSet::new();

    for block in fu.ssa.blocks.values() {
        for stmt in &block.statements {
            // Accept both the source surface and the resolved canonical
            // name: lowering stamps `::unset` on a resolved call, and a
            // surface-only test silently misses every `::unset` spelling.
            let is_unset = match &stmt.statement {
                Statement::Call { command, .. } => {
                    command == "unset" || stmt.statement.canonical_command_or_source() == "::unset"
                }
                _ => false,
            };

            for &sym in stmt.defs.keys() {
                let name = fu.ssa.var_name(sym);
                if name.starts_with("::") {
                    continue;
                }
                if !(name.starts_with("static::") && is_unset) {
                    defs.insert(name.to_owned());
                }
            }

            // Track unsets explicitly so the racy-static check
            // can ignore them.  It's the same condition as
            // ``is_unset`` above, but walking ``stmt.defs`` for
            // the names is the canonical shape.
            if is_unset && let Statement::Call { args, .. } = &stmt.statement {
                for a in args {
                    if !a.starts_with("::") && !a.starts_with('-') {
                        unsets.insert(a.clone());
                    }
                }
            }
        }
    }

    // `info exists VAR` reads VAR by *literal name*, not a `$`-substitution, so
    // the SSA never records it as a use — yet it observes cross-event state
    // (e.g. `if {[info exists ans_cleared]}` in DNS_RESPONSE reads a flag set in
    // DNS_REQUEST). Scan statement words AND branch conditions for the pattern
    // so the cross-event sweep keeps the producing store alive (else O126
    // deletes `set ans_cleared 1` and SCCP folds `info exists` to 0 — a
    // miscompile). Conservative: any `info exists <name>` counts as a use.
    for block in fu.cfg.blocks.values() {
        for stmt in &block.statements {
            match stmt {
                Statement::Call { args, .. } | Statement::Barrier { args, .. } => {
                    for a in args {
                        scan_info_exists(a.as_str(), &mut uses_v0);
                    }
                }
                Statement::AssignValue { value, .. } => {
                    scan_info_exists(value.as_str(), &mut uses_v0);
                }
                _ => {}
            }
        }
        if let Some(crate::cfg::Terminator::Branch { condition, .. }) = &block.terminator {
            scan_expr_info_exists(condition, &mut uses_v0, 0);
        }
    }

    uses_v0.extend(entry_reads(fu));
    // A callee's `upvar` may read these (`call show v`, #3393).
    uses_v0.extend(fu.cfg.alias_observations.names.iter().cloned());

    EventVarSummary {
        event: event.to_string(),
        defs,
        uses_before_def: uses_v0,
        unsets,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;

    /// `scan_expr_info_exists` recurses
    /// once per `ExprNode` level, so it needs a depth cap. A tree
    /// built directly is unbounded (the Pratt parser caps its own output at
    /// 256) and empirically overflowed the native stack (SIGABRT) in the low
    /// thousands of levels on a 2 MiB thread. 3000 is past that crash range
    /// and past `MAX_EXPR_NODE_DEPTH` (256); the assertion is that it returns
    /// at all.
    #[test]
    fn deeply_nested_scan_expr_info_exists_survives() {
        use crate::expr_ast::{ExprNode, UnaryOp};
        let mut node = ExprNode::Command {
            text: "[info exists x]".into(),
            start: 0,
            end: 15,
        };
        for _ in 0..3000 {
            node = ExprNode::Unary {
                op: UnaryOp::Not,
                operand: Box::new(node),
            };
        }
        let mut out = HashSet::new();
        scan_expr_info_exists(&node, &mut out, 0);
    }

    fn cu(source: &str) -> CompilationUnit {
        // `when` is registry-resolved.  This
        // module's tests all lower iRule code (`when
        // CLIENT_ACCEPTED { ... }`), so the test registry must
        // load iRules to make `when` resolve to `LoweringHookId
        // ::When`.  Without the load, `when` would fall through
        // to `lower_default` and no `::when::*` procedures would
        // be registered for the connection-scope builder to walk.
        CompilationUnit::build_for(source, &registry(), false)
    }

    fn registry() -> CommandRegistry {
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        registry
    }

    fn when_procs(cu: &CompilationUnit) -> HashMap<String, FunctionUnit> {
        cu.procedures
            .iter()
            .filter(|(qn, _)| qn.starts_with("::when::"))
            .map(|(qn, fu)| (qn.clone(), fu.clone()))
            .collect()
    }

    #[test]
    fn a_returned_braced_word_reads_nothing_3166() {
        let scope = |result: &str| {
            let cu = cu(&format!(
                "when HTTP_REQUEST {{ set static::n 1; set v 1 }}\n\
                 when HTTP_RESPONSE {{ return {result} }}"
            ));
            build_connection_scope(&when_procs(&cu), |_| 500, &registry())
        };
        let quoted = scope("{$static::n$v}");
        assert!(quoted.cross_event_imports.is_empty(), "{quoted:?}");
        assert!(quoted.racy_static_defs.is_empty(), "{quoted:?}");
        let read = scope("$static::n$v");
        assert!(read.cross_event_imports.contains("v"), "{read:?}");
        assert!(read.racy_static_defs.contains("static::n"), "{read:?}");
    }

    #[test]
    fn build_connection_scope_empty_when_no_when_procs() {
        let cu = cu("proc foo {} {}");
        let cs = build_connection_scope(&when_procs(&cu), |_| 500, &registry());
        assert!(cs.summaries.is_empty());
        assert!(cs.cross_event_defs.is_empty());
        assert!(cs.cross_event_imports.is_empty());
        assert!(cs.racy_static_defs.is_empty());
    }

    #[test]
    fn build_connection_scope_records_defs_and_uses() {
        // Two when blocks: CLIENT_ACCEPTED writes ``ip``,
        // HTTP_REQUEST reads ``ip``.  Cross-event flow is
        // valid (CLIENT_ACCEPTED fires before HTTP_REQUEST).
        let source = "
            when CLIENT_ACCEPTED { set ip [IP::client_addr] }
            when HTTP_REQUEST { log local0. \"$ip\" }
        ";
        let cu = cu(source);
        let cs = build_connection_scope(&when_procs(&cu), |_| 500, &registry());
        // ``ip`` is in cross_event_imports / cross_event_defs.
        assert!(cs.cross_event_defs.contains("ip"));
        assert!(cs.cross_event_imports.contains("ip"));
        // No static:: var ⇒ no racy_static_defs.
        assert!(cs.racy_static_defs.is_empty());
    }

    /// #3010: a read in a branch condition imports the variable when the
    /// event has no local version of it there; one set earlier in the same
    /// event does not.
    #[test]
    fn build_connection_scope_counts_branch_condition_reads() {
        let source = "
            when CLIENT_ACCEPTED { set mode 1; set local 1 }
            when SERVER_CONNECTED {
                set local 2
                if {$mode == 1 && $local} { log local0. one }
            }
        ";
        let cu = cu(source);
        let cs = build_connection_scope(&when_procs(&cu), |_| 500, &registry());
        assert!(cs.cross_event_defs.contains("mode"));
        assert!(cs.cross_event_imports.contains("mode"));
        let server = &cs.summaries["SERVER_CONNECTED"];
        assert!(server.uses_before_def.contains("mode"));
        assert!(!server.uses_before_def.contains("local"));
        assert!(!cs.cross_event_defs.contains("local"));
    }

    #[test]
    fn build_connection_scope_flags_racy_static() {
        // ``static::counter`` written in HTTP_REQUEST and read
        // in HTTP_RESPONSE — both per-request events; the
        // cross-event flow is racy.
        let source = "
            when HTTP_REQUEST { incr static::counter }
            when HTTP_RESPONSE { log local0. \"$static::counter\" }
        ";
        let cu = cu(source);
        let cs = build_connection_scope(&when_procs(&cu), |_| 500, &registry());
        assert!(cs.racy_static_defs.contains("static::counter"));
    }

    #[test]
    fn build_connection_scope_skips_rule_init_static() {
        // ``static::`` written in RULE_INIT is **not** racy —
        // RULE_INIT runs once at iRule load.
        let source = "
            when RULE_INIT { set static::config 1 }
            when HTTP_REQUEST { log local0. \"$static::config\" }
        ";
        let cu = cu(source);
        let cs = build_connection_scope(&when_procs(&cu), |_| 500, &registry());
        assert!(!cs.racy_static_defs.contains("static::config"));
    }

    #[test]
    fn build_connection_scope_reads_unset_through_its_canonical_name() {
        // Lowering stamps the resolved `::unset` on the statement, so a
        // surface-only `command == "unset"` test misses the globally
        // qualified spelling and mistakes the unset for a live def.
        let unsets_for = |source: &str| {
            let cu = cu(source);
            build_connection_scope(&when_procs(&cu), |_| 500, &registry())
                .summaries
                .get("HTTP_REQUEST")
                .expect("HTTP_REQUEST summary")
                .unsets
                .clone()
        };
        let bare = unsets_for("when HTTP_REQUEST { set static::c 1\nunset static::c }");
        let qualified = unsets_for("when HTTP_REQUEST { set static::c 1\n::unset static::c }");
        assert!(
            bare.contains("static::c"),
            "bare spelling records the unset"
        );
        assert_eq!(bare, qualified, "both spellings are the same command");
    }

    #[test]
    fn build_connection_scope_merges_duplicate_events() {
        // Two ``when CLIENT_ACCEPTED`` blocks — their summaries
        // are merged.
        let source = "
            when CLIENT_ACCEPTED { set a 1 }
            when CLIENT_ACCEPTED { set b 2 }
            when HTTP_REQUEST { log local0. \"$a $b\" }
        ";
        let cu = cu(source);
        let cs = build_connection_scope(&when_procs(&cu), |_| 500, &registry());
        let s = cs
            .summaries
            .get("CLIENT_ACCEPTED")
            .expect("CLIENT_ACCEPTED summary");
        assert!(s.defs.contains("a") && s.defs.contains("b"));
    }
}
