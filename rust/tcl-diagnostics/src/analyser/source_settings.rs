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

//! Actual naming/recovery settings, independently of physical document policy.

use super::Analyser;
use std::sync::Arc;
use tcl_model::input::{AnalysisDepth, OriginalAnalyserSourceSettings};

/// Capture the analyser's actual naming and recovery settings.
pub(crate) fn capture(analyser: &Analyser) -> OriginalAnalyserSourceSettings {
    OriginalAnalyserSourceSettings {
        extra_commands: Arc::clone(&analyser.extra_commands),
        pack_overlay: analyser.pack_overlay,
        library_versions: analyser.library_versions.clone(),
        irule_module: analyser.irule_module,
        declared_targets: analyser.declared_targets.clone(),
        package_provides: analyser.package_provides.clone(),
        deep_param_traits: analyser.deep_param_traits,
        depth: if analyser.source_shell {
            AnalysisDepth::SourceShell
        } else if analyser.structure_only {
            AnalysisDepth::StructureOnly
        } else {
            AnalysisDepth::Complete
        },
        defer_proc_bodies: analyser.defer_proc_bodies,
        workspace_classes: analyser.workspace_classes.clone(),
        workspace_bare_word_classes: analyser.workspace_bare_word_classes.clone(),
        workspace_class_factories: analyser.workspace_class_factories.clone(),
        workspace_subclass_methods: analyser.workspace_subclass_methods.clone(),
        workspace_declared_commands: analyser.workspace_declared_commands.clone(),
        workspace_source_modules: analyser.workspace_source_modules.clone(),
    }
}
/// Restore captured settings onto an analyser.
pub(crate) fn apply(settings: &OriginalAnalyserSourceSettings, analyser: &mut Analyser) {
    analyser.extra_commands = Arc::clone(&settings.extra_commands);
    analyser.pack_overlay = settings.pack_overlay;
    analyser
        .library_versions
        .clone_from(&settings.library_versions);
    analyser.irule_module = settings.irule_module;
    analyser
        .declared_targets
        .clone_from(&settings.declared_targets);
    analyser
        .package_provides
        .clone_from(&settings.package_provides);
    analyser.deep_param_traits = settings.deep_param_traits;
    analyser.structure_only = settings.depth == AnalysisDepth::StructureOnly;
    analyser.source_shell = settings.depth == AnalysisDepth::SourceShell;
    analyser.defer_proc_bodies = settings.defer_proc_bodies;
    analyser
        .workspace_classes
        .clone_from(&settings.workspace_classes);
    analyser
        .workspace_bare_word_classes
        .clone_from(&settings.workspace_bare_word_classes);
    analyser
        .workspace_class_factories
        .clone_from(&settings.workspace_class_factories);
    analyser
        .workspace_subclass_methods
        .clone_from(&settings.workspace_subclass_methods);
    analyser
        .workspace_declared_commands
        .clone_from(&settings.workspace_declared_commands);
    analyser
        .workspace_source_modules
        .clone_from(&settings.workspace_source_modules);
}

impl Analyser {
    /// Capture the actual naming/recovery settings before source compilation.
    /// This supplies no runtime entry, handler selection or rewrite authority.
    #[must_use]
    pub fn source_compilation_settings(&self) -> Arc<OriginalAnalyserSourceSettings> {
        Arc::new(capture(self))
    }
}

impl super::AnalysisResult {
    fn current_source_settings(
        &self,
        source: &str,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<&OriginalAnalyserSourceSettings> {
        tcl_binding::command_binding::body_report::current_analysis(source, self)?;
        let input = self.resolved_input.as_ref()?;
        let realm = self.retained_command_realm()?;
        if !realm.matches_resolved_analysis_input(input)
            || registry.snapshot()
                != input
                    .borrowed_context_registry()
                    .commands()
                    .facts()
                    .snapshot()
        {
            return None;
        }
        realm
            .source_bindings_ref()
            .retained_analyser_source_settings()
    }

    /// Restore the same actual naming/recovery settings without reconstructing
    /// them from a profile, resource folder or report labels. No entry is minted.
    pub fn configure_source_analyser(
        &self,
        source: &str,
        registry: tcl_registry::facts::FactView<'_>,
        analyser: &mut Analyser,
    ) -> bool {
        let Some(settings) = self.current_source_settings(source, registry) else {
            return false;
        };
        apply(settings, analyser);
        true
    }

    /// Compare every retained naming/recovery option after a proposed secondary
    /// configuration. Resolved input, entry and host currency need their own joins.
    #[must_use]
    pub fn accepts_source_analyser_settings(
        &self,
        source: &str,
        registry: tcl_registry::facts::FactView<'_>,
        analyser: &Analyser,
    ) -> bool {
        self.current_source_settings(source, registry)
            .is_some_and(|settings| settings == &capture(analyser))
    }
}

impl Analyser {
    /// Restore the actual parent's naming settings, retained by `point`, onto
    /// this fresh child driver. `false`, with nothing restored, when `parent`
    /// is not the point's exact parent analysis.
    pub fn configure_for_source_point(
        &mut self,
        point: &tcl_binding::command_binding::OriginalSourcePointEntry,
        parent: &super::AnalysisResult,
    ) -> bool {
        if !point.matches_parent_analysis(parent) {
            return false;
        }
        apply(&point.analyser_source_settings(), self);
        true
    }
}
