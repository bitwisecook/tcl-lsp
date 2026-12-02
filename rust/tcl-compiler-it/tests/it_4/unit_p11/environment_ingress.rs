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

//! Moved from `tcl-compiler/src/environment_ingress.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use crate::unit_support::native_entry::RetainedNativeFixture;
use crate::unit_support::native_entry::captured_native_entry;
use crate::unit_support::native_entry::captured_native_entry_with_owner;
use std::sync::Arc;
use tcl_compiler::environment_ingress::*;
use tcl_registry::model::KeyedVersions;
use tcl_registry::model::ingress::resolve_environment;

#[test]
fn captured_entry_keeps_its_actual_interpreter_until_capture_retirement() {
    crate::install_surfaces();
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(name).unwrap();
        let capture = captured_native_entry(profile);
        let snapshot = capture.as_entry().clone();
        let environment = snapshot.compiler_pass_environment.as_ref().unwrap();
        assert!(environment.is_current_for(snapshot.interpreter), "{name}");
        drop(capture);
        assert!(!environment.is_current_for(snapshot.interpreter), "{name}");
    }
}

#[test]
fn returned_native_fixture_retires_its_value_before_the_actual_interpreter() {
    struct RetirementProbe {
        environment: tcl_runtime_api::native_compiler_pass::NativeCompilerPassEnvironment,
        interpreter: tcl_runtime_api::native_compilation::NativeInterpreterIdentity,
        current_during_retirement: std::rc::Rc<std::cell::Cell<bool>>,
    }
    impl Drop for RetirementProbe {
        fn drop(&mut self) {
            self.current_during_retirement
                .set(self.environment.is_current_for(self.interpreter));
        }
    }
    fn returned_fixture(
        current: std::rc::Rc<std::cell::Cell<bool>>,
    ) -> RetainedNativeFixture<RetirementProbe> {
        let capture = captured_native_entry(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
        let probe = RetirementProbe {
            environment: capture.compiler_pass_environment.as_ref().unwrap().clone(),
            interpreter: capture.interpreter,
            current_during_retirement: current,
        };
        capture.retain(probe)
    }
    crate::install_surfaces();
    let current = std::rc::Rc::new(std::cell::Cell::new(false));
    let fixture = returned_fixture(std::rc::Rc::clone(&current));
    let environment = fixture.environment.clone();
    let interpreter = fixture.interpreter;
    assert!(environment.is_current_for(interpreter));
    drop(fixture);
    assert!(current.get());
    assert!(!environment.is_current_for(interpreter));
}

#[test]
fn authoring_target_is_explicit_and_lexical_axes_are_independent() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let config = tcl_lexer::LexerConfig::for_dialect("jim");
    let default = authoring_invocation_dialect(registry.facts(), None, config);
    assert_eq!(default.tcl_version, Some(tcl_dialect::TclVersion::V9_0));
    assert_eq!(
        default.lexer_grammar.word_separators,
        config.word_separators
    );
    assert_eq!(default.numbers, tcl_dialect::NumberSyntax::Tcl90);
    let profile = tcl_dialect::DialectProfile::projected_from_point(
        "jim",
        &[],
        "Jim",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    let jim = authoring_invocation_dialect(registry.facts(), Some(&profile), config);
    assert_eq!(jim.tcl_version, None);
    assert_eq!(jim.family(), Some(tcl_dialect::model::Family::Jim));
    assert_eq!(jim.numbers, tcl_dialect::NumberSyntax::Jim080);
}

#[test]
fn canonical_authoring_profile_has_an_independent_native_execution_default() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let profile = resolve_environment("tcl").unit_profile();
    assert!(
        tcl_native_model::InvocationDialect::of_profile(profile)
            .tcl_version
            .is_none()
    );
    let config = tcl_lexer::LexerConfig::default();
    let default = authoring_invocation_dialect(registry.facts(), Some(profile), config);
    assert_eq!(default.tcl_version, Some(tcl_dialect::TclVersion::V9_0));

    let mut custom = profile.clone();
    custom.display_name = "Custom unversioned interpreter";
    let unknown = authoring_invocation_dialect(registry.facts(), Some(&custom), config);
    assert_eq!(unknown.tcl_version, None);
    assert_eq!(unknown.core_point, None);

    let explicit = resolve_environment("tcl8.6").unit_profile();
    let pinned = authoring_invocation_dialect(registry.facts(), Some(explicit), config);
    assert_eq!(pinned.tcl_version, Some(tcl_dialect::TclVersion::V8_6));
}

#[test]
fn explicit_source_options_do_not_inherit_the_convenience_target() {
    use tcl_compiler::command_binding::{SourceAnalysisOptions, SourceCommandBindings};
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let config = tcl_lexer::LexerConfig::default();
    let source = "set x 1";
    let default = SourceCommandBindings::analyse(source, config, registry.facts());
    let explicit = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        SourceAnalysisOptions::default(),
    );
    assert_eq!(
        default
            .invocation_at_source("set", 0)
            .variable_context
            .invocation_dialect
            .and_then(|d| d.tcl_version),
        Some(tcl_dialect::TclVersion::V9_0),
    );
    assert_eq!(
        explicit
            .invocation_at_source("set", 0)
            .variable_context
            .invocation_dialect,
        None
    );
}

#[test]
fn names_resolve_as_the_old_ingress_did() {
    crate::install_surfaces();
    // Catalogue names and aliases → their same-named profile.
    for (name, profile) in [
        ("tcl8.6", "tcl8.6"),
        ("f5-irules", "f5-irules"),
        ("irules", "f5-irules"),
        ("tcl-irule", "f5-irules"),
        ("f5-iapps", "f5-iapps"),
        ("xilinx-eda-tcl", "xilinx-eda-tcl"),
    ] {
        let environment = resolve_environment(name);
        assert_eq!(environment.definition.id.as_str(), profile, "{name}");
        assert_eq!(environment.analyser_profile().name, profile, "{name}");
        assert_eq!(environment.unit_profile().name, profile, "{name}");
        assert!(
            !environment.document_context().ambient_package("Tk"),
            "{name}"
        );
    }
    // Unknown names and the bare `tcl` land on the lenient
    // environment and the permissive fallback profile.
    for name in ["", "tcl", "no-such-dialect"] {
        let environment = resolve_environment(name);
        assert_eq!(environment.definition.id.as_str(), "tcl", "{name}");
        assert!(environment.analyser_profile().is_fallback(), "{name}");
        assert!(environment.unit_profile().is_fallback(), "{name}");
        assert!(
            !environment.document_context().ambient_package("Tk"),
            "{name}"
        );
    }
    // The `tk` ingress: permissive analyser profile — matching
    // `DialectProfile::by_name`, since `tk` is a package plus an
    // environment and never a catalogue dialect — typed additive unit
    // profile — matching `DialectProfile::resolve_known` — and the Tk
    // fact as a **placement**: the environment ships Tk ambient, which
    // is what a `wish` shell is.
    let tk = resolve_environment("tk");
    assert!(tk.document_context().ambient_package("Tk"));
    assert!(tk.analyser_profile().is_fallback());
    assert_eq!(tk.unit_profile().name, "tk");
}

#[test]
fn context_registries_carry_the_expected_stores() {
    crate::install_surfaces();
    let environment = resolve_environment("tcl8.5");
    let generation = environment.plain_context_registry(&KeyedVersions::default());
    assert_eq!(
        generation.context().environment.id.as_str(),
        "tcl8.5",
        "the generation answers under the resolved environment"
    );
}

#[test]
fn original_compiler_entry_capture_reaches_actual_c_and_jim_compile_providers() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Genuine VM compiler-entry capture; no external native execution claim.
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let environment = tcl_registry::model::ingress::resolve_known_environment(name).unwrap();
        let (owner, entry) = captured_native_entry_with_owner(environment.unit_profile());
        assert_eq!(entry.execution_point, environment.point(), "{name}");
        assert_eq!(
            entry.profile,
            environment.unit_profile().cache_key(),
            "{name}"
        );
        assert!(entry.closed, "{name}");
        assert!(!entry.commands.is_empty(), "{name}");
        let observation = entry.empty_literal_world.as_ref().unwrap();
        assert!(
            observation.is_current_for(entry.interpreter, entry.epoch),
            "{name}"
        );
        drop(owner);
        assert!(!observation.is_current(), "{name}");
    }
}

#[test]
fn original_compiler_entry_capture_retains_weak_owner_without_donating_foreign_identity() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Original weak registration observation, independent from command semantics.
    for name in ["tcl8.4", "jimtcl"] {
        let profile = tcl_registry::model::ingress::resolve_known_environment(name)
            .unwrap()
            .unit_profile();
        let (owner, entry) = captured_native_entry_with_owner(profile);
        let (other_owner, other) = captured_native_entry_with_owner(profile);
        let observation = entry.empty_literal_world.as_ref().unwrap();
        assert_ne!(entry.interpreter, other.interpreter, "{name}");
        assert!(
            observation.is_current_for(entry.interpreter, entry.epoch),
            "{name}"
        );
        assert!(
            !observation.is_current_for(other.interpreter, other.epoch),
            "{name}"
        );
        drop(other_owner);
        assert!(
            observation.is_current_for(entry.interpreter, entry.epoch),
            "{name}"
        );
        drop(owner);
        assert!(
            !observation.is_current_for(entry.interpreter, entry.epoch),
            "{name}"
        );
    }
}

/// A supplied missing overlay stays unavailable to analysis and compilation.
#[test]
fn an_analysis_preserves_the_missing_overlay() {
    crate::install_surfaces();
    let environment = resolve_environment("tcl8.5");
    let keyed = KeyedVersions::default();
    assert!(environment.context_registry(&keyed, 0xDEAD).is_err());
    let plain = environment.plain_context_registry(&keyed);
    let read = environment.context_registry(&keyed, 0).unwrap();
    assert!(Arc::ptr_eq(read.commands(), plain.commands()));
}
