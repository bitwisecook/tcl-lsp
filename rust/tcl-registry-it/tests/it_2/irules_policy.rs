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

use tcl_dialect::model::{Family, SurfaceQuery, surface_admits};
use tcl_registry::irules_policy::{
    IrulesDisabledClass, compiler_refused_commands, interpreter_absent_commands,
    irules_disabled_class, rule_loader_refuses,
};

/// The two measured classes cover the complete disabled-command list.
#[test]
fn the_split_is_sixteen_plus_fifteen_and_disjoint() {
    crate::install_surfaces();
    assert_eq!(interpreter_absent_commands().len(), 16);
    assert_eq!(compiler_refused_commands().len(), 15);
    for absent in interpreter_absent_commands() {
        assert!(
            !compiler_refused_commands().contains(absent),
            "{absent} cannot be in both classes"
        );
    }
    // The §5 disabled list, verbatim.
    let disabled = [
        "auto_execok",
        "auto_import",
        "auto_load",
        "auto_qualify",
        "cd",
        "eof",
        "exec",
        "exit",
        "fblocked",
        "fconfigure",
        "fcopy",
        "file",
        "flush",
        "gets",
        "glob",
        "interp",
        "load",
        "namespace",
        "open",
        "package",
        "pid",
        "pwd",
        "rename",
        "seek",
        "socket",
        "source",
        "tell",
        "time",
        "unknown",
        "update",
        "vwait",
    ];
    assert_eq!(disabled.len(), 31);
    for command in disabled {
        assert!(
            irules_disabled_class(command).is_some(),
            "{command} must classify"
        );
    }
    assert_eq!(irules_disabled_class("set"), None);
    assert_eq!(irules_disabled_class("HTTP::uri"), None);
    assert_eq!(
        irules_disabled_class("exec"),
        Some(IrulesDisabledClass::InterpreterAbsent)
    );
    assert_eq!(
        irules_disabled_class("rename"),
        Some(IrulesDisabledClass::CompilerRefused)
    );
    assert!(IrulesDisabledClass::InterpreterAbsent.is_language_fact());
    assert!(!IrulesDisabledClass::CompilerRefused.is_language_fact());
}

#[test]
fn explicit_runtime_phase_admits_only_the_measured_native_table() {
    use tcl_dialect::model::InvocationRealm;
    crate::install_surfaces();
    let context = tcl_registry::model::semantic::SemanticContext::for_environment("f5-irules");
    let registry = context.commands();
    let loader = context.context().authoring_query();
    let runtime = loader.with_realm(InvocationRealm::InterpreterRuntime);
    for &command in compiler_refused_commands() {
        assert!(
            registry.get_for_surface(command, Some(loader)).is_none(),
            "{command}: loader"
        );
        assert!(
            registry.get_for_surface(command, Some(runtime)).is_some(),
            "{command}: runtime"
        );
        assert!(
            context
                .context()
                .resolve_spec_in_realm(
                    registry.facts(),
                    command,
                    InvocationRealm::InterpreterRuntime,
                )
                .is_some(),
            "{command}: contextual runtime"
        );
        assert!(rule_loader_refuses(command, InvocationRealm::RuleLoader));
        assert!(!rule_loader_refuses(
            command,
            InvocationRealm::InterpreterRuntime
        ));
    }
    for command in interpreter_absent_commands()
        .iter()
        .copied()
        .chain(["lassign", "const"])
    {
        assert!(
            registry.get_for_surface(command, Some(runtime)).is_none(),
            "{command}: no ancestor donation"
        );
        assert!(
            context
                .context()
                .resolve_spec_in_realm(
                    registry.facts(),
                    command,
                    InvocationRealm::InterpreterRuntime,
                )
                .is_none(),
            "{command}: contextual absence"
        );
    }
    for command in ["set", "HTTP::uri"] {
        assert!(
            registry.get_for_surface(command, Some(loader)).is_some(),
            "{command}: positive loader {loader:?}, rows {:?}",
            registry
                .specs(command)
                .iter()
                .map(|spec| (spec.name, spec.surface, spec.supports_dialect(Some(loader))))
                .collect::<Vec<_>>()
        );
        assert!(
            registry.get_for_surface(command, Some(runtime)).is_some(),
            "{command}: positive runtime"
        );
    }
    let dialect =
        tcl_native_model::InvocationDialect::of_profile(context.commands().profile().unwrap());
    let loader_table = registry.effective_semantics_for_dialect(dialect);
    let runtime_table = registry
        .effective_semantics_for_dialect_in_realm(dialect, InvocationRealm::InterpreterRuntime);
    for &command in compiler_refused_commands() {
        let name = tcl_syntax::naming::normalise_qualified_name(command);
        assert!(
            !loader_table.binding_names().contains(&name),
            "{command}: source table"
        );
        assert!(
            runtime_table.binding_names().contains(&name),
            "{command}: physical table"
        );
    }
    assert_eq!(runtime.with_realm(InvocationRealm::RuleLoader), loader);
}

/// Every classified command exists in the compiled universe as a Tcl spec
/// that does NOT carry an iRules row — the two lists refine the spec-level
/// exclusion, they never contradict it.

#[test]
fn the_classes_refine_the_spec_level_exclusion() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for command in interpreter_absent_commands()
        .iter()
        .chain(compiler_refused_commands())
    {
        let specs = registry.specs(command);
        assert!(!specs.is_empty(), "{command} must have a spec");
        for spec in specs {
            let gate = spec.surface.expect("stock builtins carry a gate");
            assert!(
                !surface_admits(gate, Some(&SurfaceQuery::any_release(Family::F5Irules))),
                "{command} must not carry the IRULES bit"
            );
        }
    }
}

/// Every evaluator a pack may name is one the registry runs for that id,
/// and every other catalogued id has none a pack can bind.
#[test]
fn a_pack_binds_exactly_the_evaluators_it_may_name() {
    use tcl_registry::value_transfer::{EvalRoute, NativeEvalId, pack_direct_evaluator};
    const PACK_DIRECT_EVALUATORS: &[NativeEvalId] = &[
        NativeEvalId::ListOfArgs,
        NativeEvalId::ListLength,
        NativeEvalId::ListSplit,
        NativeEvalId::FormatTemplate,
        NativeEvalId::BinaryFormat,
        NativeEvalId::Base32Encode,
        NativeEvalId::Base32Decode,
        NativeEvalId::Base32HexEncode,
        NativeEvalId::Base32HexDecode,
        NativeEvalId::Base64Encode,
        NativeEvalId::Base64Decode,
        NativeEvalId::Crc32Checksum,
        NativeEvalId::Md5Digest,
        NativeEvalId::Sha1Digest,
        NativeEvalId::Sha256Digest,
        NativeEvalId::Sha384Digest,
        NativeEvalId::Sha512Digest,
        NativeEvalId::FindString,
        NativeEvalId::StringField,
        NativeEvalId::Substring,
        NativeEvalId::DomainLabels,
        NativeEvalId::UriBasename,
        NativeEvalId::UriPath,
        NativeEvalId::UriQuery,
        NativeEvalId::UriHost,
        NativeEvalId::UriPort,
        NativeEvalId::UriProtocol,
        NativeEvalId::UriDecode,
        NativeEvalId::UriEncode,
        NativeEvalId::UriCompare,
        NativeEvalId::IpAddrEquals,
    ];
    crate::install_surfaces();
    for &id in NativeEvalId::ALL {
        let bound = pack_direct_evaluator(id);
        assert_eq!(
            bound.is_some(),
            PACK_DIRECT_EVALUATORS.contains(&id),
            "{id:?}"
        );
        if let Some(evaluator) = bound {
            assert_eq!(evaluator.route(), EvalRoute::Direct { id }, "{id:?}");
        }
    }
}

#[test]
fn excluded_command_metadata_uses_related_providers_and_actual_realm() {
    use tcl_dialect::model::InvocationRealm;
    use tcl_registry::model::CommandSourceUnavailabilityKind;
    crate::install_surfaces();
    // naming.diagnostic.original-command-source-unavailability
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-source-unavailability.md
    let old = tcl_registry::model::ingress::static_context_for("tcl8.4");
    let new = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let loader = InvocationRealm::RuleLoader;
    assert_eq!(
        old.command_source_unavailability("dict", loader)
            .unwrap()
            .kind(),
        CommandSourceUnavailabilityKind::Unavailable
    );
    assert!(new.command_source_unavailability("dict", loader).is_none());
    assert!(
        old.command_source_unavailability("no_registered_command", loader)
            .is_none()
    );
    let jim = tcl_registry::model::ingress::static_context_for("jim");
    // Inherited source metadata is fail-open without a loaded roster.
    // Its absence cannot be inferred from the separate Native command set.
    let native = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    let actual = jim.commands().effective_semantics_for_dialect(native);
    assert!(
        actual.binding_names().contains("::alias"),
        "the audited Native Jim roster is nonempty"
    );
    assert!(!actual.binding_names().contains("::coroutine"));
    let unmeasured = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    );
    assert!(
        jim.commands()
            .effective_semantics_for_dialect(unmeasured)
            .binding_names()
            .is_empty()
    );
    assert!(
        jim.command_source_unavailability("system", loader)
            .is_none()
    );
    let irules = tcl_registry::model::ingress::static_context_for("f5-irules");
    assert_eq!(
        irules
            .command_source_unavailability("rename", loader)
            .unwrap()
            .kind(),
        CommandSourceUnavailabilityKind::RuleLoaderRefused
    );
    assert!(
        irules
            .command_source_unavailability("rename", InvocationRealm::InterpreterRuntime)
            .is_none()
    );
}
