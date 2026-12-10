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

//! `[[C make] m]`, `[[$o next] m]` and `[{*}[callback m] …]`: command
//! substitution heads that are method calls or built command prefixes
//! (#2609).
//!
//! W307 is about a head the analyser cannot see through. A method call's
//! result is not that: the method is known, so its result is typed from the
//! method's own `return`s when every one manufactures an instance of a known
//! class, and otherwise the head is left alone rather than reported. A
//! `{*}`-expanded call to a command the registry says builds a command
//! prefix (`callback`, `list`, `namespace code`) splices a resolvable call.

use std::collections::{HashMap, HashSet};

use crate::analyser::class_hierarchy::{ClassHierarchy, MethodBucket};
use crate::analyser::state::{Analyser, CmdCommandSite};
use tcl_registry::Traits;

/// What a `[head word …]` substitution is, when it calls a method.
pub(super) enum MethodCallResult {
    /// Not a method call on a known receiver.
    NotAMethodCall,
    /// A method call whose result type is not known.
    Unknown,
    /// A method call returning an instance of this class.
    Object(String),
}

impl Analyser {
    /// Whether the site's head is `{*}[cmd …]` and the registry says `cmd`
    /// builds (or wraps) a command prefix, so the spliced words are a call
    /// to a known target, not a computed command name.
    pub(super) fn expanded_head_builds_prefix(
        site: &CmdCommandSite,
        head: &str,
        args: &[&str],
        registry: &tcl_registry::CommandRegistry,
    ) -> bool {
        site.head_expanded
            && registry.call_traits(head, args).intersects(
                Traits::BUILDS_COMMAND_PREFIX
                    | Traits::BUILDS_SELF_METHOD_PREFIX
                    | Traits::WRAPS_COMMAND_PREFIX,
            )
    }

    /// Classify `[head args…]` as a method call: `$var m …` on a variable
    /// typed as an instance of a live class, or `Cls m …` on a live class
    /// object (constructors are typed by `cmd_head_return_type` first).
    pub(super) fn method_call_result(
        &self,
        (head, args, off): (&str, &[&str], u32),
        cu: &crate::compilation_unit::CompilationUnit,
        all_object_types: &HashMap<String, HashSet<String>>,
        hierarchy: Option<&ClassHierarchy>,
    ) -> MethodCallResult {
        let Some(method) = args.first().copied() else {
            return MethodCallResult::NotAMethodCall;
        };
        if head.starts_with('$') {
            // Only one whole scalar reference names a typed receiver.
            let Some(var) = tcl_lexer::whole_var_ref(head, self.lexer_config())
                .filter(|extent| extent.index.is_none())
                .map(|extent| extent.name_in(head))
            else {
                return MethodCallResult::NotAMethodCall;
            };
            let classes: HashSet<String> = all_object_types
                .get(var)
                .into_iter()
                .chain(self.result.object_handle_facts.classes_in_scope(off, var))
                .flatten()
                .filter(|cls| self.class_live_by_name_for_call(cls, off))
                .map(|cls| self.canonicalise_class_name(cls))
                .collect();
            if classes.is_empty() {
                return MethodCallResult::NotAMethodCall;
            }
            let mut result = None;
            for class_q in &classes {
                let typed = hierarchy.and_then(|h| {
                    let (provider, _) =
                        h.dispatch_provider(class_q, method, true, MethodBucket::Instance)?;
                    self.method_returned_class(cu, (provider, method), None, off)
                });
                match (typed, &result) {
                    (None, _) => return MethodCallResult::Unknown,
                    (Some(t), None) => result = Some(t),
                    (Some(t), Some(prev)) if t != *prev => return MethodCallResult::Unknown,
                    (Some(_), Some(_)) => {}
                }
            }
            return result.map_or(MethodCallResult::Unknown, MethodCallResult::Object);
        }
        let class_q = self.canonicalise_class_name(head);
        if !(self.class_live_for_call(&class_q, off) || self.class_live_for_call(head, off)) {
            return MethodCallResult::NotAMethodCall;
        }
        hierarchy
            .and_then(|h| {
                let (provider, _) =
                    h.dispatch_provider(&class_q, method, true, MethodBucket::Class)?;
                self.method_returned_class(cu, (provider, method), Some(&class_q), off)
            })
            .map_or(MethodCallResult::Unknown, MethodCallResult::Object)
    }

    /// The class every `return` of `provider`'s method `method` produces an
    /// instance of: `[Cls new]` / `[Cls create name]` for a live class, or —
    /// in a class-side method, where `my` is the receiving class object
    /// `receiver_class` — `[my new]` / `[my create name]`. `None` when any
    /// return is anything else, the returns disagree, or the method was
    /// redefined (which body runs is not known). `off` is the call site.
    fn method_returned_class(
        &self,
        cu: &crate::compilation_unit::CompilationUnit,
        (provider, method): (&str, &str),
        receiver_class: Option<&str>,
        off: u32,
    ) -> Option<String> {
        let key = format!("{provider}::{method}");
        let def = cu.ir_module.methods.get(&key)?;
        let class_side = def.kind == crate::ir::MethodKind::ClassMethod;
        if class_side != receiver_class.is_some()
            || cu.ir_module.redefined_methods.contains_key(&key)
        {
            return None;
        }
        let fu = cu.methods.get(&key)?;
        let returns = super::return_values_of(&fu.cfg);
        let mut out: Option<String> = None;
        if returns.is_empty() {
            return None;
        }
        for rv in &returns {
            let (head, words) = crate::value_shapes::parse_command_substitution_with_config(
                rv.trim(),
                self.lexer_config(),
            )?;
            let word = words.first()?;
            let class_q = if self.head_is_self_dispatch_keyword(&head) {
                receiver_class?.to_string()
            } else {
                // The method runs at the call, so the class must be live
                // there.
                let q = self.canonicalise_class_name(&head);
                if !(self.class_live_for_call(&q, off) || self.class_live_for_call(&head, off)) {
                    return None;
                }
                q
            };
            if !self.class_command_constructs_with(&class_q, word) {
                return None;
            }
            match &out {
                None => out = Some(class_q),
                Some(prev) if *prev != class_q => return None,
                Some(_) => {}
            }
        }
        out
    }
}
