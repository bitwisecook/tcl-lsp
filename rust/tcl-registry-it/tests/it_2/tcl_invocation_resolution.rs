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

//! Invocation resolution over the installed Tcl surface.

use tcl_dialect::model::{Family, SurfaceQuery};
use tcl_registry::{
    ArgRole, Arity, InvocationArguments, InvocationWords, SubcommandResolution,
    hooks::LoweringHookId, registry::CommandRegistry,
};

#[test]
fn expanded_argument_does_not_match_an_arity_form() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let arguments = [tcl_registry::InvocationWord::Expanded];
    let resolved = reg
        .resolve_structured_invocation(
            InvocationWords::structured(tcl_registry::InvocationWord::Literal("incr"), &arguments),
            None,
        )
        .resolved()
        .expect("a literal command head is registry-known");

    assert!(resolved.form.is_none());
    assert_eq!(
        resolved.semantics.operation,
        tcl_registry::SemanticOperationId::StructuredLowering(LoweringHookId::Incr),
        "the command-level common operation remains visible without claiming a form"
    );
}

#[test]
fn literal_adapter_matches_the_structured_literal_view() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let arguments = ["counter"];
    let adapter = reg
        .resolve_invocation("incr", &arguments, None)
        .expect("literal adapter resolves");
    let structured = reg
        .resolve_structured_invocation(InvocationWords::literals("incr", &arguments), None)
        .resolved()
        .expect("structured literal input resolves");

    assert_eq!(adapter.canonical_command, structured.canonical_command);
    assert_eq!(adapter.subcommand, structured.subcommand);
    assert_eq!(
        adapter.form.map(|form| form.name),
        structured.form.map(|form| form.name)
    );
    assert_eq!(adapter.semantics.operation, structured.semantics.operation);
}

#[test]
fn resolve_call_picks_arity_matched_command_form_for_incr() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    // `incr counter` — arity 1 → matches the implicit form.
    let r1 = reg.resolve_call("incr", &["counter"], None).unwrap();
    let f1 = r1.form.expect("incr should match a CommandForm");
    assert_eq!(f1.name, "implicit");
    assert_eq!(f1.arity, tcl_registry::arity::Arity::exact(1));

    // `incr counter 5` — arity 2 → matches the explicit form.
    let r2 = reg.resolve_call("incr", &["counter", "5"], None).unwrap();
    let f2 = r2.form.expect("incr counter 5 should match a CommandForm");
    assert_eq!(f2.name, "explicit");
    assert_eq!(f2.arity, tcl_registry::arity::Arity::exact(2));
}

#[test]
fn resolve_call_picks_arity_matched_command_form_for_lset() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    // `lset lst value` — arity 2 → replace form.
    let replace = reg
        .resolve_call(
            "lset",
            &["lst", "value"],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .unwrap();
    assert_eq!(replace.form.unwrap().name, "replace");

    // `lset lst 0 value` — arity 3 → single_index form.
    let single = reg
        .resolve_call(
            "lset",
            &["lst", "0", "value"],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .unwrap();
    assert_eq!(single.form.unwrap().name, "single_index");

    // `lset lst 0 1 2 value` — arity 5 → flat_path form.
    let flat = reg
        .resolve_call(
            "lset",
            &["lst", "0", "1", "2", "value"],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .unwrap();
    assert_eq!(flat.form.unwrap().name, "flat_path");
}

#[test]
fn resolve_call_subcommand() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let resolved = reg
        .resolve_call(
            "dict",
            &["create", "k", "v"],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .unwrap();
    assert_eq!(resolved.spec.name, "dict");
    let sub = resolved.sub.expect("dict create resolves to a subcommand");
    assert_eq!(sub.name, "create");
}

#[test]
fn resolve_call_top_level_command() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let resolved = reg.resolve_call("set", &["x", "1"], None).unwrap();
    assert_eq!(resolved.spec.name, "set");
    assert!(resolved.sub.is_none());
}

#[test]
fn resolve_invocation_applies_registry_unique_prefix_subcommand_resolution() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let args = ["le", "hello"];
    let resolved = reg
        .resolve_invocation(
            "string",
            &args,
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .expect("string is registry-known");

    let sub = resolved
        .subcommand
        .resolved()
        .expect("string le is a valid unique prefix");
    assert_eq!(sub.spelling, "le");
    assert_eq!(sub.canonical_name, "length");
    assert_eq!(
        resolved.subcommand.kind(),
        Some(tcl_registry::SubcommandResolutionKind::UniquePrefix)
    );
    assert_eq!(
        resolved.semantics.return_type,
        Some(tcl_registry::types::TclType::Int)
    );
}

#[test]
fn resolve_invocation_identifies_channel_write_without_selecting_a_backend() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let args = ["hello"];
    let resolved = reg
        .resolve_invocation("puts", &args, Some(SurfaceQuery::core(Family::Tcl, "8.6")))
        .expect("puts resolves");

    assert_eq!(
        resolved.semantics.operation,
        tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::ChannelWrite)
    );
    assert_eq!(
        reg.command_names_for_semantic_operation(tcl_registry::SemanticOperationId::Intrinsic(
            tcl_registry::IntrinsicId::ChannelWrite,
        ))
        .collect::<Vec<_>>(),
        vec!["puts"]
    );
}

#[test]
fn resolve_invocation_preserves_an_ambiguous_subcommand_outcome() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let args = ["t", "hello"];
    let resolved = reg
        .resolve_invocation(
            "string",
            &args,
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .expect("the command head remains known");

    assert!(matches!(
        resolved.subcommand,
        SubcommandResolution::Ambiguous { spelling: "t" }
    ));
    assert_eq!(
        resolved.subcommand.kind(),
        Some(tcl_registry::SubcommandResolutionKind::Ambiguous)
    );
    assert!(resolved.form.is_none());
}

#[test]
fn resolve_invocation_preserves_an_unknown_subcommand_outcome() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let args = ["does-not-exist"];
    let resolved = reg
        .resolve_invocation(
            "string",
            &args,
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .expect("the command head remains known");

    assert!(matches!(
        resolved.subcommand,
        SubcommandResolution::Unknown {
            spelling: "does-not-exist"
        }
    ));
    assert_eq!(
        resolved.subcommand.kind(),
        Some(tcl_registry::SubcommandResolutionKind::Unknown)
    );
}

#[test]
fn resolve_invocation_projects_forms_without_backend_hooks() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let args = ["counter"];
    let resolved = reg
        .resolve_invocation("incr", &args, None)
        .expect("incr is registry-known");

    let form = resolved.form.expect("implicit incr form");
    assert_eq!(form.name, "implicit");
    assert_eq!(form.arity, Arity::exact(1));
    assert_eq!(form.arg_roles, &[(0, ArgRole::VarWrite)]);
    assert_eq!(resolved.semantics.arg_roles, form.arg_roles);
    assert_eq!(
        resolved.semantics.return_type,
        Some(tcl_registry::types::TclType::Int)
    );
    assert_eq!(
        resolved.semantics.lowering_hook,
        Some(LoweringHookId::Incr),
        "the common lowering descriptor survives the target-neutral projection"
    );
    assert_eq!(
        resolved.semantics.operation,
        tcl_registry::SemanticOperationId::StructuredLowering(LoweringHookId::Incr)
    );
}

#[test]
fn resolve_invocation_retains_words_and_canonicalises_the_registry_name() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let args = ["create", "key", "value"];
    let resolved = reg
        .resolve_invocation(
            "::dict",
            &args,
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .expect("global dict spelling resolves through the registry");

    assert_eq!(resolved.words.head_literal(), Some("::dict"));
    assert_eq!(
        resolved.words.arguments(),
        InvocationArguments::literals(&args)
    );
    assert_eq!(resolved.canonical_command, "dict");
    let sub = resolved
        .subcommand
        .resolved()
        .expect("dict create subcommand");
    assert_eq!(sub.spelling, "create");
    assert_eq!(sub.canonical_name, "create");
    assert_eq!(
        resolved.subcommand.kind(),
        Some(tcl_registry::SubcommandResolutionKind::Exact)
    );
    assert_eq!(resolved.semantics.argument_offset, 1);
}

#[test]
fn resolve_option_terminator_form_level_for_regexp() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let profile = reg
        .resolve_option_terminator("regexp", &[], None)
        .expect("regexp declares -- at the form level");
    assert_eq!(profile.scan_start, 0);
    assert!(profile.subcommand.is_none());
    // ``-start`` takes a value; ``-nocase`` does not.
    // ``-start`` takes a value; ``-nocase`` does not.  The
    // resolver returns the borrowed options slice; callers
    // filter via ``OptionSpec::takes_value``.
    assert!(
        profile
            .options
            .iter()
            .any(|o| o.name == "-start" && o.takes_value())
    );
    assert!(
        profile
            .options
            .iter()
            .any(|o| o.name == "-nocase" && !o.takes_value())
    );
}

#[test]
fn resolve_option_terminator_subcommand_scoped_for_file_delete() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let profile = reg
        .resolve_option_terminator("file", &["delete", "$path"], None)
        .expect("file delete declares -- at the subcommand level");
    assert_eq!(profile.scan_start, 1);
    assert_eq!(profile.subcommand, Some("delete"));
}

#[test]
fn resolved_call_and_resolved_invocation_share_selection() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let args = ["counter", "5"];
    let common = reg
        .resolve_invocation("incr", &args, None)
        .expect("incr resolves");
    let legacy = reg
        .resolve_call("incr", &args, None)
        .expect("legacy compatibility resolver remains available");

    assert_eq!(common.canonical_command, legacy.spec.name);
    assert_eq!(
        common.form.map(|form| form.name),
        legacy.form.map(|form| form.name)
    );
    assert_eq!(common.semantics.lowering_hook, legacy.lowering_hook);
    assert_eq!(common.semantics.arity, legacy.arity());
}

#[test]
fn structured_resolution_keeps_dynamic_subcommands_indeterminate() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let arguments = [
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Literal("text"),
    ];
    let resolved = reg
        .resolve_structured_invocation(
            InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("string"),
                &arguments,
            ),
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .resolved()
        .expect("a literal command head is registry-known");

    assert!(matches!(
        resolved.subcommand,
        SubcommandResolution::Indeterminate {
            word_kind: tcl_registry::InvocationWordKind::Dynamic
        }
    ));
    assert!(resolved.form.is_none());
    assert_eq!(
        resolved.semantics.operation,
        tcl_registry::SemanticOperationId::Invoke,
        "a dynamic subcommand cannot select specialised subcommand metadata"
    );
}

#[test]
fn resolve_call_dialect_filter_blocks_tcl84_dict() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    // dict is tcl8.5+; resolving against tcl8.4 must fail.
    assert!(
        reg.resolve_call(
            "dict",
            &["create"],
            Some(SurfaceQuery::core(Family::Tcl, "8.4"))
        )
        .is_none()
    );
}

#[test]
fn resolve_option_terminator_returns_none_for_command_without_terminator() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    // ``set`` does not declare a ``--`` terminator option.
    assert!(
        reg.resolve_option_terminator("set", &["x", "1"], None)
            .is_none()
    );
}

#[test]
fn resolve_option_terminator_subcommand_without_terminator_returns_none() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    // ``file mtime`` has no ``--`` terminator.
    let profile = reg.resolve_option_terminator("file", &["mtime", "$p"], None);
    assert!(profile.is_none(), "got {profile:?}");
}
