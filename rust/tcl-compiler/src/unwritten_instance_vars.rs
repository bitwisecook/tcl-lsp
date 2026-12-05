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

//! Which declared `TclOO` instance variables nothing in the program writes
//! (#2607, variant 2).
//!
//! A class-level `variable v` links `v` into every method the class defines,
//! but declaring it creates nothing: until something writes it, `$v` raises
//! `can't read "v": no such variable` (tclsh 8.6.18 and 9.0.4). The method
//! family therefore treats every declared variable as bound at entry —
//! anything may have written it — which hides the read of one nothing ever
//! writes.
//!
//! [`unwritten_instance_vars`] proves a declared name unwritten, so the
//! method family can drop it from the names bound at entry. Every writer
//! tclsh shows binds the name through a word that spells it — `set v`, `my
//! variable v`, `[my varname v]`, `${ns}::v`, a subclass's or mixin's
//! `variable v` plus a write, `property v` with `configure -v` — or through
//! a name, script or class the module cannot read. The rule, every clause
//! of which must hold:
//!
//! 1. **The module is closed.** No dynamic command-table mutation (which
//!    covers `package require`, `source`, an unresolved head and a redefined
//!    procedure: code that may write `v` through a name it builds from
//!    `info class variables`), no namespace-resolution change, no dynamic or
//!    unretained `TclOO` definition, no unanalysable class, no class
//!    relation to a class the module does not define, and no class recorded
//!    by another document of the workspace.
//! 2. **No name is computed.** Every function's [`DynamicNameBarrier`] is
//!    clear: no `set $n`, `upvar 1 $n`, or other write whose target is
//!    run-time data; and no call binds a dictionary's keys as variables
//!    (`dict with d {}`, the registry's dictionary-body plan), whose names
//!    are data the barrier does not track. A script computed at run time
//!    already keeps every method out of the deep pipeline
//!    ([`crate::receiver_frame`]).
//! 3. **Every occurrence of the name is a read or a declaration.** Each
//!    identifier occurrence of `v` in the source — as a whole word or as a
//!    `::`-separated tail — is a `$v` / `${v}` substitution or a word of a
//!    pure declaration member ([`Module::instance_var_declarations`]).
//!    Anything else, a comment included, may be a write and refutes the
//!    proof.
//!
//! [`DynamicNameBarrier`]: crate::dynamic_names::DynamicNameBarrier
//! [`Module::instance_var_declarations`]: crate::ir::Module::instance_var_declarations

use std::collections::HashSet;

use tcl_registry::CommandRegistry;

use crate::compilation_unit::CompilationUnit;
use crate::naming::normalise_qualified_name as nqn;

/// The declared instance-variable names of `cu`'s methods that nothing in
/// the program writes — see the module docs. `foreign_classes` is whether
/// another document of the workspace defines classes, any of which may
/// subclass one here and write the name.
pub(crate) fn unwritten_instance_vars(
    cu: &CompilationUnit,
    registry: &CommandRegistry,
    foreign_classes: bool,
) -> HashSet<String> {
    let mut candidates: HashSet<&str> = cu
        .methods
        .iter()
        .filter(|(qname, _)| runs_in_receiver_namespace(cu, qname))
        .filter_map(|(_, unit)| unit.method_facts.as_deref())
        .flat_map(|facts| facts.instance_vars.iter().map(String::as_str))
        .filter(|name| is_identifier(name))
        .collect();
    if candidates.is_empty() || foreign_classes || !module_is_closed(cu, registry) {
        return HashSet::new();
    }
    let declarations = &cu.ir_module.instance_var_declarations;
    candidates.retain(|name| only_read_or_declared(&cu.source, name, declarations));
    candidates.into_iter().map(str::to_owned).collect()
}

/// Whether the method `qname` runs with its receiver's namespace current
/// (`TclOO`), the family whose `variable` member only links a name. A family
/// whose members run in the defined entity's namespace (snit, itcl) binds
/// and initialises its declared state itself.
pub(crate) fn runs_in_receiver_namespace(cu: &CompilationUnit, qname: &str) -> bool {
    cu.ir_module.methods.get(qname).is_some_and(|method| {
        matches!(
            method.execution_namespace,
            crate::ir::ExecutionNamespace::RuntimeSelected
        )
    })
}

/// Clauses 1 and 2.
fn module_is_closed(cu: &CompilationUnit, registry: &CommandRegistry) -> bool {
    let module = &cu.ir_module;
    let evidence = module.oo_evidence;
    let trust = &cu.command_mutations;
    if trust.has_dynamic_mutation()
        || trust.changes_command_resolution()
        || evidence.dynamic_target
        || evidence.dynamic_class_relations
        || evidence.unretained_executable_roots
        || evidence.receiver_namespace_script_reachable
        || !module.oo_unanalysed_classes.is_empty()
    {
        return false;
    }
    let names_are_static = cu
        .functions()
        .chain(cu.methods.values())
        .chain(cu.body_units.values())
        .all(|unit| unit.dynamic_names.is_clear());
    if !names_are_static || binds_dictionary_keys(module, registry) {
        return false;
    }
    if module.class_relations.is_empty() {
        return true;
    }
    let classes = crate::compilation_unit::collect_known_classes(&cu.source, registry);
    module.class_relations.iter().all(|(declaring, word)| {
        let namespace = tcl_syntax::naming::key_holder_and_tail(declaring).0;
        let relative = format!("{namespace}::{word}");
        [nqn(word), nqn(&relative)]
            .iter()
            .any(|class| classes.contains(class) || class.starts_with("::oo::"))
    })
}

/// Whether any call in the module, command substitutions included, binds a
/// dictionary's keys as variables ([`crate::value_transfer::dict_body_operand`]).
fn binds_dictionary_keys(module: &crate::ir::Module, registry: &CommandRegistry) -> bool {
    let binds = |head: &str, args: &[String]| {
        crate::value_transfer::dict_body_operand(registry, head, args).is_some()
    };
    let mut found = false;
    for (script, _) in module.executable_script_roots() {
        crate::ir::for_each_statement(script, &mut |stmt| {
            if found {
                return;
            }
            if let crate::ir::Statement::Call { command, args, .. }
            | crate::ir::Statement::Barrier { command, args, .. } = stmt
                && binds(command, args)
            {
                found = true;
                return;
            }
            let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
            found = embedded.opaque
                || embedded.all_commands().any(|words| {
                    let Some((head, rest)) = words.split_first() else {
                        return false;
                    };
                    let rest: Vec<String> = rest.iter().map(|word| word.text.clone()).collect();
                    head.literal().is_some_and(|head| binds(head, &rest))
                });
        });
        if found {
            return true;
        }
    }
    false
}

/// Clause 3 for one name.
fn only_read_or_declared(source: &str, name: &str, declarations: &[tcl_lexer::Span]) -> bool {
    let bytes = source.as_bytes();
    let mut from = 0;
    while let Some(found) = source.get(from..).and_then(|rest| rest.find(name)) {
        let start = from + found;
        let end = start + name.len();
        from = start + 1;
        let before = start.checked_sub(1).map(|index| bytes[index]);
        let after = bytes.get(end).copied();
        if before.is_some_and(is_identifier_byte) || after.is_some_and(is_identifier_byte) {
            continue;
        }
        let read = before == Some(b'$')
            || (start >= 2 && &bytes[start - 2..start] == b"${" && after == Some(b'}'));
        let declared = declarations
            .iter()
            .any(|span| span.start() as usize <= start && end <= span.end() as usize);
        if !read && !declared {
            return false;
        }
    }
    true
}

const fn is_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_identifier(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(is_identifier_byte)
}

#[cfg(test)]
mod tests {
    use super::only_read_or_declared;

    #[test]
    fn occurrences_other_than_reads_and_declarations_refute() {
        let decl = [tcl_lexer::Span::new(9, 10)];
        assert!(only_read_or_declared(
            "variable v; $v ${v} $v(x) vv $vx",
            "v",
            &decl
        ));
        for src in [
            "variable v; set v 1",
            "variable v; set ${ns}::v 1",
            "variable v; my variable v",
            "variable v; # v",
            "variable v; configure -v 1",
        ] {
            assert!(!only_read_or_declared(src, "v", &decl), "{src}");
        }
    }
}
