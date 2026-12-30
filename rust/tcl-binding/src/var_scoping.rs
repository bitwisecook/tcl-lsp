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

fn registry_role_indices(
    registry: tcl_registry::facts::FactView<'_>,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    if command == "namespace upvar" {
        let mut lowered = Vec::with_capacity(args.len() + 1);
        lowered.push("upvar".to_owned());
        lowered.extend_from_slice(args);
        let refs: Vec<&str> = lowered.iter().map(String::as_str).collect();
        return registry
            .arg_indices_for_role("namespace", &refs, tcl_registry::prelude::ArgRole::VarWrite)
            .into_iter()
            .filter_map(|i| i.checked_sub(1))
            .collect();
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    registry.arg_indices_for_role(command, &refs, tcl_registry::prelude::ArgRole::VarWrite)
}

/// Return registry-declared `global` name positions, excluding substitutions.
#[must_use]
pub fn global_declaration_indices(
    registry: tcl_registry::facts::FactView<'_>,
    args: &[String],
) -> Vec<usize> {
    registry_role_indices(registry, "global", args)
        .into_iter()
        .filter(|&i| {
            args.get(i)
                .is_some_and(|a| !a.is_empty() && !a.starts_with('$'))
        })
        .collect()
}

#[must_use]
/// Return registry-declared `variable` name positions, excluding substitutions.
pub fn variable_declaration_indices(
    registry: tcl_registry::facts::FactView<'_>,
    args: &[String],
) -> Vec<usize> {
    registry_role_indices(registry, "variable", args)
        .into_iter()
        .filter(|&i| {
            args.get(i)
                .is_some_and(|a| !a.is_empty() && !a.starts_with('$'))
        })
        .collect()
}

#[must_use]
/// Return registry-declared `my variable` name positions, excluding substitutions.
pub fn my_variable_declaration_indices(
    registry: tcl_registry::facts::FactView<'_>,
    args: &[String],
) -> Vec<usize> {
    registry_role_indices(registry, "my", args)
        .into_iter()
        .filter(|&i| {
            args.get(i)
                .is_some_and(|a| !a.is_empty() && !a.starts_with('$'))
        })
        .collect()
}

#[must_use]
/// Return registry-declared `upvar` local positions whose source and local are static.
pub fn upvar_local_declaration_indices(
    registry: tcl_registry::facts::FactView<'_>,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    registry_role_indices(registry, command, args)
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

#[must_use]
/// Return registry-declared local alias positions, retaining dynamic sources.
pub fn upvar_local_alias_indices(
    registry: tcl_registry::facts::FactView<'_>,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    registry_role_indices(registry, command, args)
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
    registry: tcl_registry::facts::FactView<'_>,
    command: &str,
    args: &[String],
) -> bool {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    registry
        .resolve_invocation(command, &refs, registry.own_surface_query())
        .is_some_and(|selected| {
            selected
                .semantics
                .traits
                .contains(tcl_registry::prelude::Traits::CREATES_SCOPE_ALIAS)
        })
}

/// Indices (into `args`) of the variable names a scope-alias command binds
/// **in the current scope**, or empty for any other command.
///
/// Recognition and layout are registry-driven ([`is_scope_alias_call`] and
/// `ArgRole::VarWrite`); this function only applies the static-name filter.
#[must_use]
pub fn scope_alias_local_indices(
    registry: tcl_registry::facts::FactView<'_>,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    if !is_scope_alias_call(registry, command, args) {
        return Vec::new();
    }
    registry_role_indices(registry, command, args)
        .into_iter()
        .filter(|&i| args.get(i).is_some_and(|a| !a.starts_with('$')))
        .collect()
}

/// Indices (into `args`) of the names an object's self command links into the
/// frame of the method that calls it, as `my variable x` does. Empty for any
/// other command. The head is read as it is written, so this suits a caller that
/// only gives up a proof.
#[must_use]
pub fn self_linked_variable_indices(
    registry: tcl_registry::facts::FactView<'_>,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    if registry.method_dispatch_keyword(command)
        != Some(tcl_registry::MethodDispatchKind::SelfDispatch)
        || !is_scope_alias_call(registry, command, args)
    {
        return Vec::new();
    }
    registry_role_indices(registry, command, args)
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
    registry: tcl_registry::facts::FactView<'_>,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    let Some(spec) = registry.get(command) else {
        return Vec::new();
    };
    if !spec
        .traits
        .contains(tcl_registry::prelude::Traits::ALIASES_GLOBAL)
    {
        return Vec::new();
    }
    registry_role_indices(registry, spec.name, args)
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
/// same registry-driven [`is_scope_alias_call`], but the `upvar` /
/// `namespace upvar` forms use the stricter
/// [`upvar_local_declaration_indices`] pair filter — a `$`-substituted
/// *source* side means there is nothing to navigate to, while the
/// observability flavour still counts the local as a live alias.
#[must_use]
pub fn scope_alias_declaration_indices(
    registry: tcl_registry::facts::FactView<'_>,
    command: &str,
    args: &[String],
) -> Vec<usize> {
    if !is_scope_alias_call(registry, command, args) {
        return Vec::new();
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some(selected) = registry.resolve_invocation(command, &refs, registry.own_surface_query())
    else {
        return Vec::new();
    };
    let Some(positions) = selected.authored_source_scope_alias_arguments() else {
        return Vec::new();
    };
    positions
        .into_iter()
        .filter(|position| {
            args.get(position.local)
                .is_some_and(|name| !name.starts_with('$'))
                && position.preceding_read.is_none_or(|source| {
                    args.get(source).is_some_and(|name| !name.starts_with('$'))
                })
        })
        .map(|position| position.local)
        .collect()
}
