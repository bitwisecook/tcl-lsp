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

//! Procedure artifact geometry and independently checked native namespace owners.

use super::{CompiledUnit, CompilerProvenance, ModuleAsm, NamespacePath, NsId, Rc, Vm};
use tcl_bytecode::ProcedureProvenance;
use tcl_runtime_api::{CompiledNamespaceContext, ProcedureId};

/// Source identity partitions by exact body geometry, never a displayed holder.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ProcedureCacheKey {
    pub(super) name: String,
    parameters: String,
    body: String,
    body_namespace: NamespacePath,
}

impl ProcedureCacheKey {
    pub(super) fn from_runtime_key(
        name: &str,
        parameters: &str,
        body: &str,
        body_namespace: &NamespacePath,
    ) -> Self {
        Self {
            name: name.to_owned(),
            parameters: parameters.to_owned(),
            body: body.to_owned(),
            body_namespace: body_namespace.clone(),
        }
    }

    pub(super) fn from_module_entry(qname: &str, provenance: &ProcedureProvenance) -> Option<Self> {
        let entry_name = tcl_syntax::naming::unroot_rooted_key(qname)?;
        let provenance_name = tcl_syntax::naming::unroot_rooted_key(&provenance.name)?;
        (entry_name == provenance_name).then_some(())?;
        let context = provenance.namespace_context.as_ref()?;
        Some(Self::from_runtime_key(
            entry_name,
            &provenance.parameters,
            &provenance.body,
            context.path(),
        ))
    }
}

pub(super) type ProcedureArtifactCandidates =
    std::collections::BTreeMap<ProcedureId, CachedProcedureArtifact>;

pub(super) struct CachedProcedureArtifact {
    unit: CompiledUnit,
    namespace_context: CompiledNamespaceContext,
}

impl CachedProcedureArtifact {
    fn admitted_for(&self, vm: &Vm, selected: NsId) -> Option<CompiledUnit> {
        // Geometry cannot identify an old retained procedure owner after
        // another namespace has acquired the same path.
        if !matches!(self.namespace_context, CompiledNamespaceContext::Native(_))
            || vm.resolve_compiled_namespace_context(&self.namespace_context) != Some(selected)
        {
            return None;
        }
        Some(self.unit.clone())
    }
}

impl Vm {
    pub(super) fn module_proc(
        &self,
        qname: &str,
        parameters: &str,
        body: &str,
        selected: NsId,
    ) -> Option<CompiledUnit> {
        let key = ProcedureCacheKey::from_runtime_key(
            qname,
            parameters,
            body,
            &self.namespace_path_for_token(selected),
        );
        let mut candidates = self
            .module_procs
            .get(&key)?
            .values()
            .filter_map(|candidate| candidate.admitted_for(self, selected));
        let unit = candidates.next()?;
        candidates.next().is_none().then_some(unit)
    }

    /// Retain candidates without executing literal registrations or declaring a proc.
    pub(super) fn merge_procedure_artifacts(
        &mut self,
        module: &ModuleAsm,
        compiler: CompilerProvenance,
    ) {
        for (body_id, asm) in &module.procedures {
            let Some(provenance) = module.procedure_provenance.get(body_id) else {
                continue;
            };
            let Some(key) = ProcedureCacheKey::from_module_entry(&asm.name, provenance) else {
                continue;
            };
            let context = provenance
                .namespace_context
                .as_ref()
                .expect("checked context");
            let native_owner = match context {
                CompiledNamespaceContext::Native(_) => {
                    let Some(owner) = self.resolve_compiled_namespace_context(context) else {
                        continue;
                    };
                    Some(owner)
                }
                CompiledNamespaceContext::ConstructedPath(_) => None,
            };
            let mut unit = self.unentered_compiled_unit(
                Rc::new(asm.clone()),
                context.path().clone(),
                compiler,
            );
            unit.manifest.clone_from(&module.manifest);
            unit.native_cache = native_owner.map(|owner| self.native_cache_stamp(owner));
            self.module_procs.entry(key).or_default().insert(
                *body_id,
                CachedProcedureArtifact {
                    unit,
                    namespace_context: context.clone(),
                },
            );
        }
    }
}
