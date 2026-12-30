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
//!
//! A `TclOO` class is an object whose class is its metaclass, so the methods
//! its command answers are not its instances' methods. tclsh 8.6.18 /
//! 9.0.4, for `oo::class create C { method m {} {}; self method make {} {} }`:
//!
//! ```text
//! info object methods C -all   ->  create destroy make new
//! C m                          ->  unknown method "m": must be create, destroy, make or new
//! ```
//!
//! The callable set is the class's own class-side methods (`self method`,
//! and `classmethod` entries inherited from its superclasses), the class
//! system's built-ins for a class object (registry data — `TclOO`'s
//! `create` / `new` / `destroy`), and, for a user metaclass, the metaclass's
//! own instance methods. Anything that can add to that set unseen abstains.

use std::collections::BTreeSet;

use super::declared_receiver::DeclaredClasses;
use crate::analyser::class_hierarchy::{ClassHierarchy, build_class_hierarchy};
use crate::analyser::state::{Analyser, ReceiverKind};
use crate::analyser::types::Diagnostic;
use tcl_binding::declarations::ClassDef;
use tcl_model::class_members::MemberSide;
use tcl_names::command::BindingKind;
use tcl_registry::definer::{DefinerFamily, MethodReach};

/// One `Cls method …` call whose head is written as a bareword.
struct ClassCall {
    head: String,
    head_span: tcl_lexer::Span,
    method: String,
    method_span: tcl_lexer::Span,
}

impl Analyser {
    /// W308 for every `Cls method` call whose head is, at its own call
    /// position, a `TclOO` class this document defines.
    pub(super) fn emit_class_command_diagnostics(&mut self, declared: &DeclaredClasses) {
        if self.disabled_diagnostics.contains("W308") || self.result.all_classes.is_empty() {
            return;
        }
        let calls: Vec<(ClassCall, &str)> = self
            .result
            .command_invocations
            .iter()
            .filter_map(|invocation| {
                let class_q = invocation.resolved_qualified_name.as_deref()?;
                let (class_q, _) = self.result.all_classes.get_key_value(class_q)?;
                Some((
                    self.class_call_at(declared, invocation.range, class_q)?,
                    class_q.as_str(),
                ))
            })
            .collect();
        if calls.is_empty() {
            return;
        }
        let hierarchy = build_class_hierarchy(self.result.all_classes.clone());
        let emitted: Vec<Diagnostic> = calls
            .iter()
            .filter_map(|(call, class_q)| self.class_command_diagnostic(call, class_q, &hierarchy))
            .collect();
        self.result.diagnostics.extend(emitted);
    }

    /// Whether `head` at `offset` is the `myclass` that Tcl 9.0 puts in every
    /// object's namespace.
    pub(in crate::analyser) fn calls_own_class(&self, head: &str, offset: u32) -> bool {
        head == tcl_registry::definer::TCLOO_OWN_CLASS_COMMAND
            && self
                .profile
                .effective_tcl_version(None)
                .is_some_and(|version| version >= tcl_dialect::TclVersion::V9_0)
            && self.enclosing_class_at_offset(offset).is_some()
    }

    /// W308 for `myclass method` where every object that can run the enclosing
    /// body has the enclosing class. tclsh 9.0.5: `unknown method "nope": must
    /// be …`.
    pub(super) fn w308_for_own_class(
        &self,
        site: &crate::analyser::state::VarCommandSite,
        hierarchy: &ClassHierarchy,
    ) -> Option<Diagnostic> {
        let method = site.method_name.as_deref()?;
        let head = site.var_name.as_str();
        if self.disabled_diagnostics.contains("W308")
            || !self.calls_own_class(head, site.cmd_span.start())
            || self.recovered_tail_head_is_rebound(head)
            || !Self::method_word_is_literal(method)
            || self.site_in_child_interp(site.cmd_span.start())
        {
            return None;
        }
        let class = self.enclosing_class_at_offset(site.cmd_span.start())?;
        let name = class.qualified_name.as_str();
        let inherited =
            hierarchy.mro_map.iter().any(|(other, order)| {
                other != name && order.iter().any(|ancestor| ancestor == name)
            }) || self
                .workspace_subclass_methods
                .as_ref()
                .is_some_and(|classes| classes.contains_key(name));
        let built_in = self
            .class_definer_grammar(name)?
            .builtin_object_method(method, MethodReach::SelfDispatch)
            .is_some();
        if inherited
            || built_in
            || self.class_object_method_set_open(
                tcl_syntax::naming::key_tail(name),
                class,
                method,
                hierarchy,
            )
            || hierarchy
                .dispatch_provider(name, method, false, MemberSide::ClassObject)
                .is_some()
            || self.class_object_has_method(class, method, hierarchy)
        {
            return None;
        }
        Some(self.w308_with_candidates(
            method,
            name,
            &self.class_object_candidates(class, hierarchy),
            super::W308DiagnosticSite {
                reach: MethodReach::SelfDispatch,
                receiver: ReceiverKind::ClassObject,
                method_span: site.method_span,
                cmd_span: site.cmd_span,
            },
        ))
    }

    /// The call written at `head_span`, when the command it dispatches to is
    /// proved to be the class `class_q` at that point, or declared so with
    /// nothing in the command table against it.
    fn class_call_at(
        &self,
        declared: &DeclaredClasses,
        head_span: tcl_lexer::Span,
        class_q: &str,
    ) -> Option<ClassCall> {
        let binding = self
            .head_identities
            .invocation_at_source("", head_span.start());
        if let Some(target) = binding.proved_target() {
            if target.kind != BindingKind::Class
                || target.command != class_q
                || !target.prepended.is_empty()
            {
                return None;
            }
        } else if binding.may_be_absent || !binding.targets.is_empty() {
            return None;
        } else {
            self.declared_class_at(declared, class_q, head_span.start())?;
        }
        let (command, _) = binding.original_recorded_command()?;
        if command
            .expand_word
            .iter()
            .flatten()
            .take(2)
            .any(|expand| *expand)
        {
            return None;
        }
        let word = command.argv.get(1)?;
        Some(ClassCall {
            head: command.texts.first()?.clone(),
            head_span,
            method: command.texts.get(1)?.clone(),
            method_span: tcl_lexer::Span::new(
                word.span.start() + u32::from(word.content_offset),
                word.span.end(),
            ),
        })
    }

    /// The W308 one call draws, if the class object provably lacks the
    /// method.
    fn class_command_diagnostic(
        &self,
        call: &ClassCall,
        class_q: &str,
        hierarchy: &ClassHierarchy,
    ) -> Option<Diagnostic> {
        let method = call.method.as_str();
        if !Self::method_word_is_literal(method)
            || self.site_in_child_interp(call.head_span.start())
        {
            return None;
        }
        let cd = self.result.all_classes.get(class_q)?;
        let grammar = self.class_definer_grammar(class_q)?;
        if grammar.family != DefinerFamily::TclOo || grammar.dynamic_method_dispatch {
            return None;
        }
        if self.class_object_method_set_open(&call.head, cd, method, hierarchy)
            || self.class_object_has_method(cd, method, hierarchy)
        {
            return None;
        }
        let w308_site = super::W308DiagnosticSite {
            reach: MethodReach::ObjectCommand,
            receiver: ReceiverKind::ClassObject,
            method_span: Some(call.method_span),
            cmd_span: call.head_span,
        };
        // Declared on the class side but unexported (#2604).
        if let Some(why) = self.hidden_method(
            class_q,
            method,
            hierarchy,
            MethodReach::ObjectCommand,
            MemberSide::ClassObject,
        ) {
            return Some(Self::w308_hidden(method, &why, w308_site));
        }
        let candidates = self.class_object_candidates(cd, hierarchy);
        Some(self.w308_with_candidates(method, class_q, &candidates, w308_site))
    }

    /// Whether something this document cannot enumerate may add `method`
    /// (or any method) to `cd`'s class object: an `oo::objdefine` on it, a
    /// class-side mixin, a class-side filter or `unknown`, an unknowable
    /// ancestor (a `classmethod` is inherited), an unreadable metaclass, or a
    /// metaclass that constructs from a bare word.
    fn class_object_method_set_open(
        &self,
        head: &str,
        cd: &ClassDef,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let class_q = cd.qualified_name.as_str();
        let tail = tcl_syntax::naming::key_tail(class_q);
        let unknown = self
            .class_definer_grammar(class_q)
            .and_then(|g| g.unknown_dispatch_method);
        let objdefined = [head, class_q, tail]
            .iter()
            .any(|k| self.objdefined_vars.contains(*k));
        objdefined
            || self.objdefine_unresolved_receiver
            || self.unread_members.may_name(method)
            || !cd.class_object_relations.is_empty()
            || !cd.class_filters.is_empty()
            || cd.class_exports.contains(method)
            || cd.class_unexports.contains(method)
            || unknown.is_some_and(|u| cd.class_methods.contains_key(u))
            || self.method_set_unknowable(cd)
            || self.class_command_constructs_with(class_q, method)
            || self.metaclass_method_set_open(cd, unknown, hierarchy)
    }

    /// Whether the methods `cd`'s user metaclass gives its classes cannot be
    /// enumerated. A registry metaclass (`oo::class`) adds only the
    /// registry's built-ins; a metaclass this document does not define, or
    /// one with an `unknown` or an unknowable MRO, is open.
    fn metaclass_method_set_open(
        &self,
        cd: &ClassDef,
        unknown: Option<&str>,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        if self.definition_grammar(&cd.metaclass).is_some() {
            return false;
        }
        let Some(meta) = self.metaclass_def(&cd.qualified_name) else {
            return true;
        };
        let meta_q = meta.qualified_name.as_str();
        self.method_set_unknowable(meta)
            || unknown.is_some_and(|u| self.metaclass_instance_method(meta_q, u, hierarchy))
    }

    /// Whether `method` is an instance method on `meta_q`'s MRO.
    fn metaclass_instance_method(
        &self,
        meta_q: &str,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        hierarchy.mro_or_self(meta_q).iter().any(|ancestor| {
            self.result
                .all_classes
                .get(ancestor)
                .is_some_and(|a| a.methods.contains_key(method))
        })
    }

    /// Whether `cd`'s class object answers `method`: an exported class-side
    /// method of its own, or a `classmethod` inherited from a superclass (a
    /// plain `self method` is not inherited — tclsh 8.6.18 / 9.0.4: `B make`
    /// fails for `B superclass A`, `A self method make`), a class-object
    /// built-in of its class system, or an instance method of its user
    /// metaclass.
    fn class_object_has_method(
        &self,
        cd: &ClassDef,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let class_q = cd.qualified_name.as_str();
        hierarchy
            .dispatch_provider(class_q, method, true, MemberSide::ClassObject)
            .is_some()
            || self
                .class_definer_grammar(class_q)
                .and_then(|g| g.builtin_object_method(method, MethodReach::ObjectCommand))
                .is_some()
            || self.metaclass_def(class_q).is_some_and(|meta| {
                self.metaclass_instance_method(&meta.qualified_name, method, hierarchy)
            })
    }

    /// The "did you mean…?" pool for a class-object W308: the same three
    /// sources [`Self::class_object_has_method`] accepts.
    fn class_object_candidates(
        &self,
        cd: &ClassDef,
        hierarchy: &ClassHierarchy,
    ) -> BTreeSet<String> {
        let class_q = cd.qualified_name.as_str();
        let mut out = BTreeSet::new();
        for ancestor in hierarchy.mro_or_self(class_q) {
            if let Some(a) = self.result.all_classes.get(&ancestor) {
                out.extend(
                    a.class_methods
                        .iter()
                        .filter(|(_, md)| ancestor == class_q || !md.is_self_method)
                        .map(|(name, _)| name.clone()),
                );
            }
        }
        if let Some(grammar) = self.class_definer_grammar(class_q) {
            out.extend(
                grammar
                    .builtin_object_methods
                    .iter()
                    .filter(|b| {
                        grammar
                            .builtin_object_method(b.name, MethodReach::ObjectCommand)
                            .is_some()
                    })
                    .map(|b| b.name.to_owned()),
            );
        }
        if let Some(meta) = self.metaclass_def(class_q) {
            for ancestor in hierarchy.mro_or_self(&meta.qualified_name) {
                if let Some(a) = self.result.all_classes.get(&ancestor) {
                    out.extend(a.methods.keys().cloned());
                }
            }
        }
        out
    }
}
