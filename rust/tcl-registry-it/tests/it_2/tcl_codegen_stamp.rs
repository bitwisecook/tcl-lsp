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

use tcl_registry::codegen_stamp::*;
use tcl_registry::hooks::CodegenHookId;
use tcl_registry::{CommandRegistry, CommandSpec, IntrinsicId, SubCommand};

fn registry_with(spec: CommandSpec) -> CommandRegistry {
    let mut registry = CommandRegistry::build_default();
    registry.insert(spec);
    registry
}

/// A pack command whose stamp is its `alias_of` target's own records the
/// target; the same command naming a target that lacks the stamp, or
/// naming none, records its own name.
#[test]
fn the_identity_is_the_target_only_where_the_stamp_is_the_target_s_own() {
    super::install_surfaces();
    let stamp = CodegenStamp::Codegen(CodegenHookId::Lassign);
    for (alias_of, identity) in [
        (Some("lassign"), "lassign"),
        (Some("lsort"), "vendor::unpack"),
        (None, "vendor::unpack"),
    ] {
        let registry = registry_with(CommandSpec {
            name: "vendor::unpack",
            alias_of,
            codegen_hook: Some(CodegenHookId::Lassign),
            ..CommandSpec::DEFAULT
        });
        let call = registry
            .resolve_call("vendor::unpack", &["$l", "a"], None)
            .expect("the pack command resolves");
        assert_eq!(call.stamp_site(stamp), StampSite::Command);
        assert_eq!(
            call.stamp_identity(registry.facts(), stamp),
            identity,
            "{alias_of:?}"
        );
    }
}

/// The overriding shape the condition exists for: a command that keeps a
/// shipped hook under its own name, naming an unrelated `alias_of`,
/// records its own name, never the unrelated target.
#[test]
fn an_override_with_an_unrelated_alias_keeps_its_own_identity() {
    super::install_surfaces();
    let mut shipped = CommandRegistry::build_default()
        .get("lassign")
        .expect("lassign ships")
        .clone();
    shipped.alias_of = Some("lsort");
    let registry = registry_with(shipped);
    let call = registry
        .resolve_call("lassign", &["$l", "a"], None)
        .expect("lassign resolves");
    let stamp = CodegenStamp::Codegen(call.codegen_hook.expect("lassign's own hook"));
    assert_eq!(call.stamp_identity(registry.facts(), stamp), "lassign");
}

/// A stamp in a window is a stamp: a spec carries it, lists it once however
/// many windows or fields hold it, and a rule that reads the list sees it.
#[test]
fn a_windowed_stamp_is_carried_and_listed_once() {
    use tcl_registry::lifecycle::Lifecycle;
    use tcl_registry::semantic_operation::SemanticOperationId;
    use tcl_registry::stamp_window::StampWindow;

    const LASSIGN: &[StampWindow<CodegenHookId>] = &[
        StampWindow {
            lifecycle: Lifecycle::UNSPECIFIED.retired_from("9.0"),
            value: CodegenHookId::Lassign,
        },
        StampWindow {
            lifecycle: Lifecycle::introduced_in("9.0"),
            value: CodegenHookId::Lassign,
        },
    ];
    const LENGTH: &[StampWindow<SemanticOperationId>] = &[StampWindow {
        lifecycle: Lifecycle::introduced_in("9.0"),
        value: SemanticOperationId::Intrinsic(IntrinsicId::StringLength),
    }];
    super::install_surfaces();
    let stamp = CodegenStamp::Codegen(CodegenHookId::Lassign);
    let length = CodegenStamp::Intrinsic(IntrinsicId::StringLength);

    let windowed_only = CommandSpec {
        name: "vendor::unpack",
        codegen_hook_windows: LASSIGN,
        semantic_operation_windows: LENGTH,
        ..CommandSpec::DEFAULT
    };
    assert!(windowed_only.carries_codegen_stamp_at(StampSite::Command, stamp));
    assert!(windowed_only.carries_codegen_stamp_at(StampSite::Command, length));
    assert_eq!(
        windowed_only.codegen_stamps(),
        [(StampSite::Command, stamp), (StampSite::Command, length)],
        "two windows holding one hook are one stamp"
    );

    let beside = CommandSpec {
        codegen_hook: Some(CodegenHookId::Lassign),
        ..windowed_only
    };
    assert_eq!(
        beside.codegen_stamps(),
        [(StampSite::Command, stamp), (StampSite::Command, length)],
        "and so is the plain field beside them"
    );

    let sub = SubCommand {
        name: "length",
        semantic_operation_windows: LENGTH,
        ..SubCommand::DEFAULT
    };
    let ensemble = CommandSpec {
        name: "vendor::str",
        subcommands: Box::leak(Box::new([sub])),
        ..CommandSpec::DEFAULT
    };
    assert!(ensemble.carries_codegen_stamp_at(StampSite::Subcommand("length"), length));
    assert!(!ensemble.carries_codegen_stamp_at(StampSite::Command, length));
    assert_eq!(
        ensemble.codegen_stamps(),
        [(StampSite::Subcommand("length"), length)]
    );
}

/// A call that took its hook from a window records the `alias_of` target's
/// identity where the target carries the same stamp, as a plain one does.
#[test]
fn a_windowed_stamp_records_the_target_s_identity_where_it_is_the_target_s_own() {
    use tcl_dialect::model::{Family, SurfaceQuery};
    use tcl_registry::lifecycle::Lifecycle;
    use tcl_registry::stamp_window::StampWindow;

    const FROM_9: &[StampWindow<CodegenHookId>] = &[StampWindow {
        lifecycle: Lifecycle::introduced_in("9.0"),
        value: CodegenHookId::Lassign,
    }];
    super::install_surfaces();
    let registry = registry_with(CommandSpec {
        name: "vendor::unpack",
        alias_of: Some("lassign"),
        codegen_hook_windows: FROM_9,
        ..CommandSpec::DEFAULT
    });
    let stamp = CodegenStamp::Codegen(CodegenHookId::Lassign);
    let at_9 = registry
        .resolve_call(
            "vendor::unpack",
            &["$l", "a"],
            Some(SurfaceQuery::core(Family::Tcl, "9.0")),
        )
        .expect("the pack command resolves");
    assert_eq!(at_9.codegen_hook, Some(CodegenHookId::Lassign));
    assert_eq!(at_9.stamp_site(stamp), StampSite::Command);
    assert_eq!(at_9.stamp_identity(registry.facts(), stamp), "lassign");
    let at_8 = registry
        .resolve_call(
            "vendor::unpack",
            &["$l", "a"],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .expect("the pack command resolves");
    assert_eq!(at_8.codegen_hook, None, "no window covers 8.6");
}

/// Sites are matched by name: `string length`'s intrinsic is carried at
/// `Subcommand("length")` and nowhere else.
#[test]
fn a_subcommand_stamp_is_carried_at_its_own_site() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    let string = registry.get("string").expect("string ships");
    let length = CodegenStamp::Intrinsic(IntrinsicId::StringLength);
    assert!(string.carries_codegen_stamp_at(StampSite::Subcommand("length"), length));
    assert!(!string.carries_codegen_stamp_at(StampSite::Subcommand("range"), length));
    assert!(!string.carries_codegen_stamp_at(StampSite::Command, length));
    assert!(
        string
            .codegen_stamps()
            .contains(&(StampSite::Subcommand("length"), length))
    );
    assert_eq!(
        length.spelling(),
        "semantic_operation {Intrinsic StringLength}"
    );
}
