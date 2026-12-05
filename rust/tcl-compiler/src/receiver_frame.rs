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

//! When a receiver-selected (`TclOO`) method body's relative command heads
//! provably resolve as they would in the global namespace (#2607).
//!
//! A `TclOO` method runs with its object's private namespace current
//! (`::oo::ObjN`, or the namespace `createWithNamespace` named), whose
//! command path is `::oo::Helpers` and then `::`. A relative head such as
//! `set` therefore resolves to `::oo::ObjN::set`, then
//! `::oo::Helpers::set`, then `::set`. Lowering cannot name the object, so
//! [`crate::ir_helpers::requires_runtime_command_namespace`] marks such a
//! body and the compilation unit builds it as a complexity-guarded unit:
//! no SSA lattices, so W210 and the rest of the dataflow family stay silent
//! on every method that calls an unqualified command — nearly all of them.
//!
//! Nothing about a method body itself makes the shadow possible; something
//! must *create* a command in a namespace an object can select or search.
//! [`ReceiverFrameProof`] proves no static path to one exists in the module
//! and admits the body to the ordinary deep pipeline only then. The rule,
//! every clause of which must hold:
//!
//! 1. **No computed or frame-relative command-table change.** The module's
//!    command-mutation summary is not [`dynamic`]: no `proc` / `rename` /
//!    `interp alias` / delete with a computed name, no command-binding or
//!    namespace effect inside a receiver- or caller-selected frame (a method
//!    body, `uplevel 1`, `namespace inscope`, a `namespace code` script, a
//!    `namespace eval` of a computed namespace), no `eval` / `uplevel` of a
//!    computed script, no unresolved command head, no `source` /
//!    `package require`, no redefined procedure, no unlowered definition
//!    body.
//! 2. **No namespace resolution change.** No `namespace path`, `import`,
//!    `forget`, `unknown`, `ensemble` or namespace delete anywhere: any of
//!    them could add a namespace an object searches, or import into one.
//! 3. **No script run in an object namespace.** No word anywhere in the
//!    module names a built-in object method that evaluates a script in the
//!    receiver's namespace ([`DefinerFamily::receiver_namespace_script_methods`]:
//!    `my eval`, `$obj eval` after `export eval`, `forward e my eval`), except
//!    as a registry subcommand word of the call's own head (`namespace eval`).
//! 4. **Every relative head is unshadowed by name.** Each relative literal
//!    head the body names (nested bodies and command substitutions included)
//!    is a bare name (no `::`), is not distrusted as a builtin
//!    ([`ModuleCommandMutations::observed_binding_is_the_builtin`]: no
//!    qualified `proc ::ns::set`, no rename or alias onto it, no import into
//!    an opaque namespace), and no procedure, class, `rename` or
//!    `interp alias` target outside `::` carries the same tail.
//!
//! Known gaps, shared with the module-wide command-trust gate (#2164): a
//! command or method name computed at run time (`$p ::ns::set …` with
//! `p = proc`, `my $m {…}` with `m = eval`) is not treated as a definition;
//! and a command created in another file, a package, or a namespace a
//! script outside this module selects is invisible to a single-file proof,
//! exactly as it is for a procedure in a named namespace.
//!
//! [`dynamic`]: ModuleCommandMutations::has_dynamic_mutation
//! [`DefinerFamily::receiver_namespace_script_methods`]: tcl_registry::definer::DefinerFamily::receiver_namespace_script_methods

use std::collections::HashSet;

use tcl_registry::CommandRegistry;
use tcl_registry::definer::{DefinerFamily, MemberCurrentNamespace};

use crate::command_binding::ModuleCommandMutations;
use crate::ir::{Module, Script, Statement};
use crate::ir_helpers::CommandWord;

/// The module-wide half of the #2607 rule, computed once per compilation
/// unit; [`Self::admits`] adds the per-body half.
pub(crate) struct ReceiverFrameProof<'a> {
    module: &'a Module,
    registry: &'a CommandRegistry,
    trust: &'a ModuleCommandMutations,
    known_classes: &'a HashSet<String>,
    module_closed: bool,
}

impl<'a> ReceiverFrameProof<'a> {
    /// Evaluate clauses 1–3 of the module rule.
    pub(crate) fn new(
        module: &'a Module,
        registry: &'a CommandRegistry,
        trust: &'a ModuleCommandMutations,
        known_classes: &'a HashSet<String>,
    ) -> Self {
        let module_closed = !trust.has_dynamic_mutation()
            && !trust.changes_command_resolution()
            && !module.oo_evidence.unretained_executable_roots
            && !module.oo_evidence.dynamic_target
            && !module.oo_evidence.receiver_namespace_script_reachable
            && !module_reaches_receiver_namespace_script(module, registry);
        Self {
            module,
            registry,
            trust,
            known_classes,
            module_closed,
        }
    }

    /// Whether `body`, run in a receiver-selected namespace, resolves every
    /// relative command head exactly as the global namespace does.
    pub(crate) fn admits(&self, body: &Script) -> bool {
        self.module_closed
            && !crate::ir_helpers::any_runtime_selected_command_head(body, self.registry, |head| {
                !self.head_resolves_globally(head)
            })
    }

    /// Clause 4 for one relative head.
    fn head_resolves_globally(&self, head: &str) -> bool {
        if head.is_empty() || head.contains("::") {
            return false;
        }
        if !self.trust.observed_binding_is_the_builtin(head)
            || self.trust.rebinds_tail_outside_global(head)
        {
            return false;
        }
        let global = format!("::{head}");
        let shadows = |qname: &String| {
            *qname != global && tcl_syntax::naming::key_holder_and_tail(qname).1 == head
        };
        !self.module.procedures.keys().any(shadows) && !self.known_classes.iter().any(shadows)
    }
}

/// The built-in method names that run a script with a receiver's namespace
/// current, across every family whose members run in one.
fn receiver_namespace_script_methods() -> impl Iterator<Item = &'static str> {
    DefinerFamily::ALL
        .iter()
        .filter(|family| {
            family.member_current_namespace() == MemberCurrentNamespace::RuntimeReceiver
        })
        .flat_map(|family| family.receiver_namespace_script_methods().iter().copied())
}

/// Clause 3 over every executable IR root: a call word naming a
/// receiver-namespace script method anywhere but as its own head's registry
/// subcommand word.
fn module_reaches_receiver_namespace_script(module: &Module, registry: &CommandRegistry) -> bool {
    let methods: Vec<&str> = receiver_namespace_script_methods().collect();
    if methods.is_empty() {
        return false;
    }
    let mut pending: Vec<&Script> = module
        .executable_script_roots()
        .into_iter()
        .map(|(script, _)| script)
        .collect();
    let mut depth_budget = 1usize << 20;
    while let Some(script) = pending.pop() {
        for stmt in &script.statements {
            depth_budget = depth_budget.saturating_sub(1);
            if depth_budget == 0 || statement_names_method(stmt, registry, &methods) {
                return true;
            }
            pending.extend(crate::ir_helpers::nested_bodies(stmt));
        }
    }
    false
}

/// Whether one statement (or a command substituted into it) names one of
/// `methods` outside its head's registry subcommand position.
fn statement_names_method(stmt: &Statement, registry: &CommandRegistry, methods: &[&str]) -> bool {
    if let Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. } = stmt
        && words_name_method(
            command,
            args.iter().map(|arg| Some(arg.as_str())),
            registry,
            methods,
        )
    {
        return true;
    }
    let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
    embedded.commands.iter().any(|words| {
        let Some((head, rest)) = words.split_first() else {
            return false;
        };
        let head = head.literal().unwrap_or_default();
        words_name_method(
            head,
            rest.iter().map(CommandWord::literal),
            registry,
            methods,
        )
    })
}

fn words_name_method<'w>(
    head: &str,
    args: impl Iterator<Item = Option<&'w str>>,
    registry: &CommandRegistry,
    methods: &[&str],
) -> bool {
    let spec = registry.get(head);
    args.enumerate().any(|(index, word)| {
        word.is_some_and(|word| {
            methods.contains(&word)
                && !(index == 0 && spec.is_some_and(|spec| spec.subcommand(word).is_some()))
        })
    })
}
