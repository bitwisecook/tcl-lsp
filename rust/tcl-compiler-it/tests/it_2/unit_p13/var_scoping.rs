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

//! Moved from `tcl-compiler/src/var_scoping.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::var_scoping::*;

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

fn registry() -> &'static tcl_registry::CommandRegistry {
    tcl_registry::model::ingress::static_context_for("tcl8.6").commands()
}

#[test]
fn global_decls_bare_names_only() {
    crate::install_surfaces();
    let args = v(&["foo", "bar", "$skip"]);
    assert_eq!(
        global_declaration_indices(registry().facts(), &args),
        vec![0, 1]
    );
}

#[test]
fn global_decls_empty_input() {
    crate::install_surfaces();
    assert_eq!(
        global_declaration_indices(registry().facts(), &[]),
        [] as [usize; 0]
    );
}

#[test]
fn global_scope_aliases_are_registry_described() {
    crate::install_surfaces();
    let registry = registry();
    assert_eq!(
        global_scope_alias_local_indices(registry.facts(), "global", &v(&["x", "y"])),
        vec![0, 1]
    );
    assert_eq!(
        global_scope_alias_local_indices(registry.facts(), "upvar", &v(&["1", "x", "y"])).len(),
        0
    );
}

#[test]
fn is_scope_alias_call_recognises_alias_creators() {
    crate::install_surfaces();
    let reg = registry();
    assert!(is_scope_alias_call(reg.facts(), "global", &v(&["g"])));
    assert!(is_scope_alias_call(
        reg.facts(),
        "variable",
        &v(&["n", "1"])
    ));
    assert!(is_scope_alias_call(
        reg.facts(),
        "upvar",
        &v(&["src", "dst"])
    ));
    assert!(is_scope_alias_call(
        reg.facts(),
        "namespace",
        &v(&["upvar", "::ns", "a", "b"])
    ));
    // TclOO's per-object `variable` analogue — the per-subcommand flag.
    assert!(is_scope_alias_call(
        reg.facts(),
        "my",
        &v(&["variable", "x"])
    ));
}

#[test]
fn is_scope_alias_call_rejects_non_alias_commands() {
    crate::install_surfaces();
    let reg = registry();
    assert!(!is_scope_alias_call(reg.facts(), "set", &v(&["x", "1"])));
    assert!(!is_scope_alias_call(
        reg.facts(),
        "namespace",
        &v(&["eval", "::n", "body"])
    ));
    // `my` dispatching an ordinary method is not an alias.
    assert!(!is_scope_alias_call(reg.facts(), "my", &v(&["speak"])));
    assert!(!is_scope_alias_call(reg.facts(), "nosuchcmd", &v(&["x"])));
}

#[test]
fn my_variable_decls_all_names_no_values() {
    crate::install_surfaces();
    // Unlike the top-level `variable` command, the object `variable`
    // method takes only names: `my variable x y z` declares x, y, z.
    let args = v(&["variable", "x", "y", "z"]);
    assert_eq!(
        my_variable_declaration_indices(registry().facts(), &args),
        vec![1, 2, 3]
    );
}

#[test]
fn my_variable_decls_skip_substituted_and_non_variable_subcommand() {
    crate::install_surfaces();
    let args = v(&["variable", "x", "$dyn", "y"]);
    assert_eq!(
        my_variable_declaration_indices(registry().facts(), &args),
        vec![1, 3]
    );
    // A different `my` method (e.g. `my varname x`) is not a declaration.
    assert_eq!(
        my_variable_declaration_indices(registry().facts(), &v(&["varname", "x"])),
        [] as [usize; 0]
    );
    assert_eq!(
        my_variable_declaration_indices(registry().facts(), &[]),
        [] as [usize; 0]
    );
}

#[test]
fn namespace_upvar_lowered() {
    crate::install_surfaces();
    // Lowered form: segmenter produces
    // `namespace upvar ns src dst src2 dst2` as one command.
    let args = v(&["upvar", "::ns", "src", "dst", "src2", "dst2"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "namespace", &args),
        vec![3, 5]
    );
}

#[test]
fn namespace_upvar_space_joined() {
    crate::install_surfaces();
    // Pre-composed command word "namespace upvar".
    let args = v(&["::ns", "src", "dst"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "namespace upvar", &args),
        vec![2]
    );
}

#[test]
fn scope_alias_local_indices_covers_every_form() {
    crate::install_surfaces();
    let reg = registry();
    assert_eq!(
        scope_alias_local_indices(reg.facts(), "global", &v(&["a", "b", "$dyn"])),
        vec![0, 1]
    );
    assert_eq!(
        scope_alias_local_indices(reg.facts(), "variable", &v(&["n", "1", "m"])),
        vec![0, 2]
    );
    assert_eq!(
        scope_alias_local_indices(reg.facts(), "upvar", &v(&["1", "src", "dst"])),
        vec![2]
    );
    assert_eq!(
        scope_alias_local_indices(reg.facts(), "namespace", &v(&["upvar", "::ns", "s", "d"])),
        vec![3]
    );
    // `my variable x y` — resolved via the spec's own role resolver.
    assert_eq!(
        scope_alias_local_indices(reg.facts(), "my", &v(&["variable", "x", "y"])),
        vec![1, 2]
    );
    assert_eq!(
        scope_alias_local_indices(reg.facts(), "puts", &v(&["x"])),
        [] as [usize; 0]
    );
}

#[test]
fn selected_alias_metadata_keeps_registry_root_fallback_and_source_read_filters() {
    crate::install_surfaces();
    // naming.analysis.selected-scope-alias-role-metadata
    // docs/design/analysis/name-resolution-proofs/selected-scope-alias-role-metadata.md
    // Exact authored Registry descriptor query; no native qualified-name test.
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    assert_eq!(
        global_scope_alias_local_indices(registry.facts(), "::global", &v(&["g"])),
        [0]
    );
    assert_eq!(
        global_scope_alias_local_indices(registry.facts(), ":global", &v(&["g"])),
        [] as [usize; 0]
    );
    assert_eq!(
        global_scope_alias_local_indices(registry.facts(), "::::global", &v(&["g"])),
        [] as [usize; 0]
    );
    assert_eq!(
        scope_alias_declaration_indices(registry.facts(), "upvar", &v(&["1", "source", "local"])),
        [2]
    );
    assert_eq!(
        scope_alias_declaration_indices(registry.facts(), "upvar", &v(&["1", "$source", "local"])),
        [] as [usize; 0]
    );
    assert_eq!(
        scope_alias_declaration_indices(
            registry.facts(),
            "variable",
            &v(&["first", "$value", "other"])
        ),
        [0, 2]
    );
    assert!(is_scope_alias_call(
        registry.facts(),
        "my",
        &v(&["variable", "local"])
    ));
    assert!(!is_scope_alias_call(
        registry.facts(),
        "my",
        &v(&["touch", "local"])
    ));
}

#[test]
fn selected_upvar_roles_follow_actual_frame_presence_policy() {
    crate::install_surfaces();
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jim",
        "f5-irules",
    ] {
        let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
        let expected = if matches!(dialect, "tcl8.4" | "tcl8.5" | "f5-irules") {
            vec![]
        } else {
            vec![1]
        };
        assert_eq!(
            upvar_local_alias_indices(registry.facts(), "upvar", &v(&["1", "b"])),
            expected,
            "{dialect}"
        );
        assert!(
            upvar_local_alias_indices(registry.facts(), "upvar", &v(&["-1", "a", "b"])).is_empty(),
            "{dialect}"
        );
    }
}

#[test]
fn upvar_alias_handles_namespace_forms_and_levels() {
    crate::install_surfaces();
    let ns = v(&["upvar", "::ns", "src", "dst", "src2", "dst2"]);
    assert_eq!(
        upvar_local_alias_indices(registry().facts(), "namespace", &ns),
        vec![3, 5]
    );
    let lv = v(&["#0", "caller", "local"]);
    assert_eq!(
        upvar_local_alias_indices(registry().facts(), "upvar", &lv),
        vec![2]
    );
}

#[test]
fn upvar_alias_keeps_local_with_dynamic_source_side() {
    crate::install_surfaces();
    // `upvar 0 $src local` — the declaration parser skips the pair
    // (nothing to navigate to), but `local` is a real alias in this
    // scope, so the observability flavour keeps it.
    let args = v(&["0", "$src", "local"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &args),
        [] as [usize; 0]
    );
    assert_eq!(
        upvar_local_alias_indices(registry().facts(), "upvar", &args),
        vec![2]
    );
}

#[test]
fn upvar_alias_skips_substituted_local() {
    crate::install_surfaces();
    // A `$`-substituted *local* names no static variable — skipped by
    // both flavours.
    let args = v(&["0", "src", "$local"]);
    assert_eq!(
        upvar_local_alias_indices(registry().facts(), "upvar", &args),
        [] as [usize; 0]
    );
}

#[test]
fn upvar_declarations_use_the_selected_frame_level_policy() {
    crate::install_surfaces();
    let tcl84 = tcl_registry::model::ingress::static_context_for("tcl8.4").commands();
    assert_eq!(
        upvar_local_declaration_indices(tcl84.facts(), "upvar", &v(&["1", "b"])),
        [] as [usize; 0]
    );
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &v(&["1", "b"])),
        vec![1],
    );
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &v(&["$lvl", "a", "b"])),
        [] as [usize; 0]
    );
}

#[test]
fn upvar_insufficient_args_empty() {
    crate::install_surfaces();
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &[]),
        [] as [usize; 0]
    );
    // Only level, no pairs.
    let args = v(&["1"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &args),
        [] as [usize; 0]
    );
}

#[test]
fn upvar_multi_pair() {
    crate::install_surfaces();
    // `upvar 1 a la b lb`
    let args = v(&["1", "a", "la", "b", "lb"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &args),
        vec![2, 4]
    );
}

#[test]
fn upvar_rejects_negative_integer_level() {
    crate::install_surfaces();
    // All measured C releases and Jim reject a negative frame selector.
    let args = v(&["-1", "caller", "local"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &args),
        [] as [usize; 0]
    );
}

#[test]
fn upvar_rejects_substituted_pair() {
    crate::install_surfaces();
    // `upvar 1 $cached local` — skip because caller looks
    // like a substitution.
    let args = v(&["1", "$cached", "local"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &args),
        [] as [usize; 0]
    );
}

#[test]
fn upvar_unrelated_command_empty() {
    crate::install_surfaces();
    let args = v(&["a", "b"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "set", &args),
        [] as [usize; 0]
    );
}

#[test]
fn upvar_with_hash_level() {
    crate::install_surfaces();
    // `upvar #0 caller local`
    let args = v(&["#0", "caller", "local"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &args),
        vec![2]
    );
}

#[test]
fn upvar_with_integer_level() {
    crate::install_surfaces();
    // `upvar 1 caller local`
    let args = v(&["1", "caller", "local"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &args),
        vec![2]
    );
}

#[test]
fn upvar_without_level() {
    crate::install_surfaces();
    // `upvar caller local`
    let args = v(&["caller", "local"]);
    assert_eq!(
        upvar_local_declaration_indices(registry().facts(), "upvar", &args),
        vec![1]
    );
}

#[test]
fn variable_decls_reject_substituted_names() {
    crate::install_surfaces();
    let args = v(&["$x", "42", "bar", "99"]);
    assert_eq!(
        variable_declaration_indices(registry().facts(), &args),
        vec![2]
    );
}

#[test]
fn variable_decls_skip_values() {
    crate::install_surfaces();
    // `variable foo 42 bar 99 baz` → names at 0, 2, 4.
    let args = v(&["foo", "42", "bar", "99", "baz"]);
    assert_eq!(
        variable_declaration_indices(registry().facts(), &args),
        vec![0, 2, 4]
    );
}
