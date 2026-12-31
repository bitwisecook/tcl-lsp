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

//! W308 on a **class object** — `Cls method` (#2603).

//! Argument counts for `my m …` and `[self] m …` (#2605).
//!
//! Both dispatch on the object whose method body encloses the call, so the
//! method is resolved on the enclosing class's MRO, exactly as `$o m …` is
//! on the object's class, and the provider's signature is checked with the
//! same [`Analyser::method_arity_diagnostic`]. tclsh 8.6.18 / 9.0.4, for
//! `method m {a}`: `my m` and `my m 1 2` fail with
//! `wrong # args: should be "my m a"`, and `[self] m 1 2` with
//! `wrong # args: should be "::oo::Obj12 m a"`.
//!
//! The object running the body may be an instance of any class that
//! inherits the method, or carry per-object methods, so the check abstains
//! wherever another implementation could answer the call.

use super::MethodCall;
use crate::analyser::class_hierarchy::{ClassHierarchy, MethodBucket};
use crate::analyser::state::{Analyser, CmdCommandSite};
use crate::analyser::types::Diagnostic;
use tcl_registry::definer::MethodReach;

impl Analyser {
    /// E002 / E003 for a `my m …` / `[self] m …` call whose method resolves
    /// to one implementation for every object that can run the enclosing
    /// body.
    ///
    /// Abstains on: a computed method word, a child interpreter, a call
    /// outside an instance-method body (a `self method` body runs on the
    /// class object), a method set the document cannot enumerate (external
    /// ancestors, filters, reflective members), any `oo::objdefine` in the
    /// document (a per-object method or mixin can override `m`), and a
    /// subclass, or a class mixing this one in, that resolves `m` to another
    /// implementation.
    pub(super) fn self_dispatch_arity_diagnostic(
        &self,
        call: MethodCall<'_>,
        method: &str,
        reach: MethodReach,
        hierarchy: Option<&ClassHierarchy>,
    ) -> Option<Diagnostic> {
        let hierarchy = hierarchy?;
        let off = call.cmd_span.start();
        if !Self::method_word_is_literal(method) || self.site_in_child_interp(off) {
            return None;
        }
        let class_def = self.enclosing_class_at_offset(off)?;
        let inside = |span: tcl_lexer::Span| span.start() <= off && off <= span.end();
        let in_instance_body = class_def.methods.values().any(|md| inside(md.body_span))
            && !class_def
                .class_methods
                .values()
                .any(|md| inside(md.body_span));
        if !in_instance_body {
            return None;
        }
        let class_q = class_def.qualified_name.as_str();
        if self.method_set_unknowable(
            class_q,
            Some(hierarchy),
            tcl_registry::definer::MethodReach::SelfDispatch,
        ) || !self.objdefined_vars.is_empty()
            || self.objdefine_unresolved_receiver
        {
            return None;
        }
        let external = reach == MethodReach::ObjectCommand;
        let (provider, _) =
            hierarchy.dispatch_provider(class_q, method, external, MethodBucket::Instance)?;
        if self.method_overridden_below(class_q, method, provider, external, hierarchy) {
            return None;
        }
        self.method_arity_diagnostic(call, method, provider, class_q, hierarchy)
    }

    /// E002 / E003 for `[A new] m …`, with the abstentions of the self
    /// dispatch for methods the document cannot enumerate.
    pub(super) fn new_object_arity_diagnostic(
        &self,
        site: &CmdCommandSite,
        method: &str,
        class_q: &str,
        hierarchy: Option<&ClassHierarchy>,
    ) -> Option<Diagnostic> {
        let hierarchy = hierarchy?;
        let reach = MethodReach::ObjectCommand;
        if site.has_expand
            || !Self::method_word_is_literal(method)
            || self.site_in_child_interp(site.cmd_span.start())
            || !self.objdefined_vars.is_empty()
            || self.objdefine_unresolved_receiver
            || self.method_set_unknowable(class_q, Some(hierarchy), reach)
        {
            return None;
        }
        let (provider, _) =
            hierarchy.dispatch_provider(class_q, method, true, MethodBucket::Instance)?;
        let definition = self.result.all_classes.get(provider)?.methods.get(method)?;
        if !self.runs_a_certain_target(definition) || !self.methods_are_settled(class_q, hierarchy)
        {
            return None;
        }
        let receiver = format!("[{}]", super::substitution_inner(&site.cmd_text));
        let call = MethodCall {
            receiver: &receiver,
            argc: site.argc,
            cmd_span: site.cmd_span,
        };
        self.method_arity_diagnostic(call, method, provider, class_q, hierarchy)
    }

    /// Whether an object of some class below `class_q` (a subclass, or a
    /// class that mixes `class_q` in) would run another implementation of
    /// `method` than `provider`, or a class elsewhere in the workspace
    /// subclasses `class_q` and defines it.
    fn method_overridden_below(
        &self,
        class_q: &str,
        method: &str,
        provider: &str,
        external: bool,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let local = hierarchy.mro_map.iter().any(|(cls, mro)| {
            cls != class_q
                && mro.iter().any(|ancestor| ancestor == class_q)
                && hierarchy
                    .dispatch_provider(cls, method, external, MethodBucket::Instance)
                    .map(|(p, _)| p)
                    != Some(provider)
        });
        local
            || self
                .workspace_subclass_methods
                .as_ref()
                .is_some_and(|m| m.get(class_q).is_some_and(|names| names.contains(method)))
    }
}
