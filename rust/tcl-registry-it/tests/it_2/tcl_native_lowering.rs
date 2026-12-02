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

use tcl_registry::hooks::LoweringHookId;
use tcl_registry::{
    CellUpdate, CommandRegistry, CompletionCode, IntrinsicId, NativeLowering, ScopeKind,
};

/// A fixed-completion command touches nothing but its completion code:
/// its resolved effect footprint is closed and barrier-free, so a loop
/// body containing `break`/`continue` keeps its dispatch proofs.
#[test]
fn completion_commands_have_a_closed_effect_footprint() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    for name in ["break", "continue"] {
        let facts = registry
            .resolve_structured_invocation(tcl_registry::InvocationWords::literals(name, &[]), None)
            .resolved()
            .unwrap_or_else(|| panic!("{name} resolves"))
            .facts();
        assert!(!facts.effects.requires_world_barrier(), "{name}");
        assert!(
            facts.effects.accesses().iter().all(|access| access.domain
                != tcl_registry::world_effect::WorldStateDomain::InterpreterPolicy),
            "{name}: {:?}",
            facts.effects.accesses()
        );
    }
}
/// The drift gate: every command the native tier lowers by descriptor
/// carries one, and the descriptor agrees with the common lowering hook
/// or intrinsic the command already declares. A command that gains one of
/// these hooks without a native shape falls back to generic invocation
/// silently, which is exactly the drift this test exists to catch.
#[test]
fn native_tier_commands_carry_a_native_lowering_descriptor() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    let structured = [
        ("set", LoweringHookId::Set),
        ("expr", LoweringHookId::Expr),
        ("if", LoweringHookId::If),
        ("while", LoweringHookId::While),
        ("for", LoweringHookId::For),
        ("return", LoweringHookId::Return),
    ];
    for (name, hook) in structured {
        let spec = registry.get(name).expect(name);
        assert_eq!(spec.lowering_hook, Some(hook), "{name}");
        assert_eq!(
            spec.native_lowering,
            Some(NativeLowering::Structured(hook)),
            "{name} must lower natively through its structural hook"
        );
    }
    let cells = [
        ("incr", LoweringHookId::Incr, CellUpdate::Increment),
        (
            "append",
            LoweringHookId::AppendOrLappend,
            CellUpdate::Append,
        ),
        (
            "lappend",
            LoweringHookId::AppendOrLappend,
            CellUpdate::ListAppend,
        ),
    ];
    for (name, hook, update) in cells {
        let spec = registry.get(name).expect(name);
        assert_eq!(spec.lowering_hook, Some(hook), "{name}");
        assert_eq!(
            spec.native_lowering,
            Some(NativeLowering::CellReadModifyWrite(update)),
            "{name} must lower natively as a cell read-modify-write"
        );
    }
    for (name, code) in [
        ("break", CompletionCode::Break),
        ("continue", CompletionCode::Continue),
    ] {
        let spec = registry.get(name).expect(name);
        assert_eq!(
            spec.native_lowering,
            Some(NativeLowering::Completion(code)),
            "{name} must lower natively to its completion code"
        );
    }
    let puts = registry.get("puts").expect("puts");
    assert_eq!(
        puts.semantic_operation,
        Some(tcl_registry::SemanticOperationId::Intrinsic(
            IntrinsicId::ChannelWrite
        ))
    );
    assert!(
        matches!(
            puts.native_lowering,
            Some(NativeLowering::Intrinsic {
                id: IntrinsicId::ChannelWrite,
                ..
            })
        ),
        "puts must lower natively as the channel-write intrinsic"
    );
    assert_eq!(
        registry.get("proc").expect("proc").native_lowering,
        Some(NativeLowering::Definition)
    );
    for (name, kind) in [
        ("global", ScopeKind::Global),
        ("variable", ScopeKind::NamespaceVariable),
        ("upvar", ScopeKind::Upvar),
    ] {
        assert_eq!(
            registry.get(name).expect(name).native_lowering,
            Some(NativeLowering::Scope(kind)),
            "{name}"
        );
    }
}
/// A descriptor is stamped only where a native shape is implemented;
/// everything else is the generic invocation, stated once here rather
/// than defaulted silently somewhere else.
#[test]
fn undeclared_commands_lower_generically() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    for name in ["string", "list", "catch", "foreach", "switch"] {
        let spec = registry.get(name).expect(name);
        assert_eq!(spec.native_lowering, None, "{name}");
        assert_eq!(spec.native_lowering(), NativeLowering::Generic, "{name}");
    }
    assert_eq!(NativeLowering::Generic.kind_str(), "generic");
}
