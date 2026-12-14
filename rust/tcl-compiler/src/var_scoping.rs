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

//! Variable-scoping command detection.
//!
//! Shared helpers for identifying which tokens in a `global` /
//! `variable` / `upvar` (or `namespace upvar`) command are
//! declarations. Both the LSP `textDocument/declaration` provider
//! and the compiler's memory-SSA alias detector parse these
//! commands; putting the logic here keeps the semantics in one
//! place.
//!
//! Each helper takes the raw argument texts and returns *indices
//! into the argument list* for the positions that name a declared
//! variable. Callers map those indices back to whatever
//! representation they care about — `String` names for memory-SSA,
//! source tokens for the LSP declaration provider.

use std::sync::OnceLock;

use tcl_registry::prelude::ArgRole;

fn default_registry() -> &'static tcl_registry::CommandRegistry {
    static REGISTRY: OnceLock<tcl_registry::CommandRegistry> = OnceLock::new();
    REGISTRY.get_or_init(tcl_registry::CommandRegistry::build_default)
}

/// The positions of `args` the registry gives `role` in a call to `command`.
///
/// `command` may be a compound head such as `namespace upvar`, which spells
/// the command and its leading subcommand words. The registry answers in the
/// bare command's coordinates, so those words go back in front of `args` and
/// the answer shifts past them; which subcommand a word selects, and the role
/// of each word after it, stay the registry's to say.
fn registry_role_indices(
    registry: &tcl_registry::CommandRegistry,
    command: &str,
    args: &[String],
    role: ArgRole,
) -> Vec<usize> {
    let mut words = command.split_whitespace();
    let head = words.next().unwrap_or(command);
    let leading: Vec<&str> = words.collect();
    let refs: Vec<&str> = leading
        .iter()
        .copied()
        .chain(args.iter().map(String::as_str))
        .collect();
    registry
        .arg_indices_for_role(head, &refs, role)
        .into_iter()
        .filter_map(|i| i.checked_sub(leading.len()))
        .collect()
}

fn default_registry_role_indices(command: &str, args: &[String]) -> Vec<usize> {
    registry_role_indices(default_registry(), command, args, ArgRole::VarWrite)
}

/// Return registry-declared `global` name positions, excluding substitutions.
#[must_use]
pub fn global_declaration_indices(args: &[String]) -> Vec<usize> {
    default_registry_role_indices("global", args)
        .into_iter()
        .filter(|&i| {
            args.get(i)
                .is_some_and(|a| !a.is_empty() && !a.starts_with('$'))
        })
        .collect()
}

#[must_use]
/// Return registry-declared `variable` name positions, excluding substitutions.
pub fn variable_declaration_indices(args: &[String]) -> Vec<usize> {
    default_registry_role_indices("variable", args)
        .into_iter()
        .filter(|&i| {
            args.get(i)
                .is_some_and(|a| !a.is_empty() && !a.starts_with('$'))
        })
        .collect()
}

#[must_use]
/// Return registry-declared `my variable` name positions, excluding substitutions.
pub fn my_variable_declaration_indices(args: &[String]) -> Vec<usize> {
    default_registry_role_indices("my", args)
        .into_iter()
        .filter(|&i| {
            args.get(i)
                .is_some_and(|a| !a.is_empty() && !a.starts_with('$'))
        })
        .collect()
}

#[must_use]
/// Return registry-declared `upvar` local positions whose source and local are static.
pub fn upvar_local_declaration_indices(command: &str, args: &[String]) -> Vec<usize> {
    default_registry_role_indices(command, args)
        .into_iter()
        .filter(|&i| {
            args.get(i).is_some_and(|local| !local.starts_with('$'))
                && i > 0
                && args
                    .get(i - 1)
                    .is_some_and(|source| !source.starts_with('$'))
        })
        .collect()
}

/// The position of the namespace word whose variables an alias command links
/// (`namespace upvar`'s `namespace`), as the registry's
/// [`ArgRole::NamespaceName`] places it; `None` for a command that links no
/// namespace's variables (`upvar`).
#[must_use]
pub fn linked_namespace_index(command: &str, args: &[String]) -> Option<usize> {
    if upvar_local_alias_indices(command, args).is_empty() {
        return None;
    }
    registry_role_indices(default_registry(), command, args, ArgRole::NamespaceName)
        .first()
        .copied()
}

#[must_use]
/// Return registry-declared local alias positions, retaining dynamic sources.
pub fn upvar_local_alias_indices(command: &str, args: &[String]) -> Vec<usize> {
    default_registry_role_indices(command, args)
        .into_iter()
        .filter(|&i| args.get(i).is_some_and(|local| !local.starts_with('$')))
        .collect()
}

/// True when `command` (with `args`) creates a scope alias — `global`,
/// `variable`, `upvar`, the `namespace upvar` compound, or `TclOO`'s
/// `my variable`.
///
/// Derived from the registry's [`Traits::CREATES_SCOPE_ALIAS`] trait
/// (top-level commands) and the per-subcommand `creates_scope_alias`
/// flag (`namespace upvar`, `my variable`) — never a hardcoded name
/// list, so a new alias-creating command is registry data only.  A
/// `rename`d or `interp alias`ed spelling is out of static reach by
/// design; the command-binding lattice handles those separately.
#[must_use]
pub fn is_scope_alias_call(
    registry: &tcl_registry::CommandRegistry,
    command: &str,
    args: &[String],
) -> bool {
    let Some(spec) = registry.get(command) else {
        return false;
    };
    if spec
        .traits
        .contains(tcl_registry::prelude::Traits::CREATES_SCOPE_ALIAS)
    {
        return true;
    }
    args.first()
        .and_then(|sub| spec.resolve_subcommand(sub))
        .is_some_and(tcl_registry::SubCommand::creates_scope_alias)
}

/// Indices (into `args`) of the variable names a scope-alias command binds
/// **in the current scope**, or empty for any other command.
///
/// Recognition and layout are registry-driven ([`is_scope_alias_call`] and
/// `ArgRole::VarWrite`); this function only applies the static-name filter.
#[must_use]
pub fn scope_alias_local_indices(
    registry: &tcl_registry::CommandRegistry,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    if !is_scope_alias_call(registry, command, args) {
        return Vec::new();
    }
    let canonical = command.trim_start_matches(':');
    registry_role_indices(registry, canonical, args, ArgRole::VarWrite)
        .into_iter()
        .filter(|&i| args.get(i).is_some_and(|a| !a.starts_with('$')))
        .collect()
}

/// Indices (into `args`) of the local names bound to the interpreter's
/// global namespace by this registry-described command, or empty when the
/// alias targets a namespace or caller frame instead.
///
/// This refines [`scope_alias_local_indices`] with the registry-owned
/// [`tcl_registry::Traits::ALIASES_GLOBAL`] fact.  It deliberately does not
/// name Tcl's `global` command: a dialect extension can declare the same
/// target scope without teaching analysis consumers another spelling.
#[must_use]
pub fn global_scope_alias_local_indices(
    registry: &tcl_registry::CommandRegistry,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    let canonical = command.trim_start_matches(':');
    let Some(spec) = registry.get(canonical) else {
        return Vec::new();
    };
    if !spec
        .traits
        .contains(tcl_registry::prelude::Traits::ALIASES_GLOBAL)
    {
        return Vec::new();
    }
    registry_role_indices(registry, canonical, args, ArgRole::VarWrite)
        .into_iter()
        .filter(|&i| args.get(i).is_some_and(|a| !a.starts_with('$')))
        .collect()
}

/// Indices (into `args`) of the variable names a scope-alias command
/// *declares* for **navigation** consumers (the LSP go-to-declaration
/// provider), or empty for any other command. Layout and parity come from the
/// registry's repeated argument descriptors; this function only applies the
/// navigation-specific source-side filter.
///
/// The navigation twin of [`scope_alias_local_indices`]: recognition is the
/// same registry-driven [`is_scope_alias_call`], but a local whose preceding
/// word is the registry's [`ArgRole::VarCell`] (an `upvar` / `namespace
/// upvar` `otherVar`) is kept only when that cell is static — a
/// `$`-substituted *source* side means there is nothing to navigate to, while
/// the observability flavour still counts the local as a live alias.
#[must_use]
pub fn scope_alias_declaration_indices(
    registry: &tcl_registry::CommandRegistry,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    if !is_scope_alias_call(registry, command, args) {
        return Vec::new();
    }
    let canonical = command.trim_start_matches(':');
    let cells = registry_role_indices(registry, canonical, args, ArgRole::VarCell);
    let is_static = |i: usize| args.get(i).is_some_and(|a| !a.starts_with('$'));
    registry_role_indices(registry, canonical, args, ArgRole::VarWrite)
        .into_iter()
        .filter(|&i| {
            is_static(i)
                && i.checked_sub(1)
                    .filter(|source| cells.contains(source))
                    .is_none_or(is_static)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn global_decls_bare_names_only() {
        let args = v(&["foo", "bar", "$skip"]);
        assert_eq!(global_declaration_indices(&args), vec![0, 1]);
    }

    #[test]
    fn global_decls_empty_input() {
        assert!(global_declaration_indices(&[]).is_empty());
    }

    #[test]
    fn global_scope_aliases_are_registry_described() {
        let registry = tcl_registry::CommandRegistry::build_default();
        assert_eq!(
            global_scope_alias_local_indices(&registry, "global", &v(&["x", "y"])),
            vec![0, 1]
        );
        assert!(
            global_scope_alias_local_indices(&registry, "upvar", &v(&["1", "x", "y"])).is_empty()
        );
    }

    #[test]
    fn variable_decls_skip_values() {
        // `variable foo 42 bar 99 baz` → names at 0, 2, 4.
        let args = v(&["foo", "42", "bar", "99", "baz"]);
        assert_eq!(variable_declaration_indices(&args), vec![0, 2, 4]);
    }

    #[test]
    fn variable_decls_reject_substituted_names() {
        let args = v(&["$x", "42", "bar", "99"]);
        assert_eq!(variable_declaration_indices(&args), vec![2]);
    }

    #[test]
    fn my_variable_decls_all_names_no_values() {
        // Unlike the top-level `variable` command, the object `variable`
        // method takes only names: `my variable x y z` declares x, y, z.
        let args = v(&["variable", "x", "y", "z"]);
        assert_eq!(my_variable_declaration_indices(&args), vec![1, 2, 3]);
    }

    #[test]
    fn my_variable_decls_skip_substituted_and_non_variable_subcommand() {
        let args = v(&["variable", "x", "$dyn", "y"]);
        assert_eq!(my_variable_declaration_indices(&args), vec![1, 3]);
        // A different `my` method (e.g. `my varname x`) is not a declaration.
        assert!(my_variable_declaration_indices(&v(&["varname", "x"])).is_empty());
        assert!(my_variable_declaration_indices(&[]).is_empty());
    }

    #[test]
    fn upvar_without_level() {
        // `upvar caller local`
        let args = v(&["caller", "local"]);
        assert_eq!(upvar_local_declaration_indices("upvar", &args), vec![1]);
    }

    #[test]
    fn upvar_with_integer_level() {
        // `upvar 1 caller local`
        let args = v(&["1", "caller", "local"]);
        assert_eq!(upvar_local_declaration_indices("upvar", &args), vec![2]);
    }

    #[test]
    fn upvar_with_negative_integer_level() {
        // `upvar -1 caller local` — negative levels count from
        // the top of the stack.
        let args = v(&["-1", "caller", "local"]);
        assert_eq!(upvar_local_declaration_indices("upvar", &args), vec![2]);
    }

    #[test]
    fn upvar_with_hash_level() {
        // `upvar #0 caller local`
        let args = v(&["#0", "caller", "local"]);
        assert_eq!(upvar_local_declaration_indices("upvar", &args), vec![2]);
    }

    #[test]
    fn upvar_multi_pair() {
        // `upvar 1 a la b lb`
        let args = v(&["1", "a", "la", "b", "lb"]);
        assert_eq!(upvar_local_declaration_indices("upvar", &args), vec![2, 4]);
    }

    #[test]
    fn upvar_rejects_substituted_pair() {
        // `upvar 1 $cached local` — skip because caller looks
        // like a substitution.
        let args = v(&["1", "$cached", "local"]);
        assert!(upvar_local_declaration_indices("upvar", &args).is_empty());
    }

    #[test]
    fn namespace_upvar_lowered() {
        // Lowered form: segmenter produces
        // `namespace upvar ns src dst src2 dst2` as one command.
        let args = v(&["upvar", "::ns", "src", "dst", "src2", "dst2"]);
        assert_eq!(
            upvar_local_declaration_indices("namespace", &args),
            vec![3, 5]
        );
    }

    #[test]
    fn namespace_upvar_space_joined() {
        // Pre-composed command word "namespace upvar".
        let args = v(&["::ns", "src", "dst"]);
        assert_eq!(
            upvar_local_declaration_indices("namespace upvar", &args),
            vec![2]
        );
    }

    #[test]
    fn upvar_unrelated_command_empty() {
        let args = v(&["a", "b"]);
        assert!(upvar_local_declaration_indices("set", &args).is_empty());
    }

    #[test]
    fn upvar_insufficient_args_empty() {
        assert!(upvar_local_declaration_indices("upvar", &[]).is_empty());
        // Only level, no pairs.
        let args = v(&["1"]);
        assert!(upvar_local_declaration_indices("upvar", &args).is_empty());
    }

    #[test]
    fn upvar_alias_keeps_local_with_dynamic_source_side() {
        // `upvar 0 $src local` — the declaration parser skips the pair
        // (nothing to navigate to), but `local` is a real alias in this
        // scope, so the observability flavour keeps it.
        let args = v(&["0", "$src", "local"]);
        assert!(upvar_local_declaration_indices("upvar", &args).is_empty());
        assert_eq!(upvar_local_alias_indices("upvar", &args), vec![2]);
    }

    #[test]
    fn upvar_alias_skips_substituted_local() {
        // A `$`-substituted *local* names no static variable — skipped by
        // both flavours.
        let args = v(&["0", "src", "$local"]);
        assert!(upvar_local_alias_indices("upvar", &args).is_empty());
    }

    #[test]
    fn upvar_alias_handles_namespace_forms_and_levels() {
        let ns = v(&["upvar", "::ns", "src", "dst", "src2", "dst2"]);
        assert_eq!(upvar_local_alias_indices("namespace", &ns), vec![3, 5]);
        let lv = v(&["#0", "caller", "local"]);
        assert_eq!(upvar_local_alias_indices("upvar", &lv), vec![2]);
    }

    fn registry() -> tcl_registry::CommandRegistry {
        tcl_registry::CommandRegistry::build_default()
    }

    #[test]
    fn is_scope_alias_call_recognises_alias_creators() {
        let reg = registry();
        assert!(is_scope_alias_call(&reg, "global", &v(&["g"])));
        assert!(is_scope_alias_call(&reg, "variable", &v(&["n", "1"])));
        assert!(is_scope_alias_call(&reg, "upvar", &v(&["src", "dst"])));
        assert!(is_scope_alias_call(
            &reg,
            "namespace",
            &v(&["upvar", "::ns", "a", "b"])
        ));
        // TclOO's per-object `variable` analogue — the per-subcommand flag.
        assert!(is_scope_alias_call(&reg, "my", &v(&["variable", "x"])));
    }

    #[test]
    fn is_scope_alias_call_rejects_non_alias_commands() {
        let reg = registry();
        assert!(!is_scope_alias_call(&reg, "set", &v(&["x", "1"])));
        assert!(!is_scope_alias_call(
            &reg,
            "namespace",
            &v(&["eval", "::n", "body"])
        ));
        // `my` dispatching an ordinary method is not an alias.
        assert!(!is_scope_alias_call(&reg, "my", &v(&["speak"])));
        assert!(!is_scope_alias_call(&reg, "nosuchcmd", &v(&["x"])));
    }

    #[test]
    fn scope_alias_local_indices_covers_every_form() {
        let reg = registry();
        assert_eq!(
            scope_alias_local_indices(&reg, "global", &v(&["a", "b", "$dyn"])),
            vec![0, 1]
        );
        assert_eq!(
            scope_alias_local_indices(&reg, "variable", &v(&["n", "1", "m"])),
            vec![0, 2]
        );
        assert_eq!(
            scope_alias_local_indices(&reg, "upvar", &v(&["1", "src", "dst"])),
            vec![2]
        );
        assert_eq!(
            scope_alias_local_indices(&reg, "namespace", &v(&["upvar", "::ns", "s", "d"])),
            vec![3]
        );
        // `my variable x y` — resolved via the spec's own role resolver.
        assert_eq!(
            scope_alias_local_indices(&reg, "my", &v(&["variable", "x", "y"])),
            vec![1, 2]
        );
        assert!(scope_alias_local_indices(&reg, "puts", &v(&["x"])).is_empty());
    }

    /// A local is navigable only when the `VarCell` it links is static
    /// (#2259); a local with no cell word before it keeps its own filter.
    #[test]
    fn scope_alias_declarations_pair_each_local_with_its_cell() {
        let reg = registry();
        for (command, args, expected) in [
            ("upvar", &["1", "src", "dst"][..], vec![2]),
            ("upvar", &["1", "$src", "dst"][..], vec![]),
            ("::upvar", &["a", "la", "$b", "lb"][..], vec![1]),
            ("namespace", &["upvar", "::ns", "s", "d"][..], vec![3]),
            ("namespace", &["upvar", "::ns", "$s", "d"][..], vec![]),
            ("global", &["a", "$dyn", "b"][..], vec![0, 2]),
            ("variable", &["n", "$v", "m"][..], vec![0, 2]),
        ] {
            assert_eq!(
                scope_alias_declaration_indices(&reg, command, &v(args)),
                expected,
                "{command} {args:?}"
            );
        }
    }

    /// The namespace an alias links comes from the registry's role, in either
    /// spelling of the head; `upvar` links a frame, not a namespace.
    #[test]
    fn the_linked_namespace_word_is_the_registry_namespace_role() {
        assert_eq!(
            linked_namespace_index("namespace", &v(&["upvar", "::ns", "s", "d"])),
            Some(1)
        );
        assert_eq!(
            linked_namespace_index("namespace upvar", &v(&["::ns", "s", "d"])),
            Some(0)
        );
        assert_eq!(linked_namespace_index("upvar", &v(&["1", "s", "d"])), None);
        assert_eq!(
            linked_namespace_index("namespace", &v(&["eval", "::ns", "set x 1"])),
            None
        );
    }

    /// A compound head (`namespace upvar`) answers in its own coordinates
    /// exactly as the bare head with the subcommand word in front does; the
    /// registry, not the spelling, says which word is which (#2259).
    #[test]
    fn a_compound_head_reads_the_registry_roles_of_its_subcommand() {
        let reg = registry();
        for role in [ArgRole::VarCell, ArgRole::VarWrite] {
            for tail in [
                &["::ns", "s", "d"][..],
                &["::ns", "a", "la", "$b", "lb"][..],
            ] {
                let compound = registry_role_indices(&reg, "namespace upvar", &v(tail), role);
                let mut split = vec!["upvar"];
                split.extend_from_slice(tail);
                let bare: Vec<usize> = registry_role_indices(&reg, "namespace", &v(&split), role)
                    .into_iter()
                    .map(|i| i - 1)
                    .collect();
                assert!(!compound.is_empty(), "{role:?} {tail:?}");
                assert_eq!(compound, bare, "{role:?} {tail:?}");
            }
        }
        assert_eq!(
            registry_role_indices(
                &reg,
                "namespace upvar",
                &v(&["::ns", "s", "d"]),
                ArgRole::VarCell
            ),
            vec![1]
        );
        // A subcommand that links nothing has no such role.
        assert!(
            registry_role_indices(
                &reg,
                "namespace eval",
                &v(&["::ns", "set x 1"]),
                ArgRole::VarWrite
            )
            .is_empty()
        );
    }

    #[test]
    fn upvar_uses_argument_count_not_level_text() {
        assert_eq!(
            upvar_local_declaration_indices("upvar", &v(&["$lvl", "a", "b"])),
            vec![2]
        );
        assert_eq!(
            upvar_local_declaration_indices("upvar", &v(&["1", "b"])),
            vec![1]
        );
    }
}
