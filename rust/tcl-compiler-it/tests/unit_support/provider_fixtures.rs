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

//! Explicit package-entry fixtures, independent of catalogue availability.

use std::collections::BTreeMap;
use std::sync::Arc;
use tcl_binding::command_binding::{SourceAnalysisEntry, TrustedPackageLoader};
use tcl_registry::CommandRegistry;

mod itcl;
mod snit;

/// Audited package implementations selected by the diagnostic fixture driver.
#[derive(Clone, Copy)]
pub enum Provider {
    /// Tcllib 2.0's pure Tcl tree implementation, package 2.1.3.
    Tree,
    /// Tcllib 2.0's graph Tcl implementation, package 2.4.4.
    Graph,
    /// Tcllib 2.0's matrix procedure implementation, package 2.2.
    Matrix,
    /// Tcllib 2.0's Snit 2.3.4 implementation.
    Snit,
    /// Itcl 4.3.2's actual class dispatcher on C Tcl 8.6.18.
    Itcl,
    /// Stock tcltest from the fixture's explicitly selected C Tcl distribution.
    Tcltest,
    /// The Tk 8.6 widget implementation supplied by the fixture environment.
    Tk,
}

/// Build the same explicit entry for source lookup, lowering and diagnostics.
pub fn entry(registry: &CommandRegistry, providers: &[Provider]) -> Arc<SourceAnalysisEntry> {
    let profile = registry.profile().expect("selected fixture dialect");
    let loaders = providers
        .iter()
        .map(|provider| {
            if matches!(provider, Provider::Tcltest) {
                // These are pinned fixture package versions, independently
                // measured in the native distributions; production package
                // lookup never derives a package version from the core.
                let version = profile
                    .effective_tcl_version(None)
                    .map(tcl_test_support::tcltest_reference_package_version);
                return tcl_binding::command_binding::stock_body_provider_loader(
                    tcl_registry::body_execution::TCLTEST_STOCK_PROVIDER,
                    version,
                )
                .expect("audited C Tcl tcltest provider");
            }
            let (package, version, implementation, procedure_hooks) = match provider {
                Provider::Tree => ("struct::tree", "2.1.3", "tcllib-2.0:tree:pure-tcl", true),
                Provider::Graph => ("struct::graph", "2.4.4", "tcllib-2.0:graph:pure-tcl", true),
                Provider::Matrix => ("struct::matrix", "2.2", "tcllib-2.0:matrix:procedure", true),
                Provider::Snit => ("snit", "2.3.4", "tcllib-2.0:snit:procedure", true),
                Provider::Itcl => ("Itcl", "4.3.2", "itcl-4.3.2:9098b1d7:C8.6.18", false),
                Provider::Tcltest => unreachable!("stock body provider selected above"),
                Provider::Tk => ("Tk", "8.6.13", "tk-8.6.13:widget-provider", false),
            };
            // This enumeration is a surface declaration. The explicit implementation
            // selection above is the driver attestation that makes it an entry fact.
            let commands = registry
                .command_names()
                .filter_map(|name| {
                    let spec = registry.get(name)?;
                    (spec.owning_package() == Some(package)).then(|| name.to_owned())
                })
                .collect::<Vec<_>>();
            let compiler_hooks = if procedure_hooks {
                commands
                    .iter()
                    .map(|command| {
                        (
                            command.clone(),
                            tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent,
                        )
                    })
                    .collect()
            } else {
                // These exact constructors/registration commands are installed
                // through Tcl_CreateObjCommand in Tk/ttk 8.6.13. Other widget
                // return contracts do not imply a compiler registration.
                ["button", "entry", "bind", "listbox", "ttk::treeview"]
                    .into_iter()
                    .map(|command| {
                        (
                            command.to_owned(),
                            tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent,
                        )
                    })
                    .collect::<BTreeMap<_, _>>()
            };
            let mut loader = TrustedPackageLoader {
                required_core_family: Some(tcl_dialect::model::Family::Tcl),
                package: package.to_owned(),
                version: Some(version.to_owned()),
                accepts_any_requested_version: false,
                implementation_id: implementation.to_owned(),
                command_surface: commands,
                compiler_hooks,
                definition_dispatchers: std::collections::BTreeSet::new(),
                optional_command_surface: Vec::new(),
                namespace_exports: BTreeMap::new(),
                optional_namespace_exports: BTreeMap::new(),
                lookup_dependencies: Vec::new(),
                installed_lookup_dependencies: Vec::new(),
                state_dependency_namespaces: Vec::new(),
                modelled_state_variables: Vec::new(),
            };
            if matches!(provider, Provider::Snit) {
                snit::attest(&mut loader);
            }
            if matches!(provider, Provider::Itcl) {
                let native_dialect = tcl_native_model::InvocationDialect::of_profile(profile);
                assert!(
                    tcl_registry::definer::DefinitionDispatcher::ItclClass
                        .native_installation_is_audited(native_dialect)
                );
                let native_version = profile.effective_tcl_version(None).unwrap();
                loader.implementation_id = format!("itcl-4.3.2:9098b1d7:{native_version:?}");
                itcl::attest(&mut loader, native_version);
            }
            loader
        })
        .collect();
    Arc::from(SourceAnalysisEntry {
        trusted_package_loaders: loaders,
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_model::environment_ingress::authoring_native_compilation(),
        ..SourceAnalysisEntry::default()
    })
}

/// Analyse under one explicit selected package environment.
pub fn analyse(
    source: &str,
    dialect: &str,
    providers: &[Provider],
) -> tcl_diagnostics::analyser::types::AnalysisResult {
    let mut analyser = tcl_diagnostics::analyser::Analyser::new();
    let input = analyser
        .prepare_analysis_input(dialect)
        .expect("available provider fixture environment");
    let context = input.context_registry();
    let mut selected = (*entry(context.commands(), providers)).clone();
    selected.metadata_context =
        tcl_binding::registry_invocation::OwnedInvocationMetadataContext::for_source_input(Some(
            &input,
        ));
    analyser
        .with_resolved_input(input)
        .with_source_analysis_entry(Arc::from(selected))
        .analyse(source, dialect)
}

pub type OriginalNativeModuleFixture = super::native_entry::RetainedNativeFixture<(
    Arc<tcl_registry::model::ContextRegistry>,
    tcl_binding::command_binding::ir::Module,
)>;

/// Retain a genuine interpreter registration/frame entry and its exact source
/// metadata through every fixture query. No analysed command is executed.
pub fn original_native_module(source: &str, dialect: &str) -> OriginalNativeModuleFixture {
    let environment = tcl_registry::model::ingress::resolve_known_environment(dialect)
        .expect("actual Native source fixture environment");
    let context = environment.default_context_registry();
    let profile = environment.unit_profile();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::clone(&context),
        config,
    );
    let capture = super::native_entry::captured_native_entry(profile);
    assert_eq!(capture.execution_point, environment.point());
    match capture
        .execution_point
        .expect("actual Native source fixture execution point")
        .family()
    {
        tcl_dialect::model::Family::Tcl => assert!(
            capture
                .compiler_pass_environment
                .as_ref()
                .unwrap()
                .is_current_for(capture.interpreter)
        ),
        tcl_dialect::model::Family::Jim => {
            assert!(capture.compiler_pass_environment.is_none());
        }
        family => {
            panic!("original source fixture requires an actual C Tcl or Jim engine: {family:?}")
        }
    }
    let entry = SourceAnalysisEntry {
        metadata_context:
            tcl_binding::registry_invocation::OwnedInvocationMetadataContext::for_source_input(
                Some(&input),
            ),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_model::environment_ingress::authoring_native_compilation(),
        native_entry: Some(Arc::new(capture.as_entry().clone())),
        ..SourceAnalysisEntry::default()
    };
    let mut lowerer =
        tcl_lowering::lowering::Lowerer::with_config(context.commands().facts(), config)
            .with_resolved_analysis_input(input);
    lowerer.set_source_analysis_options(entry.options());
    lowerer.lower(source);
    let module = lowerer.finish_module(source);
    capture.retain((context, module))
}
