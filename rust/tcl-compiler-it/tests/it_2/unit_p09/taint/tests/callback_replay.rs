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

//! Stored-callback replay: registration points, list builders, batching, name search and the mapping back to original offsets.

use super::*;

/// The replay batch size (the private `MAX_CALLBACK_TAINT_REPLAYS`).
const MAX_CALLBACK_TAINT_REPLAYS: usize = 32;
/// The synthetic replay identifiers the replay must not collide with.
const CALLBACK_REPLAY_INPUT_VAR_BASE: &str = "__tcl_lsp_callback_input";
const CALLBACK_REPLAY_PROC_BASE: &str = "__tcl_lsp_callback_replay";

/// The fixture driver supplies Tk 8.6.13 before analysing registrations.
/// Its `tkWindow.c` entry/bind rows use `Tcl_CreateObjCommand`; neither
/// installs a compiler hook. This is actual loader provenance, separately
/// from the callback metadata queried by taint analysis.
fn loaded_tk_callback_unit(
    source: &str,
) -> (
    tcl_compiler::compilation_unit::CompilationUnit,
    CommandRegistry,
) {
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_dialect::DialectProfile::find("tcl8.6").expect("selected native profile"),
    );
    let mut entry = crate::unit_support::provider_fixtures::entry(
        &registry,
        &[crate::unit_support::provider_fixtures::Provider::Tk],
    )
    .as_ref()
    .clone();
    let loader = entry
        .trusted_package_loaders
        .first_mut()
        .expect("Tk provider");
    for command in ["entry", "bind"] {
        loader.compiler_hooks.insert(
            command.to_owned(),
            tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent,
        );
    }
    // The entry carries the document's complete source input, as an
    // analysed document's does; without it callback replay has no source
    // metadata to resolve against and correctly abstains.
    let profile = registry.profile().expect("selected native profile");
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for_profile(profile)
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let input =
        tcl_compiler::analyser::ResolvedAnalysisInput::new(profile, profile, context, config);
    entry.metadata_context =
        tcl_compiler::registry_invocation::OwnedInvocationMetadataContext::for_source_input(Some(
            &input,
        ));
    let source = format!("package require Tk\n{source}");
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        &source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        &input,
    )
    .with_interprocedural(registry.facts(), None);
    (unit, registry)
}

#[test]
fn command_substitution_callbacks_stop_before_replay_when_original_owner_is_refused() {
    crate::install_surfaces();
    // naming.source.retained-positioned-command-realm
    // docs/design/analysis/name-resolution-proofs/retained-positioned-command-realm.md
    // The loaded fixture supplies Tk provenance. These are compiler replay
    // controls, not claims about executing an external Tk event.
    let (unit, registry) = loaded_tk_callback_unit(
        "proc helper {value} {eval $value}\nentry .entry -validatecommand [list helper %P]",
    );
    let positive = find_taint_warnings_for_cu(&unit, registry.facts(), None);
    assert!(
        positive
            .iter()
            .any(|warning| warning.code == DiagCode::T100),
        "the owned list-prefix callback remains replayable: {positive:?}"
    );
    let mut missing = unit.clone();
    missing.ir_module.retained_source_bindings = None;
    let mut changed = unit.clone();
    changed.ir_module.source =
        tcl_lexer::SourceImage::document("entry .entry -validatecommand {};");
    for refused in vec![missing, changed].into_boxed_slice() {
        assert_eq!(
            find_taint_warnings_for_cu(&refused, registry.facts(), None),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }
}

#[test]
fn callback_list_replay_uses_the_selected_captured_builder_prefix() {
    crate::install_surfaces();
    let source = "interp alias {} mylist {} list helper\n\
                      proc helper {value} {eval $value}\n\
                      entry .entry -validatecommand [mylist %P]";
    let (unit, registry) = loaded_tk_callback_unit(source);
    let warnings = find_taint_warnings_for_cu(&unit, registry.facts(), None);
    assert!(
        warnings.iter().any(|warning| {
            warning.code == DiagCode::T100
                && warning.sink_command == "eval"
                && warning.variable == "%P"
        }),
        "the selected effective list result retains its captured `helper` prefix: {warnings:?}"
    );
}

#[test]
fn callback_list_replay_uses_the_selected_static_expansion_owner() {
    crate::install_surfaces();
    let source = "interp alias {} mylist {} list helper\n\
                      proc helper {value} {eval $value}\n\
                      entry .entry -validatecommand [mylist {*}{%P}]";
    let (unit, registry) = loaded_tk_callback_unit(source);
    let warnings = find_taint_warnings_for_cu(&unit, registry.facts(), None);
    assert!(
        warnings.iter().any(|warning| {
            warning.code == DiagCode::T100
                && warning.sink_command == "eval"
                && warning.variable == "%P"
        }),
        "the retained KnownExpansion operand preserves the selected list result: {warnings:?}"
    );
}

#[test]
fn callback_replays_batch_into_one_extra_interprocedural_build() {
    crate::install_surfaces();
    let source = "entry .one -validatecommand {eval %P}\n\
                      entry .two -validatecommand {eval %S}\n\
                      bind .two <Key> {eval %A}";
    let (cu, registry) = loaded_tk_callback_unit(source);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert_eq!(
        warnings.len(),
        3,
        "each registered sink still warns: {warnings:?}"
    );
}

#[test]
fn callback_replay_batches_past_the_first_batch_without_truncating_later_sinks() {
    use std::fmt::Write as _;
    crate::install_surfaces();

    let mut source = String::new();
    for index in 0..=MAX_CALLBACK_TAINT_REPLAYS {
        writeln!(
            &mut source,
            "entry .benign{index} -validatecommand {{set value %P}}"
        )
        .expect("write to String");
    }
    source.push_str("entry .malicious -validatecommand {eval %P}");
    let (cu, registry) = loaded_tk_callback_unit(&source);
    let malicious_start = u32::try_from(
        cu.source
            .rfind("{eval %P}")
            .expect("malicious callback is present"),
    )
    .expect("test source fits in u32");

    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);

    assert!(
        warnings.iter().any(|warning| {
            warning.code == DiagCode::T100 && warning.span.start() == malicious_start
        }),
        "the callback after 32 benign registrations must still warn: {warnings:?}"
    );
}

#[test]
fn unprovided_tk_callbacks_do_not_gain_replay_authority_from_catalogue() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_dialect::DialectProfile::find("tcl8.6").expect("selected native profile"),
    );
    let source = "package require Tk; entry .one -validatecommand {eval %P}";
    let cu = tcl_compiler::compilation_unit::CompilationUnit::build_standalone_for(
        source,
        registry.facts(),
        false,
    )
    .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings
            .iter()
            .all(|warning| warning.sink_command != "eval"),
        "an unprovided Tk catalogue grants no replay: {warnings:?}"
    );
}

#[test]
fn callback_free_units_skip_replay_name_search_and_solve() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();

    let registry = CommandRegistry::build_default();
    for source in [
        "set value fixed\nputs $value",
        // This is a callback registration, but its builder is dynamic and
        // therefore deliberately has no statically recoverable replay.
        "entry .entry -validatecommand [format {eval %P}]",
    ] {
        let cu = CompilationUnit::build_for(source, registry.facts(), false)
            .with_interprocedural(registry.facts(), None);
        let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
        assert!(warnings.is_empty(), "{source}: {warnings:?}");
    }
}

#[test]
fn callback_replay_name_search_is_single_pass_under_collision_stress() {
    use std::fmt::Write as _;
    crate::install_surfaces();

    let mut source = String::new();
    for suffix in 0..(MAX_CALLBACK_TAINT_REPLAYS + 8) {
        let input = if suffix == 0 {
            CALLBACK_REPLAY_INPUT_VAR_BASE.to_owned()
        } else {
            format!("{CALLBACK_REPLAY_INPUT_VAR_BASE}_{suffix}")
        };
        let proc = if suffix == 0 {
            CALLBACK_REPLAY_PROC_BASE.to_owned()
        } else {
            format!("{CALLBACK_REPLAY_PROC_BASE}_{suffix}")
        };
        writeln!(
            &mut source,
            "set {input} safe\nproc ::{proc}_0 {{}} {{ return }}"
        )
        .expect("write to String");
    }
    source.push_str("entry .entry -validatecommand {eval %P}");

    let (cu, registry) = loaded_tk_callback_unit(&source);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.code == DiagCode::T100),
        "collision avoidance must preserve the callback warning: {warnings:?}"
    );
}
