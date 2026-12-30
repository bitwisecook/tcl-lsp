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

//! A compiled private name and its independently selected late handler.

use super::{
    CompiledExecutionCertainty, ModuleCommandBindings, SourceCommandTarget,
    SourceInvocationBinding, SourceNativeCompilationDependency,
};
use tcl_names::command::CommandAllocationSite;
use tcl_registry::native_compilation::NativeCompilerImplementationLookup;

/// Native compilation captures a command name rather than its implementation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceNamedInvocationProof {
    /// Actual original compiler visits preceding the selected named fallback.
    pub preparations: Vec<tcl_registry::native_control_compilation::NativeControlPreparationStep>,
    /// Original ensemble member and selected private name.
    pub lookup: Option<&'static NativeCompilerImplementationLookup>,
    /// Actual captured command name; mutable maps do not donate stock semantics.
    pub captured_name: String,
    /// Actual compiler and configuration selected independently of handler identity.
    pub compiler_prerequisite: Option<
        std::sync::Arc<tcl_runtime_api::native_compilation::NativeEnsembleCompilerPrerequisite>,
    >,
    /// Number of written post-head words consumed by ensemble selection.
    pub arguments_from: usize,
    /// Actual invocation layout selected by the compiler owner.
    pub protocol: tcl_registry::native_compilation::NativeNamedInvocationProtocol,
    /// Canonical ensemble words replacing the original literal member path.
    pub replacement_words: Vec<String>,
    /// Exact original command compilation site.
    pub compilation_site: CommandAllocationSite,
    /// Whether this name-selection branch covers every execution.
    pub certainty: CompiledExecutionCertainty,
    /// Original compiler implementation prerequisites, distinct from the late handler.
    pub dependencies: Vec<SourceNativeCompilationDependency>,
    /// Private-slot implementations resolved after every argv substitution.
    pub targets: Vec<SourceCommandTarget>,
    /// The late private lookup retains an unbounded alternative.
    pub unknown: bool,
    /// The late private lookup can fail to find a command.
    pub may_be_absent: bool,
}

impl SourceNamedInvocationProof {
    /// Actual command name captured before argument execution.
    #[must_use]
    pub fn captured_name(&self) -> &str {
        &self.captured_name
    }

    /// Exact late handler, with no captured-implementation claim.
    #[must_use]
    pub fn proved_target(&self) -> Option<&SourceCommandTarget> {
        if self.certainty != CompiledExecutionCertainty::Must || self.unknown || self.may_be_absent
        {
            return None;
        }
        let [target] = self.targets.as_slice() else {
            return None;
        };
        Some(target)
    }

    pub(super) fn with_late_lookup(&self, state: &ModuleCommandBindings) -> Self {
        let mut proof = self.clone();
        // The captured name remains a late lookup after substitutions. Its
        // root belongs to the actual table owner, not an authored "::" label.
        // Do not freeze the worker retained by the compilation prerequisite:
        // argument evaluation may replace or remove that exact private slot.
        let Some(root) = state.source_root_namespace_key() else {
            proof.targets.clear();
            proof.unknown = true;
            proof.may_be_absent = true;
            return proof;
        };
        let binding = super::source_binding_projection(state, self.captured_name(), &root);
        proof.targets.clone_from(&binding.targets);
        // A later ensemble reconfiguration recompiles the chunk under the new
        // map, so the captured private name may no longer be the one invoked.
        proof.unknown = binding.unknown
            || (self.lookup.is_some() && state.namespace_resolution.ensembles.reconfigured);
        proof.may_be_absent = binding.may_be_absent;
        proof
    }

    fn same_plan(&self, other: &Self) -> bool {
        self.lookup == other.lookup
            && self.captured_name == other.captured_name
            && self.compiler_prerequisite == other.compiler_prerequisite
            && self.arguments_from == other.arguments_from
            && self.protocol == other.protocol
            && self.replacement_words == other.replacement_words
            && self.compilation_site == other.compilation_site
            && self.dependencies == other.dependencies
    }
}

impl SourceInvocationBinding {
    /// A unique compiler-selected name whose handler remains a late lookup.
    #[must_use]
    pub fn named_invocation(&self) -> Option<&SourceNamedInvocationProof> {
        if self.compiled_execution_unknown()
            || self.may_use_live_dispatch
            || !self.compiled_candidates.is_empty()
        {
            return None;
        }
        let [proof] = self.compiled_named_candidates.as_slice() else {
            return None;
        };
        (proof.certainty == CompiledExecutionCertainty::Must).then_some(proof)
    }

    pub(super) fn join_named_execution(&mut self, other: &Self) {
        for proof in &mut self.compiled_named_candidates {
            if let Some(incoming) = other
                .compiled_named_candidates
                .iter()
                .find(|incoming| proof.same_plan(incoming))
            {
                for target in &incoming.targets {
                    if !proof.targets.contains(target) {
                        proof.targets.push(target.clone());
                    }
                }
                proof.unknown |= incoming.unknown;
                proof.may_be_absent |= incoming.may_be_absent;
                if incoming.certainty == CompiledExecutionCertainty::May {
                    proof.certainty = CompiledExecutionCertainty::May;
                }
            } else {
                proof.certainty = CompiledExecutionCertainty::May;
            }
        }
        for incoming in &other.compiled_named_candidates {
            if !self
                .compiled_named_candidates
                .iter()
                .any(|proof| proof.same_plan(incoming))
            {
                let mut proof = incoming.clone();
                proof.certainty = CompiledExecutionCertainty::May;
                self.compiled_named_candidates.push(proof);
            }
        }
    }
}
