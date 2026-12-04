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

//! The loader's stamp rejection rule against the shipped registry: a codegen
//! stamp survives only as the target's own, from a tier and a package distance
//! that may carry one, and a refusal drops the stamp and nothing else.

use tcl_dialect::model::Provenance;
use tcl_registry::RuntimeBacking;
use tcl_registry::forms::CommandForm;
use tcl_registry::hooks::CodegenHookId;
use tcl_registry::intrinsic::IntrinsicId;
use tcl_registry::model::capability::DependencyTier;
use tcl_registry::semantic_operation::SemanticOperationId;
use tcl_registry::spec::{CommandSpec, SubCommand};
use tcl_registry::stamp_window::StampWindow;
use tcl_spectcl::loader::PackCommand;
use tcl_spectcl::stamps::{
    CodegenStamp, RefusalReason, StampRefusal, StampSite, admit_codegen_stamps, carries_stamp,
    shipped, stamp_refusals, stamps_admitted,
};

fn command(spec: CommandSpec) -> PackCommand {
    PackCommand {
        spec: Box::leak(Box::new(spec)),
        overrides_shipped: false,
        hooks: Vec::new(),
        clause_grammar: None,
        degraded: false,
        line: 3,
        row: None,
        file: std::path::PathBuf::new(),
        content_hash: 0,
        dependency_tier: None,
        reference_text: None,
    }
}

/// A command a package ships, at `tier`: `lassign`'s own stamp, `alias_of
/// lassign`, and a shipped-builtin backing.
fn shipped_by(tier: Option<DependencyTier>) -> PackCommand {
    let mut command = command(CommandSpec {
        name: "vendor::unpack",
        alias_of: Some("lassign"),
        runtime_backing: RuntimeBacking::shipped("lassign"),
        codegen_hook: Some(CodegenHookId::Lassign),
        ..CommandSpec::DEFAULT
    });
    command.dependency_tier = tier;
    command
}

/// A form stamp is checked against the target's form of the same name,
/// and an `alias_of` naming nothing shipped is its own refusal.
#[test]
fn a_form_stamp_and_an_unknown_target() {
    crate::install_surfaces();
    let form = CommandForm {
        name: "pair",
        codegen_hook: Some(CodegenHookId::Lassign),
        ..CommandForm::DEFAULT
    };
    let mut unknown = command(CommandSpec {
        name: "vendor::unpack",
        alias_of: Some("vendor::no_such_builtin"),
        command_forms: Box::leak(Box::new([form])),
        ..CommandSpec::DEFAULT
    });
    let refusals = admit_codegen_stamps(&mut unknown, Provenance::BundledPack, shipped());
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].site, StampSite::Form("pair"));
    assert_eq!(
        refusals[0].reason,
        RefusalReason::UnknownTarget("vendor::no_such_builtin")
    );
    assert!(
        refusals[0]
            .message()
            .starts_with("`codegen_hook Lassign` refused for `vendor::unpack` (form `pair`): "),
        "{}",
        refusals[0].message()
    );
    assert_eq!(unknown.spec.command_forms[0].codegen_hook, None);
    assert!(!carries_stamp(unknown.spec));
}

/// The stripped spec is leaked once per original and drop set, so a
/// reload of an unchanged pack reuses it.
#[test]
fn a_repeated_refusal_reuses_its_stripped_spec() {
    crate::install_surfaces();
    let original: &'static CommandSpec = Box::leak(Box::new(CommandSpec {
        name: "vendor::unpack",
        codegen_hook: Some(CodegenHookId::Lassign),
        ..CommandSpec::DEFAULT
    }));
    let strip = || {
        let mut loaded = command(CommandSpec::DEFAULT);
        loaded.spec = original;
        admit_codegen_stamps(&mut loaded, Provenance::WorkspaceTrusted, shipped());
        loaded.spec
    };
    let first = strip();
    assert!(!std::ptr::eq(first, original));
    assert!(
        std::ptr::eq(first, strip()),
        "the second reload leaks nothing"
    );
    assert_eq!(first.codegen_hook, None);
}

/// A stamp survives only by passing both gates, and when both refuse the
/// provenance is the reason named: it is the one the author can read off
/// where the pack sits.
#[test]
fn a_stamp_must_pass_both_gates() {
    crate::install_surfaces();
    let root = Some(DependencyTier::Root);
    let direct = Some(DependencyTier::Direct);
    for (provenance, tier, admitted) in [
        (Provenance::BundledPack, None, true),
        (Provenance::BundledPack, root, true),
        (Provenance::BundledPack, direct, false),
        (Provenance::WorkspaceTrusted, None, false),
        (Provenance::WorkspaceTrusted, root, false),
        (Provenance::WorkspaceTrusted, direct, false),
    ] {
        assert_eq!(
            stamps_admitted(provenance, tier),
            admitted,
            "{provenance:?} in {tier:?}"
        );
    }
    let spec = shipped_by(direct).spec;
    let refusals = stamp_refusals(spec, Provenance::WorkspaceTrusted, direct, shipped());
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].reason, RefusalReason::TierGate);
}

/// A pack `string` whose `length` subcommand carries the shipped
/// `string length`'s own intrinsic: admitted from a bundled pack only
/// through `alias_of string`, and the refusal names the subcommand site.
#[test]
fn a_subcommand_stamp_is_the_same_named_subcommand_s_own() {
    crate::install_surfaces();
    let length = SubCommand {
        name: "length",
        semantic_operation: Some(SemanticOperationId::Intrinsic(IntrinsicId::StringLength)),
        ..SubCommand::DEFAULT
    };
    let spec = |alias_of| CommandSpec {
        name: "vendor::str",
        alias_of,
        subcommands: Box::leak(Box::new([length.clone()])),
        ..CommandSpec::DEFAULT
    };

    let mut admitted = command(spec(Some("string")));
    let before = admitted.spec;
    assert_eq!(
        admit_codegen_stamps(&mut admitted, Provenance::BundledPack, shipped()),
        [] as [StampRefusal; 0]
    );
    assert!(
        std::ptr::eq(admitted.spec, before),
        "an admitted stamp keeps its spec"
    );

    let mut refused = command(spec(None));
    let refusals = admit_codegen_stamps(&mut refused, Provenance::BundledPack, shipped());
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].site, StampSite::Subcommand("length"));
    assert_eq!(refusals[0].target, Some("string"));
    assert_eq!(
        refusals[0].message(),
        "`semantic_operation {Intrinsic StringLength}` refused for `vendor::str length`: a \
         codegen-axis stamp must be a shipped builtin's own, and the command declares no \
         `alias_of`; the stamp would have to sit on `alias_of string`"
    );
    assert_eq!(refused.spec.subcommands[0].semantic_operation, None);
    assert_eq!(
        refused.spec.subcommands[0].name, "length",
        "only the stamp goes"
    );
}

/// A stamp in a window is held to the same two gates and the same target
/// rule as the plain one, and a refusal drops it from the windows — and
/// leaves every other stamp and window where it was.
#[test]
fn a_windowed_stamp_is_refused_and_dropped_as_the_plain_one_is() {
    use tcl_registry::lifecycle::Lifecycle;
    const FROM_9: &[StampWindow<CodegenHookId>] = &[StampWindow {
        lifecycle: Lifecycle::introduced_in("9.0"),
        value: CodegenHookId::Lassign,
    }];
    const LLENGTH_FROM_9: &[StampWindow<CodegenHookId>] = &[StampWindow {
        lifecycle: Lifecycle::introduced_in("9.0"),
        value: CodegenHookId::Llength,
    }];
    crate::install_surfaces();

    let windowed = |alias_of, plain| CommandSpec {
        name: "vendor::unpack",
        alias_of,
        codegen_hook: plain,
        codegen_hook_windows: FROM_9,
        ..CommandSpec::DEFAULT
    };

    // `lassign`'s own stamp, in a window, from a bundled pack.
    let mut kept = command(windowed(Some("lassign"), None));
    let before = kept.spec;
    assert_eq!(
        admit_codegen_stamps(&mut kept, Provenance::BundledPack, shipped()),
        [] as [StampRefusal; 0]
    );
    assert!(
        std::ptr::eq(kept.spec, before),
        "an admitted stamp keeps its spec"
    );

    // The same from the workspace tier: refused, and the window goes with
    // the plain stamp beside it.
    let mut tiered = command(windowed(Some("lassign"), Some(CodegenHookId::Llength)));
    let refusals = admit_codegen_stamps(&mut tiered, Provenance::WorkspaceTrusted, shipped());
    assert_eq!(refusals.len(), 2);
    assert!(
        refusals
            .iter()
            .all(|refusal| refusal.reason == RefusalReason::TierGate)
    );
    assert_eq!(tiered.spec.codegen_hook, None);
    assert_eq!(tiered.spec.codegen_hook_windows, []);
    assert!(!carries_stamp(tiered.spec));

    // A bundled pack's plain stamp that is not its target's own goes, and
    // the window that is stays.
    let mut partly = command(windowed(Some("lassign"), Some(CodegenHookId::Llength)));
    let refusals = admit_codegen_stamps(&mut partly, Provenance::BundledPack, shipped());
    assert_eq!(refusals.len(), 1);
    assert_eq!(
        refusals[0].stamp,
        CodegenStamp::Codegen(CodegenHookId::Llength)
    );
    assert_eq!(
        refusals[0].reason,
        RefusalReason::NotTheTargetsOwn("lassign")
    );
    assert_eq!(partly.spec.codegen_hook, None);
    assert_eq!(partly.spec.codegen_hook_windows, FROM_9);

    // Refusing a window's stamp leaves a different plain stamp alone.
    let mut mixed = command(CommandSpec {
        name: "vendor::unpack",
        alias_of: Some("lassign"),
        codegen_hook: Some(CodegenHookId::Lassign),
        codegen_hook_windows: LLENGTH_FROM_9,
        ..CommandSpec::DEFAULT
    });
    let refusals = admit_codegen_stamps(&mut mixed, Provenance::BundledPack, shipped());
    assert_eq!(refusals.len(), 1);
    assert_eq!(
        refusals[0].stamp,
        CodegenStamp::Codegen(CodegenHookId::Llength)
    );
    assert_eq!(
        mixed.spec.codegen_hook,
        Some(CodegenHookId::Lassign),
        "the plain stamp is the target's own and stays"
    );
    assert_eq!(mixed.spec.codegen_hook_windows, []);

    // A windowed stamp is not the target's own where the target is not the
    // builtin that carries it.
    let mut foreign = command(windowed(Some("lsort"), None));
    let refusals = admit_codegen_stamps(&mut foreign, Provenance::BundledPack, shipped());
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].reason, RefusalReason::NotTheTargetsOwn("lsort"));
    assert_eq!(foreign.spec.codegen_hook_windows, []);

    // And none at all without an `alias_of`.
    let mut bare = command(windowed(None, None));
    let refusals = admit_codegen_stamps(&mut bare, Provenance::BundledPack, shipped());
    assert_eq!(refusals[0].reason, RefusalReason::NoAliasOf);
    assert_eq!(bare.spec.codegen_hook_windows, []);
}

/// A subcommand's windows are the same stamps at the subcommand's site.
#[test]
fn a_windowed_subcommand_stamp_is_dropped_at_its_own_site_only() {
    use tcl_registry::lifecycle::Lifecycle;
    const LENGTH_FROM_9: &[StampWindow<SemanticOperationId>] = &[StampWindow {
        lifecycle: Lifecycle::introduced_in("9.0"),
        value: SemanticOperationId::Intrinsic(IntrinsicId::StringLength),
    }];
    crate::install_surfaces();

    let length = SubCommand {
        name: "length",
        semantic_operation_windows: LENGTH_FROM_9,
        ..SubCommand::DEFAULT
    };
    let other = SubCommand {
        name: "range",
        semantic_operation_windows: LENGTH_FROM_9,
        ..SubCommand::DEFAULT
    };
    let mut refused = command(CommandSpec {
        name: "vendor::str",
        alias_of: None,
        subcommands: Box::leak(Box::new([length, other])),
        ..CommandSpec::DEFAULT
    });
    let refusals = admit_codegen_stamps(&mut refused, Provenance::BundledPack, shipped());
    assert_eq!(refusals.len(), 2);
    assert!(
        refused
            .spec
            .subcommands
            .iter()
            .all(|sub| sub.semantic_operation_windows.is_empty())
    );
    assert_eq!(
        refused
            .spec
            .subcommands
            .iter()
            .map(|sub| sub.name)
            .collect::<Vec<_>>(),
        ["length", "range"],
        "only the stamps go"
    );

    let mut admitted = command(CommandSpec {
        name: "vendor::str",
        alias_of: Some("string"),
        subcommands: Box::leak(Box::new([SubCommand {
            name: "length",
            semantic_operation_windows: LENGTH_FROM_9,
            ..SubCommand::DEFAULT
        }])),
        ..CommandSpec::DEFAULT
    });
    assert_eq!(
        admit_codegen_stamps(&mut admitted, Provenance::BundledPack, shipped()),
        [] as [StampRefusal; 0]
    );
    assert_eq!(
        admitted.spec.subcommands[0].semantic_operation_windows,
        LENGTH_FROM_9
    );
}

/// The capability gate refuses what the provenance gate admits: a bundled
/// pack's stamp, on the right `alias_of` target, still cannot come from a
/// package too far from the root. The workspace's own package and a pack
/// no package ships are not narrowed, and the notice names the tier.
#[test]
fn the_capability_gate_refuses_a_stamp_the_provenance_gate_admits() {
    crate::install_surfaces();
    for (tier, label) in [
        (DependencyTier::Direct, "a direct dependency's"),
        (DependencyTier::Transitive, "a transitive dependency's"),
        (DependencyTier::Development, "a development dependency's"),
    ] {
        let mut command = shipped_by(Some(tier));
        let refusals = admit_codegen_stamps(&mut command, Provenance::BundledPack, shipped());
        assert_eq!(refusals.len(), 1, "{tier:?}");
        assert_eq!(refusals[0].reason, RefusalReason::Capability(tier));
        assert_eq!(
            refusals[0].message(),
            format!(
                "`codegen_hook Lassign` refused for `vendor::unpack`: {label} pack may not \
                 name a codegen catalogue member; only the workspace's own package may"
            )
        );
        assert_eq!(command.spec.codegen_hook, None, "{tier:?}: the stamp goes");
        assert_eq!(
            command.spec.alias_of,
            Some("lassign"),
            "{tier:?}: and only the stamp"
        );
    }
    for tier in [None, Some(DependencyTier::Root)] {
        let mut command = shipped_by(tier);
        assert!(
            admit_codegen_stamps(&mut command, Provenance::BundledPack, shipped()).is_empty(),
            "{tier:?}"
        );
        assert_eq!(command.spec.codegen_hook, Some(CodegenHookId::Lassign));
    }
}
