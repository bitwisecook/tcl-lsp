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

//! The analyser's actual naming and recovery settings, independently of
//! physical document policy.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Actual naming and recovery settings retained by source producers. The
/// analyser captures and applies them whole; equality compares every field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalAnalyserSourceSettings {
    pub extra_commands: Arc<HashSet<String>>,
    pub pack_overlay: u64,
    pub library_versions: tcl_dialect::LibraryVersionOverrides,
    pub irule_module: Option<tcl_registry::f5::IruleModule>,
    pub declared_targets: Vec<(String, String)>,
    pub package_provides: Vec<(String, Vec<String>)>,
    pub deep_param_traits: bool,
    pub depth: AnalysisDepth,
    pub defer_proc_bodies: bool,
    pub workspace_classes: HashSet<String>,
    pub workspace_bare_word_classes: HashSet<String>,
    pub workspace_class_factories: Option<Arc<crate::class_factories::ClassFactoryIndex>>,
    pub workspace_subclass_methods: Option<Arc<crate::class_factories::SubclassProvidedMethods>>,
    pub workspace_declared_commands: Option<Arc<tcl_registry::model::DeclaredSurface>>,
    pub workspace_source_modules: Option<Arc<Vec<super::TrustedSourceModuleLoader>>>,
}
/// How much of the document an analyser run interprets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnalysisDepth {
    /// The walk and every diagnostic emitter.
    Complete,
    /// The walk without diagnostics (the analyser's structure-only mode).
    StructureOnly,
    /// Nothing (the analyser's source shell).
    SourceShell,
}

impl Hash for OriginalAnalyserSourceSettings {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Bucket selection only; complete Eq above retains every typed fact.
        self.pack_overlay.hash(state);
        self.declared_targets.hash(state);
        self.package_provides.hash(state);
        self.deep_param_traits.hash(state);
        self.depth.hash(state);
        self.defer_proc_bodies.hash(state);
    }
}
