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

//! Method checks against the registry's `TclOO` classes (#3139).
//!
//! A class the registry models completely (`tcl::chan::events`) answers for
//! an instance exactly as a class of the document does, whether it is the
//! receiver's own class or one the document's class inherits from.

use std::collections::HashSet;

use tcl_registry::SubCommand;
use tcl_registry::definer::MethodReach;

use super::super::super::class_hierarchy::ClassHierarchy;
use super::super::super::state::{Analyser, VarCommandSite};
use super::super::super::types::Diagnostic;
use super::{MethodCall, W308DiagnosticSite};

impl Analyser {
    /// The exported methods of `class`, when it is a `TclOO` class whose whole
    /// exported surface the registry declares.
    pub(super) fn registry_class_methods(&self, class: &str) -> Option<Vec<&'static SubCommand>> {
        let registry = self.registry.as_deref()?;
        let spec = registry.get(class)?;
        let object_class = spec.object_class?;
        if self.document_reshapes_class(class) {
            return None;
        }
        (!spec.manufacturer_methods.is_empty() && !object_class.allow_unknown_methods)
            .then(|| registry.instance_methods(object_class.class_name))
    }

    /// Whether the document defines or extends (`oo::define`) the registry
    /// class `class` or a class it inherits from, so the registry no longer
    /// lists all its methods.
    pub(in crate::analyser) fn document_reshapes_class(&self, class: &str) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let mut seen = HashSet::new();
        let mut queue = vec![class];
        while let Some(next) = queue.pop() {
            let key = crate::naming::normalise_qualified_name(next);
            if self.result.all_classes.contains_key(&key) {
                return true;
            }
            if seen.insert(key) {
                let parents = registry.object_class(next).map(|spec| spec.superclasses);
                queue.extend(parents.into_iter().flatten().copied());
            }
        }
        false
    }

    /// The registry class on `class_q`'s linearisation that provides the
    /// exported `method`.
    pub(super) fn inherited_registry_method(
        &self,
        class_q: &str,
        method: &str,
        hierarchy: Option<&ClassHierarchy>,
    ) -> Option<&'static SubCommand> {
        hierarchy?
            .mro_map
            .get(class_q)?
            .iter()
            .filter_map(|ancestor| {
                if self.result.all_classes.contains_key(ancestor) {
                    return None;
                }
                self.registry_class_methods(ancestor)
            })
            .flatten()
            .find(|SubCommand { name, .. }| *name == method)
    }

    /// Whether the document re-exports `method` below a registry class, which
    /// lists only the methods it exports itself.
    pub(super) fn exports_unlisted_method(
        &self,
        class_q: &str,
        method: &str,
        hierarchy: Option<&ClassHierarchy>,
    ) -> bool {
        let Some(mro) = hierarchy.and_then(|hierarchy| hierarchy.mro_map.get(class_q)) else {
            return false;
        };
        mro.iter().any(|ancestor| {
            self.result
                .all_classes
                .get(ancestor)
                .is_some_and(|class| class.exports.contains(method))
        }) && mro
            .iter()
            .any(|ancestor| self.registry_class_methods(ancestor).is_some())
    }

    /// W308 or an arity error for a call on an instance of one registry class,
    /// `None` when the receiver is anything else or the call is valid.
    pub(super) fn registry_instance_diagnostic(
        &self,
        site: &VarCommandSite,
        classes: &HashSet<String>,
        objdefined_vars: &HashSet<String>,
    ) -> Option<Diagnostic> {
        let mut names = classes.iter();
        let (Some(class), None) = (names.next(), names.next()) else {
            return None;
        };
        if self.result.all_classes.contains_key(class)
            || objdefined_vars.contains(&site.var_name)
            || self.site_in_child_interp(site.cmd_span.start())
        {
            return None;
        }
        let method = site.method_name.as_deref()?;
        // An `oo::objdefine` may reach this object by another name (`::EV`, a
        // procedure's parameter).
        let added_to_an_object = self
            .result
            .object_methods
            .values()
            .flatten()
            .any(|record| record.def.name == method);
        if added_to_an_object {
            return None;
        }
        let declared = self.registry_class_methods(class)?;
        if let Some(spec) = declared.iter().find(|spec| spec.name == method) {
            return Self::registry_call_arity(site, spec);
        }
        self.unknown_registry_method(class, method, &declared, site.into())
    }

    /// W308 for a literal `method` that `declared` lacks.
    pub(super) fn unknown_registry_method(
        &self,
        class: &str,
        method: &str,
        declared: &[&'static SubCommand],
        site: W308DiagnosticSite,
    ) -> Option<Diagnostic> {
        if declared.iter().any(|spec| spec.name == method)
            || !Self::method_word_is_literal(method)
            || self.disabled_diagnostics.contains("W308")
            || site.reach != MethodReach::ObjectCommand
        {
            return None;
        }
        let candidates = declared.iter().map(|spec| spec.name.to_owned()).collect();
        Some(Self::w308_with_candidates(method, class, &candidates, site))
    }

    /// [`Self::registry_method_arity`] for a call whose argument count is known.
    pub(super) fn registry_call_arity(
        site: &VarCommandSite,
        method: &SubCommand,
    ) -> Option<Diagnostic> {
        (!site.has_expand)
            .then(|| Self::registry_method_arity(MethodCall::of_site(site), method))
            .flatten()
    }

    pub(super) fn registry_method_arity(
        call: MethodCall<'_>,
        method: &SubCommand,
    ) -> Option<Diagnostic> {
        super::super::validity::arity_verdict(
            &format!("{} {}", call.receiver, method.name),
            method.arity,
            call.argc.saturating_sub(1),
            false,
            call.cmd_span,
            None,
            method.primary_synopsis(),
        )
    }
}
