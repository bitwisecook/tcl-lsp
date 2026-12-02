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

//! Registry lookup over the installed Tcl surface.

use tcl_dialect::model::{Family, SurfaceQuery};
use tcl_registry::{
    Traits,
    registry::{CommandRegistry, MethodDispatchKind},
};

#[test]
fn get_resolves_global_qualifier_to_builtin() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert!(reg.get("::foreach").is_some());
    assert_eq!(
        reg.get("::for").map(|s| s.name),
        reg.get("for").map(|s| s.name)
    );
    assert!(reg.get("::nonexistent_command").is_none());
}

#[test]
fn switch_names_is_dialect_filtered() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let regsub = reg.get("regsub").expect("regsub spec");
    // `-command` is Tcl 9.0+ (TIP 463); the always-available
    // switches appear in every dialect.
    let in_86 = regsub.switch_names(Some(SurfaceQuery::core(Family::Tcl, "8.6")));
    assert!(in_86.contains(&"-all"), "{in_86:?}");
    assert!(in_86.contains(&"-nocase"), "{in_86:?}");
    assert!(
        !in_86.contains(&"-command"),
        "9.0-only -command leaked into 8.6: {in_86:?}",
    );
    let in_90 = regsub.switch_names(Some(SurfaceQuery::core(Family::Tcl, "9.0")));
    assert!(
        in_90.contains(&"-command"),
        "-command missing under 9.0: {in_90:?}",
    );
    // No filter → every declared option, no duplicates.
    let all = regsub.switch_names(None);
    assert!(all.contains(&"-command"));
    let mut dedup = all.clone();
    dedup.sort_unstable();
    dedup.dedup();
    assert_eq!(dedup.len(), all.len(), "switch_names returned duplicates");
}

#[test]
fn lookup_for_command() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let spec = reg.get("for").unwrap();
    assert_eq!(spec.name, "for");
    assert!(spec.traits.contains(Traits::CONTROL_FLOW));
    assert!(spec.traits.contains(Traits::HAS_LOOP_BODY));
    assert_eq!(spec.arity, tcl_registry::arity::Arity::exact(4));
}

/// `declares_command_at` answers "is this in a fresh
/// interpreter's command table", which is strictly narrower than `get`'s
/// "is this a spelling a call site may write".
///
/// Every row is oracle-verified on tclsh 9.0.4 and 8.6.14 via
/// `info commands <name>` in a fresh `interp create`.
#[test]
fn declares_command_at_is_the_fresh_interpreter_command_table() {
    super::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    // `info commands ::set` -> ::set
    for name in ["set", "::set", "puts", "::puts", "if", "foreach"] {
        assert!(reg.declares_command_at(name), "{name} is a global builtin");
    }
    // `info commands ::tcl::mathop::+` -> ::tcl::mathop::+
    for name in [
        "tcl::mathop::+",
        "::tcl::mathop::+",
        "oo::define",
        "::oo::define",
    ] {
        assert!(
            reg.declares_command_at(name),
            "{name} is a namespaced builtin"
        );
    }
    // `info commands ::+` -> {} and `+ 1 2` -> invalid command name "+".
    // Only qualified mathop names are registered by the Tcl command pack.
    for name in ["+", "::+", "eq", "::eq", "in", "::in"] {
        assert!(
            !reg.declares_command_at(name),
            "{name} is only callable after `namespace import ::tcl::mathop::*`",
        );
    }
    // A name nothing declares.
    for name in ["notACommand", "::notACommand", "define"] {
        assert!(!reg.declares_command_at(name), "{name}");
    }
}

#[test]
fn smoke_lookup_set_command() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let spec = reg.get("set").expect("`set` must be a known command");
    assert!(
        spec.arity.min <= 1 && spec.arity.max >= 1,
        "set must accept at least a variable name: {:?}",
        spec.arity
    );
}

/// Tcl 9.0.4: inside a method the bare words resolve to the receiving
/// object's `my` command or the `::oo::Helpers` namespace path, while every
/// global `::keyword` spelling is absent. Generic registry lookup must not
/// turn those contextual bare specs into nonexistent global commands.
#[test]
fn rooted_contextual_commands_do_not_fall_back_to_bare_specs() {
    super::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    for (head, expected) in [
        ("my", MethodDispatchKind::SelfDispatch),
        ("next", MethodDispatchKind::NextChain),
        ("nextto", MethodDispatchKind::NextChain),
        ("self", MethodDispatchKind::Introspection),
    ] {
        assert_eq!(registry.method_dispatch_keyword(head), Some(expected));
        assert_eq!(
            registry.method_dispatch_keyword(&format!("::{head}")),
            None,
            "tclsh9.0.4 has no global ::{head} command"
        );
    }
    for qualified in [
        "oo::Helpers::next",
        "::oo::Helpers::next",
        "oo::Helpers::nextto",
        "::oo::Helpers::nextto",
        "oo::Helpers::self",
        "::oo::Helpers::self",
    ] {
        assert_eq!(registry.method_dispatch_keyword(qualified), None);
    }

    assert!(registry.is_self_receiver_call("self", None));
    assert!(registry.is_self_receiver_call("self", Some("object")));
    assert!(!registry.is_self_receiver_call("::self", None));
    assert!(!registry.is_self_receiver_call("::self", Some("object")));
    for qualified in ["oo::Helpers::self", "::oo::Helpers::self"] {
        assert!(
            registry.is_self_receiver_call(qualified, None),
            "no-argument {qualified} is the real qualified helper command"
        );
        assert!(
            registry.is_self_receiver_call(qualified, Some("object")),
            "{qualified} is the real qualified helper command"
        );
    }

    for head in [
        "callback",
        "classvariable",
        "link",
        "my",
        "mymethod",
        "next",
        "nextto",
        "self",
    ] {
        let rooted = format!("::{head}");
        assert!(registry.get(head).is_some(), "bare {head}");
        assert!(registry.get(&rooted).is_none(), "rooted {head}");
        assert!(
            registry
                .get_for_surface(&rooted, registry.own_surface_query())
                .is_none(),
            "profiled rooted {head}"
        );
        assert!(!registry.has_command_in_this_dialect(&rooted), "{rooted}");
        assert!(!registry.declares_command_at(&rooted), "{rooted}");
        assert!(
            !registry.resolves_only_in_method_context(&rooted),
            "{rooted}"
        );
        assert!(!registry.requires_oo_method_frame(&rooted), "{rooted}");
    }
    assert!(!registry.binds_method_alias("::link"));

    for (rooted, canonical) in [
        ("::set", "set"),
        ("::oo::Helpers::self", "oo::Helpers::self"),
    ] {
        assert_eq!(registry.get(rooted).map(|spec| spec.name), Some(canonical));
        assert!(registry.has_command_in_this_dialect(rooted), "{rooted}");
        assert!(registry.known_in_any_dialect(rooted), "{rooted}");
        assert!(registry.declares_command_at(rooted), "{rooted}");
    }
}
