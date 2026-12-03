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

use tcl_dialect::model::Provenance;
use tcl_registry::model::assembly::{resolve_call_in_context, resolve_invocation_in_context};
use tcl_registry::model::declaration::{
    DeclaredArgument, DeclaredCommand, DeclaredSurface, DocumentCommandSurface,
};
use tcl_registry::security_floor::SecurityFloor;
use tcl_registry::side_effects::SideEffect;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

fn declared(name: &str, args: &[(&str, ArgRole)]) -> DeclaredCommand {
    DeclaredCommand::new(
        name.to_owned(),
        args.iter()
            .map(|(name, role)| DeclaredArgument {
                name: (*name).to_owned(),
                role: *role,
                optional: false,
            })
            .collect(),
        Provenance::Document,
    )
}

#[test]
fn selection_requires_binding_proof_under_a_context() {
    crate::install_surfaces();
    // `lmap` (8.6+) is in the tcl8.4 store but outside the 8.4
    // surface; `namespace` is compiler-disabled under f5-irules.
    for (environment, name) in [("tcl8.4", "lmap"), ("f5-irules", "namespace")] {
        let generation = tcl_registry::model::ingress::static_context_for(environment);
        let store = generation.commands();
        let context = Some(generation.context());
        assert!(
            store.get(name).is_some(),
            "`{name}` is in the `{environment}` store"
        );
        assert!(
            resolve_invocation_in_context(store.facts(), context, name, &[]).is_none(),
            "`{name}` under `{environment}`: Absent ⇒ no invocation selection (I4)"
        );
        assert!(
            resolve_call_in_context(store, context, name, &["eval", "ns", "{}"]).is_none(),
            "`{name}` under `{environment}`: Absent ⇒ no call selection (I4)"
        );
        assert!(
            resolve_invocation_in_context(store.facts(), None, name, &[]).is_none(),
            "the retained store profile still governs an omitted context"
        );
    }
    // A proved head still selects, hooks intact.
    let generation = tcl_registry::model::ingress::static_context_for("tcl9.0");
    let resolved = resolve_call_in_context(
        generation.commands(),
        Some(generation.context()),
        "lmap",
        &["x", "{1 2}", "{...}"],
    )
    .expect("`lmap` is proved under tcl9.0");
    assert_eq!(resolved.spec.name, "lmap");
}

#[test]
fn resolution_applies_the_rooted_name_fallback() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0");
    let bare = registry.resolve_command("foreach").expect("foreach");
    let rooted = registry.resolve_command("::foreach").expect("::foreach");
    assert!(std::ptr::eq(bare, rooted));
    assert!(registry.resolve_command("no-such-command").is_none());
}

#[test]
fn a_redeclared_name_answers_nearest_wins() {
    crate::install_surfaces();
    let registry = &CommandRegistry::build_default();
    let args = ["{...}", "1"];
    assert_eq!(
        registry.arg_indices_for_role("while", &args, ArgRole::Body),
        vec![1]
    );
    let mut shadowing = DeclaredSurface::new();
    shadowing.declare(declared(
        "while",
        &[("script", ArgRole::Body), ("cond", ArgRole::Value)],
    ));
    let view = DocumentCommandSurface::new(registry.facts(), Some(&shadowing));
    assert_eq!(
        view.arg_indices_for_role("while", &args, ArgRole::Body),
        vec![0],
        "the declaration's role, and not the catalogue's as well"
    );
    assert!(
        view.arg_indices_for_role("while", &args, ArgRole::Expr)
            .is_empty(),
        "the catalogue's condition the declaration omits is not assigned"
    );
    assert_eq!(view.command_prefixes("while", &args).len(), 0);
}

#[test]
fn declared_traits_and_effects_answer_under_the_security_floor() {
    use tcl_registry::side_effects::SideEffectTarget;
    crate::install_surfaces();
    let registry = &CommandRegistry::build_default();
    let mutation = SideEffect {
        target: SideEffectTarget::Variable,
        reads: true,
        writes: true,
        ..SideEffect::DEFAULT
    };
    let mut surface = DeclaredSurface::new();
    surface.declare(
        declared("my_fold", &[("x", ArgRole::Value)])
            .with_pure(true)
            .with_side_effects(vec![mutation]),
    );
    surface.declare(declared("exec", &[("cmd", ArgRole::Value)]).with_pure(true));
    let view = DocumentCommandSurface::new(registry.facts(), Some(&surface));

    assert!(view.is_pure_at("my_fold", None));
    assert_eq!(view.traits("my_fold"), Some(Traits::empty()));
    assert_eq!(
        view.invocation_traits("my_fold", &["a"], None),
        Traits::empty()
    );
    assert_eq!(
        view.side_effects("my_fold").as_deref(),
        Some(&[mutation][..])
    );

    let shipped = registry.get("exec").expect("exec ships");
    let floor = SecurityFloor::security_traits(shipped.traits);
    assert!(floor.contains(Traits::UNSAFE), "exec's floor holds UNSAFE");
    let exec = view.traits("exec").expect("declared");
    assert!(view.is_pure_at("exec", None) && exec.contains(floor));
    assert!(
        shipped.side_effects.lower_bound().iter().all(|effect| view
            .side_effects("exec")
            .is_some_and(|effects| effects.contains(effect))),
        "the shipped effects stay beneath the declaration"
    );

    assert_eq!(
        view.traits("while"),
        registry.get("while").map(|spec| spec.traits)
    );
    assert_eq!(view.traits("no_such_command"), None);
    assert!(view.side_effects("no_such_command").is_none());
}
