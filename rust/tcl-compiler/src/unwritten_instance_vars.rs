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
//!    run-time data; no call binds a dictionary's keys as variables
//!    (`dict with d {}`, the registry's dictionary-body plan), whose names
//!    are data the barrier does not track; and every call whose head is
//!    computed (`$o m`, `[$o m]`, `[C new] m`) has only plain literal
//!    arguments that bind no dictionary keys, since its head may be `set`,
//!    `eval` or `dict` as readily as an object
//!    ([`computed_head_call_is_inert`]). The module-wide summaries in clause
//!    1 and this clause are read without the widening a computed head inside
//!    a substitution adds to them, which this rule replaces. A script
//!    computed at run time already keeps every method out of the deep
//!    pipeline ([`crate::receiver_frame`]).
//! 3. **Every occurrence of the name is a read or a declaration.** Each
//!    identifier occurrence of `v` in the source — as a whole word or as a
//!    `::`-separated tail — is a `$v` / `${v}` substitution or a word of a
//!    pure declaration member ([`Module::instance_var_declarations`]).
//!    Anything else, a comment included, may be a write and refutes the
//!    proof.
//!
//! [`DynamicNameBarrier`]: crate::dynamic_names::DynamicNameBarrier
//! [`Module::instance_var_declarations`]: crate::ir::Module::instance_var_declarations

use std::collections::{HashMap, HashSet};

use tcl_registry::CommandRegistry;

use crate::compilation_unit::CompilationUnit;
use crate::ir_helpers::CommandWord;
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
    let config = crate::dynamic_names::lexer_config_for(registry);
    candidates.retain(|name| only_read_or_declared(&cu.source, name, declarations, config));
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
    if trust.has_dynamic_mutation_except_computed_heads()
        || trust.changes_command_resolution()
        || evidence.dynamic_target
        || evidence.dynamic_class_relations
        || evidence.unretained_executable_roots
        || evidence.receiver_namespace_script_reachable
        || !module.oo_unanalysed_classes.is_empty()
    {
        return false;
    }
    let config = crate::dynamic_names::lexer_config_for(registry);
    let names_are_static = cu
        .functions()
        .chain(cu.methods.values())
        .chain(cu.body_units.values())
        .all(|unit| {
            unit.dynamic_names.is_clear()
                || crate::dynamic_names::dynamic_name_barrier_from(
                    &unit.cfg,
                    unit.cfg.caller_frame_barrier_except_computed_heads,
                    registry,
                    config,
                )
                .is_clear()
        });
    if !names_are_static || some_call_may_write_a_computed_name(cu, registry, config) {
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

/// The second half of clause 2, over every call in the module, command
/// substitutions included: whether one may write a variable whose name is
/// run-time data that the dynamic-name barrier does not track.
///
/// That is a call that binds a dictionary's keys as variables
/// ([`crate::value_transfer::dict_body_operand`]: `dict with d {}`), or a
/// call whose head is computed (`$o m`, `[$o m]`, `[C new] m`) unless it is
/// [`computed_head_call_is_inert`]. The command-binding and caller-frame
/// summaries widen on a computed head inside a substitution but not on one
/// heading a statement; this rule answers both forms alike, and leaves the
/// summaries' other causes to clause 1.
fn some_call_may_write_a_computed_name(
    cu: &CompilationUnit,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> bool {
    let binds = |head: &str, args: &[String]| {
        crate::value_transfer::dict_body_operand(registry, head, args).is_some()
    };
    let mut inert = HashMap::new();
    let mut computed_head_is_inert =
        |words: &[CommandWord]| computed_head_call_is_inert(words, registry, &mut inert);
    let mut found = false;
    for (script, _) in cu.ir_module.executable_script_roots() {
        crate::ir::for_each_statement(script, &mut |stmt| {
            if found {
                return;
            }
            if let crate::ir::Statement::Call { command, args, .. }
            | crate::ir::Statement::Barrier { command, args, .. } = stmt
            {
                if binds(command, args) {
                    found = true;
                    return;
                }
                if statement_head_is_computed(stmt) {
                    let span = stmt.span();
                    let words = cu
                        .source
                        .get(span.start() as usize..span.end() as usize)
                        .map(|text| crate::ir_helpers::tokenise_command_words(text, config));
                    found = !matches!(
                        words.as_deref(),
                        Some([words]) if computed_head_is_inert(words)
                    );
                    if found {
                        return;
                    }
                }
            }
            let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
            found = embedded.opaque
                || embedded.all_commands().any(|words| {
                    let Some((head, rest)) = words.split_first() else {
                        return false;
                    };
                    match head.literal() {
                        Some(head) => {
                            let rest: Vec<String> =
                                rest.iter().map(|word| word.text.clone()).collect();
                            binds(head, &rest)
                        }
                        None => !computed_head_is_inert(words),
                    }
                });
        });
        if found {
            return true;
        }
    }
    false
}

/// Whether a lowered call's head word is a substitution (`$o`, `[C new]`).
fn statement_head_is_computed(stmt: &crate::ir::Statement) -> bool {
    let (crate::ir::Statement::Call { tokens, .. } | crate::ir::Statement::Barrier { tokens, .. }) =
        stmt
    else {
        return false;
    };
    tokens
        .as_ref()
        .and_then(|tokens| tokens.argv_kinds.first())
        .is_none_or(|kind| matches!(kind, tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd))
}

/// Whether a call whose head is computed can write no variable it does not
/// name in its own words — so clause 3 sees any write of the instance
/// variable it makes.
///
/// The head may be any command, `set`, `eval` and `dict` included (tclsh
/// 8.6.18 / 9.0.4: a method running `$c $n 1` with `c = set`, `n = v`, or
/// `$c with d list` with `c = dict`, writes the instance variable `v`). So:
/// the head is not `{*}`-expanded (which can carry leading words); every
/// argument is a plain literal — no substitution, expansion, whitespace,
/// brace, quote, bracket, `$`, `;` or backslash, so no word is a name or a
/// script computed at run time; and no registry command binds a
/// dictionary's keys from any suffix of those words (`with d list`).
/// `cache` memoises the last check per argument list.
fn computed_head_call_is_inert(
    words: &[CommandWord],
    registry: &CommandRegistry,
    cache: &mut HashMap<Vec<String>, bool>,
) -> bool {
    let Some((head, args)) = words.split_first() else {
        return true;
    };
    if head.expanded {
        return false;
    }
    let plain = |word: &CommandWord| {
        !word.substituted
            && !word.expanded
            && !word.raw.is_empty()
            && !word.raw.chars().any(|c| {
                c.is_whitespace() || matches!(c, '$' | '[' | ']' | '{' | '}' | '"' | ';' | '\\')
            })
    };
    if !args.iter().all(plain) {
        return false;
    }
    let texts: Vec<String> = args.iter().map(|word| word.raw.clone()).collect();
    *cache.entry(texts).or_insert_with_key(|texts| {
        !registry.command_names().any(|name| {
            (0..texts.len()).any(|start| {
                crate::value_transfer::dict_body_operand(registry, name, &texts[start..]).is_some()
            })
        })
    })
}

/// Clause 3 for one name. An occurrence is a read when it is the whole name
/// of the `$` / `${` reference before it, as [`tcl_lexer::var_ref_extent`]
/// reads that reference under `config`.
fn only_read_or_declared(
    source: &str,
    name: &str,
    declarations: &[tcl_lexer::Span],
    config: tcl_lexer::LexerConfig,
) -> bool {
    let bytes = source.as_bytes();
    if spells_identifier_by_escape(bytes) {
        return false;
    }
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
        let names_whole = |dollar: usize| {
            tcl_lexer::var_ref_extent(bytes, dollar, config)
                .is_some_and(|extent| extent.is_complete() && extent.name == (start..end))
        };
        let read = (before == Some(b'$') && names_whole(start - 1))
            || (start >= 2 && &bytes[start - 2..start] == b"${" && names_whole(start - 2));
        let declared = declarations
            .iter()
            .any(|span| span.start() as usize <= start && end <= span.end() as usize);
        if !read && !declared {
            return false;
        }
    }
    true
}

/// Whether a backslash escape anywhere in the source can produce an
/// identifier byte, so a write such as `set \x76 1` (tclsh 8.6 / 9.0: writes
/// `v`) hides from the raw-text search. `\a \b \f \n \r \t \v` produce
/// control characters only.
fn spells_identifier_by_escape(bytes: &[u8]) -> bool {
    bytes.windows(2).any(|pair| {
        pair[0] == b'\\'
            && is_identifier_byte(pair[1])
            && !matches!(pair[1], b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v')
    })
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
        let config = tcl_lexer::LexerConfig::default();
        assert!(only_read_or_declared(
            "variable v; $v ${v} $v(x) vv $vx",
            "v",
            &decl,
            config
        ));
        for src in [
            "variable v; set v 1",
            "variable v; set ${ns}::v 1",
            "variable v; my variable v",
            "variable v; # v",
            "variable v; configure -v 1",
            "variable v; set \\x76 1; $v",
            "variable v; set \\166 1; $v",
            "variable v; set \\u0076 1; $v",
            "variable v; set \\q 1; $v",
        ] {
            assert!(!only_read_or_declared(src, "v", &decl, config), "{src}");
        }
    }

    /// `$v::x` reads the qualified `v::x` and `$v:::x` the name `v:::x`
    /// (Tcl 8.4.20 through 9.1.0), so neither is a read of `v`.
    #[test]
    fn a_qualified_reference_is_not_a_read() {
        let decl = [tcl_lexer::Span::new(9, 10)];
        let config = tcl_lexer::LexerConfig::default();
        assert!(only_read_or_declared(
            "variable v; $v:x",
            "v",
            &decl,
            config
        ));
        assert!(!only_read_or_declared(
            "variable v; $v::x",
            "v",
            &decl,
            config
        ));
        assert!(!only_read_or_declared(
            "variable v; $v:::x",
            "v",
            &decl,
            config
        ));
    }
}
