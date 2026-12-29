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
use crate::object_types::method_result_classes;
use crate::value_shapes::parse_command_substitution_with_config;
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
    /// typed as an instance of a live class, `[…] m …` on the object that a
    /// nested call returns, or `Cls m …` on a live class object (constructors
    /// are typed by `cmd_head_return_type` first).
    pub(super) fn method_call_result(
        &self,
        (head, args, off): (&str, &[&str], u32),
        registry: &tcl_registry::CommandRegistry,
        all_object_types: &HashMap<String, HashSet<String>>,
        hierarchy: Option<&ClassHierarchy>,
    ) -> MethodCallResult {
        let Some(method) = args.first().copied() else {
            return MethodCallResult::NotAMethodCall;
        };
        let (receivers, bucket) = if head.starts_with('$') {
            let classes = self.variable_receiver_classes(head, off, all_object_types);
            (classes, MethodBucket::Instance)
        } else if let Some((inner, words)) =
            parse_command_substitution_with_config(head, self.lexer_config())
        {
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            let made = self.cmd_head_return_type(&inner, &words, off, registry);
            let class = match made.class_name() {
                Some(class) => self.canonicalise_class_name(class),
                None => {
                    let inner = (inner.as_str(), words.as_slice(), off);
                    match self.method_call_result(inner, registry, all_object_types, hierarchy) {
                        MethodCallResult::Object(class) => class,
                        other => return other,
                    }
                }
            };
            (HashSet::from([class]), MethodBucket::Instance)
        } else {
            let class_q = self.canonicalise_class_name(head);
            let live =
                self.class_live_for_call(&class_q, off) || self.class_live_for_call(head, off);
            (
                live.then_some(class_q).into_iter().collect(),
                MethodBucket::Class,
            )
        };
        if receivers.is_empty() {
            return MethodCallResult::NotAMethodCall;
        }
        let Some(hierarchy) = hierarchy else {
            return MethodCallResult::Unknown;
        };
        let mut result: Option<String> = None;
        for receiver in &receivers {
            let classes = method_result_classes(
                &self.result.object_handle_facts,
                hierarchy,
                (receiver, bucket),
                method,
            );
            let mut classes = classes.into_iter();
            let (Some(class), None) = (classes.next(), classes.next()) else {
                return MethodCallResult::Unknown;
            };
            // The method runs at the call, so the class must be live there.
            if !self.class_live_by_name_for_call(&class, off)
                || result.as_ref().is_some_and(|other| *other != class)
            {
                return MethodCallResult::Unknown;
            }
            result = Some(class);
        }
        result.map_or(MethodCallResult::Unknown, MethodCallResult::Object)
    }

    /// The live classes of a `$var` receiver. Only one whole scalar reference
    /// names a typed receiver.
    fn variable_receiver_classes(
        &self,
        head: &str,
        off: u32,
        all_object_types: &HashMap<String, HashSet<String>>,
    ) -> HashSet<String> {
        let Some(var) = tcl_lexer::whole_var_ref(head, self.lexer_config())
            .filter(|extent| extent.index.is_none())
            .map(|extent| extent.name_in(head))
        else {
            return HashSet::new();
        };
        all_object_types
            .get(var)
            .into_iter()
            .chain(self.result.object_handle_facts.classes_in_scope(off, var))
            .flatten()
            .filter(|cls| self.class_live_by_name_for_call(cls, off))
            .map(|cls| self.canonicalise_class_name(cls))
            .collect()
    }
}
