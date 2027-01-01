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

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::analyser::class_hierarchy::{ClassHierarchy, MethodBucket};
use crate::analyser::state::{Analyser, DispatchReceiver, ReceiverKind, VarCommandSite};
use crate::analyser::types::{ClassDef, Diagnostic};
use tcl_registry::Traits;
use tcl_registry::definer::{DefinerFamily, MethodReach};

impl Analyser {
    /// W308 for every recorded `Cls method` candidate whose head resolves,
    /// at its own call position, to a `TclOO` class this document defines.
    pub(in crate::analyser::diagnostics) fn emit_class_command_diagnostics(
        &mut self,
        hierarchy: Option<&ClassHierarchy>,
    ) {
        let Some(hierarchy) = hierarchy else {
            return;
        };
        if self.disabled_diagnostics.contains("W308") {
            return;
        }
        let sites = std::mem::take(&mut self.class_command_sites);
        // A head bound to an instance by `Meta create K` is already checked
        // as an instance dispatch; never judge the same call twice.
        let instance_heads: HashSet<u32> = self
            .var_command_sites
            .iter()
            .filter(|s| s.receiver == DispatchReceiver::InstanceCommand)
            .map(|s| s.cmd_span.start())
            .collect();
        let mut resolved: HashMap<u32, &str> = HashMap::new();
        for inv in &self.result.command_invocations {
            if inv.indirect || inv.callback_arity.is_some() || !inv.resolved_user_definition {
                continue;
            }
            if let Some(q) = inv.resolved_qualified_name.as_deref() {
                resolved.entry(inv.range.start()).or_insert(q);
            }
        }
        let emitted: Vec<Diagnostic> = sites
            .iter()
            .filter(|site| !instance_heads.contains(&site.cmd_span.start()))
            .filter_map(|site| {
                let class_q = resolved.get(&site.cmd_span.start())?;
                self.class_command_diagnostic(site, class_q, hierarchy)
            })
            .collect();
        self.result.diagnostics.extend(emitted);
        self.class_command_sites = sites;
    }

    /// The W308 one `Cls method` site draws, if `class_q` is a live,
    /// unshadowed `TclOO` class at the call and its class object provably
    /// lacks the method.
    fn class_command_diagnostic(
        &self,
        site: &VarCommandSite,
        class_q: &str,
        hierarchy: &ClassHierarchy,
    ) -> Option<Diagnostic> {
        let method = site.method_name.as_deref()?;
        let off = site.cmd_span.start();
        if !Self::method_word_is_literal(method) || self.site_in_child_interp(off) {
            return None;
        }
        let cd = self.result.all_classes.get(class_q)?;
        // The command must be the class itself here: no proc of that name,
        // no alias / rename / deletion touching it, created before a
        // load-time call (a call in a body runs later).
        if self.command_name_disturbed(class_q)
            || self.command_name_disturbed(&site.var_name)
            || !self.class_live_for_call(class_q, off)
            || (!self.result.offset_is_inside_any_definition_body(off)
                && cd.name_span.start() >= off)
        {
            return None;
        }
        let grammar = self.class_definer_grammar(class_q)?;
        if grammar.family != DefinerFamily::TclOo || grammar.dynamic_method_dispatch {
            return None;
        }
        if self.class_object_method_set_open(&site.var_name, cd, method, hierarchy) {
            return None;
        }
        if self.class_object_has_method(cd, method, hierarchy) {
            return self.class_method_arity(site, class_q, method, hierarchy);
        }
        let w308_site = super::W308DiagnosticSite {
            reach: MethodReach::ObjectCommand,
            receiver: ReceiverKind::ClassObject,
            method_span: site.method_span,
            cmd_span: site.cmd_span,
        };
        // Declared on the class side but unexported (#2604).
        if let Some(why) = self.hidden_method(
            class_q,
            method,
            hierarchy,
            MethodReach::ObjectCommand,
            MethodBucket::Class,
        ) {
            return Some(Self::w308_hidden(method, &why, w308_site));
        }
        let candidates = self.class_object_candidates(cd, hierarchy);
        Some(Self::w308_with_candidates(
            method,
            class_q,
            &candidates,
            w308_site,
        ))
    }

    /// E002 / E003 for a call of a `classmethod` or `self method`.
    fn class_method_arity(
        &self,
        site: &VarCommandSite,
        class_q: &str,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> Option<Diagnostic> {
        if site.has_expand {
            return None;
        }
        let (provider, _) =
            hierarchy.dispatch_provider(class_q, method, true, MethodBucket::Class)?;
        let definition = (self.result.all_classes.get(provider)?)
            .class_methods
            .get(method)
            .filter(|definition| definition.forward_target.is_none())
            .filter(|_| {
                // `self forward` may have replaced it since.
                !(hierarchy.mro_or_self(class_q).iter())
                    .filter_map(|name| self.result.all_classes.get(name))
                    .any(|class| class.class_forwards.iter().any(|name| name == method))
                    && self.objdefined_vars.is_empty()
                    && !self.objdefine_unresolved_receiver
                    && self.methods_are_settled(class_q, hierarchy)
            })?;
        super::super::validity::arity_verdict(
            &format!("{} {method}", site.var_name),
            definition.arity(),
            site.argc.saturating_sub(1),
            false,
            site.cmd_span,
            None,
            None,
        )
    }

    /// Whether something this document cannot enumerate may add `method`
    /// (or any method) to `cd`'s class object: an `oo::objdefine` on it, a
    /// class-side mixin, a class-side filter or `unknown`, an unknowable
    /// ancestor (a `classmethod` is inherited), an unreadable metaclass, or a
    /// metaclass that constructs from a bare word.
    pub(super) fn class_object_method_set_open(
        &self,
        written: &str,
        cd: &ClassDef,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let class_q = cd.qualified_name.as_str();
        let tail = crate::naming::key_tail(class_q);
        let unknown = self
            .class_definer_grammar(class_q)
            .and_then(|g| g.unknown_dispatch_method);
        let objdefined = [written, class_q, tail]
            .iter()
            .any(|k| self.objdefined_vars.contains(*k));
        objdefined
            || self.objdefine_unresolved_receiver
            || self.defined_through_a_variable(class_q, method, unknown)
            || self.unseen_definition_may_add(super::Receivers::Class(class_q), method, hierarchy)
            || !cd.class_object_relations.is_empty()
            || !cd.class_filters.is_empty()
            || cd.class_exports.contains(method)
            || cd.class_unexports.contains(method)
                && !cd.class_forwards.iter().any(|name| name == method)
            || unknown.is_some_and(|u| cd.class_methods.contains_key(u))
            || self.method_set_unknowable(
                class_q,
                Some(hierarchy),
                tcl_registry::definer::MethodReach::SelfDispatch,
            )
            || !self.refuses_to_name_an_instance(cd, method)
                && self.class_command_constructs_with(class_q, method)
            || self.metaclass_method_set_open(cd, unknown, hierarchy)
    }

    /// Whether an `oo::objdefine $c …` whose `$c` is known to hold `class` may
    /// give the class object `method`.
    fn defined_through_a_variable(
        &self,
        class: &str,
        method: &str,
        fallback: Option<&str>,
    ) -> bool {
        [class, crate::naming::key_tail(class)]
            .iter()
            .filter_map(|name| self.result.object_member_state.get(*name))
            .flatten()
            .any(|state| {
                state.members_unread
                    || std::iter::once(method).chain(fallback).any(|name| {
                        state.methods.contains_key(name) || state.exports.contains(name)
                    })
            })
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
        if super::super::validity::is_tcloo_metaclass(self.registry.as_deref(), &cd.metaclass) {
            return false;
        }
        let Some(meta) = self.metaclass_def(&cd.qualified_name) else {
            return true;
        };
        let meta_q = meta.qualified_name.as_str();
        self.method_set_unknowable(
            meta_q,
            Some(hierarchy),
            tcl_registry::definer::MethodReach::SelfDispatch,
        ) || unknown.is_some_and(|u| self.metaclass_instance_method(meta_q, u, hierarchy))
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
    pub(super) fn class_object_has_method(
        &self,
        cd: &ClassDef,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let class_q = cd.qualified_name.as_str();
        hierarchy
            .dispatch_provider(class_q, method, true, MethodBucket::Class)
            .is_some()
            || self.forwards_publicly(cd, method)
            || !self.refuses_to_name_an_instance(cd, method)
                && self
                    .class_definer_grammar(class_q)
                    .and_then(|g| g.builtin_object_method(method, MethodReach::ObjectCommand))
                    .is_some()
            || self.metaclass_def(class_q).is_some_and(|meta| {
                self.metaclass_instance_method(&meta.qualified_name, method, hierarchy)
            })
    }

    /// Whether `self forward` gave `cd` itself an exported `method`.
    fn forwards_publicly(&self, cd: &ClassDef, method: &str) -> bool {
        let is_public = || {
            self.class_definer_grammar(&cd.qualified_name)
                .is_some_and(|grammar| grammar.member_default_exported(method))
        };
        cd.class_forwards.iter().any(|name| name == method)
            && !cd.class_unexports.contains(method)
            && (cd.class_exports.contains(method) || is_public())
    }

    /// Whether `method` is a constructor with a name, which the metaclass of
    /// `cd` hides: `create` on an `oo::singleton`.
    fn refuses_to_name_an_instance(&self, cd: &ClassDef, method: &str) -> bool {
        self.registry
            .as_deref()
            .and_then(|registry| registry.get(&cd.metaclass))
            .filter(|spec| spec.traits.contains(Traits::SINGLETON_CLASS_FACTORY))
            .and_then(|spec| spec.definition_body?.manufacturer(method))
            .is_some_and(|manufacturer| manufacturer.names_instance_at.is_some())
            && !self.definitions_may_change_unseen()
    }

    /// The "did you mean…?" pool for a class-object W308: the same three
    /// sources [`Self::class_object_has_method`] accepts.
    pub(super) fn class_object_candidates(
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
                        !self.refuses_to_name_an_instance(cd, b.name)
                            && grammar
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

    /// Whether this document renames, aliases, deletes or defines a proc
    /// over the command `name` anywhere — the order-independent "the head may
    /// not be what it looks like" test, shared with the self-dispatch
    /// keyword check.
    pub(super) fn command_name_disturbed(&self, name: &str) -> bool {
        let bare = name.trim_start_matches("::");
        let qualified = format!("::{bare}");
        [bare, qualified.as_str()].iter().any(|n| {
            self.command_aliases.contains_key(*n)
                || self.renamed_commands.contains_key(*n)
                || self.renamed_commands.values().any(|old| old == *n)
                || self.deleted_commands.contains_key(*n)
                || self.result.all_procs.contains_key(*n)
        })
    }
}
