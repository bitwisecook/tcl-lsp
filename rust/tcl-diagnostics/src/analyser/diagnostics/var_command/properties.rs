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

//! The option words of a property accessor call — `$o configure -name ?value?`
//! on a Tcl 9 `oo::configurable` class (#2608).
//!
//! The accessor method comes from the registry
//! ([`ClassHierarchy::is_property_accessor`]); the property set is every
//! `property` declared on the class's MRO, mixins included. tclsh 9.0.4 and
//! 9.1 resolve each option by unique prefix against the readable properties
//! (one word: a read) or the writable ones (pairs: writes, in order, up to
//! the first failure), and fail with:
//!
//! ```text
//! bad property "-nope": must be -size
//! ambiguous property "-si": must be -sit or -size
//! property "-a" is read only
//! property "-b" is write only
//! ```

use std::collections::{BTreeSet, HashSet};
use std::ops::Bound;

use tcl_core_types::DiagCode;
use tcl_registry::definer::resolve_tcloo_property_kind;

use super::receiver_facts::ReceiverFacts;
use crate::analyser::class_hierarchy::ClassHierarchy;
use crate::analyser::state::{Analyser, VarCommandSite};
use crate::analyser::types::{Diagnostic, Severity};
use tcl_model::class_def::MixinSlot;

/// A class's property options, as `-name`, sorted, by the directions they allow.
#[derive(Default)]
pub(super) struct PropertyOptions {
    readable: BTreeSet<String>,
    writable: BTreeSet<String>,
    read_only: BTreeSet<String>,
    write_only: BTreeSet<String>,
}

/// How an option word resolves against a list of options.
enum Resolution {
    Found,
    Ambiguous,
    Missing,
}

fn resolve(word: &str, options: &BTreeSet<String>) -> Resolution {
    if options.contains(word) {
        return Resolution::Found;
    }
    if word.is_empty() {
        return Resolution::Missing;
    }
    match options
        .range::<str, _>((Bound::Included(word), Bound::Unbounded))
        .take_while(|option| option.starts_with(word))
        .take(2)
        .count()
    {
        0 => Resolution::Missing,
        1 => Resolution::Found,
        _ => Resolution::Ambiguous,
    }
}

/// `-a`, `-a or -b`, `-a, -b, or -c` — `Tcl_GetIndexFromObj`'s list.
fn must_be(options: &[&str]) -> String {
    match options {
        [] => String::new(),
        [one] => (*one).to_string(),
        [a, b] => format!("{a} or {b}"),
        [init @ .., last] => format!("{}, or {last}", init.join(", ")),
    }
}

impl Analyser {
    /// W127 / W145 for a property option the class does not accept in the
    /// direction the call uses it.
    ///
    /// Abstains on a receiver whose class is not exactly one, a method set
    /// the document cannot enumerate (external ancestors, filters,
    /// reflective members), a user-written method named like the accessor
    /// that can run first ([`Self::written_method_may_run`]),
    /// an `oo::objdefine`d receiver (it can add per-object properties), a
    /// property whose kind is not literal, a `{*}` or substituted option
    /// word, and an odd number of words past the first (that is the
    /// accessor's own `wrong # args`).
    pub(super) fn property_option_diagnostic(
        &self,
        site: &VarCommandSite,
        class_q: &str,
        hierarchy: &ClassHierarchy,
        facts: &ReceiverFacts<'_>,
    ) -> Option<Diagnostic> {
        let method = site.method_name.as_deref()?;
        if site.has_expand || self.objdefined_vars.contains(&site.var_name) {
            return None;
        }
        let class_def = self.result.all_classes.get(class_q)?;
        let registry = self
            .registry
            .as_deref()
            .map(tcl_registry::CommandRegistry::facts);
        if !hierarchy.is_property_accessor(registry, class_q, method)
            || self.method_set_unknowable(class_def)
            || !self.property_accessor_available(class_q, method, hierarchy)
            || self.written_method_may_run(class_q, method, hierarchy)
        {
            return None;
        }
        let props = facts.properties(class_q, || self.declared_properties(class_q, hierarchy))?;
        let (command, _) = self
            .head_identities
            .invocation_at_source("", site.cmd_span.start())
            .original_recorded_command()?;
        let words: Vec<(&str, tcl_lexer::Span)> = command
            .texts
            .iter()
            .zip(&command.argv)
            .skip(2)
            .map(|(text, token)| {
                let start = token.span.start() + u32::from(token.content_offset);
                (text.as_str(), tcl_lexer::Span::new(start, token.span.end()))
            })
            .collect();
        if words.iter().any(|(w, _)| w.contains(['$', '[', '\\'])) {
            return None;
        }
        let pairs: Vec<((&str, tcl_lexer::Span), bool)> = match words.len() {
            1 => vec![(words[0], false)],
            n if n > 0 && n % 2 == 0 => words.iter().step_by(2).map(|w| (*w, true)).collect(),
            _ => return None,
        };
        pairs.into_iter().find_map(|((word, span), write)| {
            Self::property_word_diagnostic(&props, class_q, (word, span), write)
        })
    }

    /// Whether a metaclass on `class_q`'s MRO that generates `method` from
    /// properties is available in the active dialect. `oo::configurable` is
    /// Tcl 9.0+, so under 8.6 its class never exists and the call is not a
    /// property accessor at all (the definer's own W002 covers it).
    fn property_accessor_available(
        &self,
        class_q: &str,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        hierarchy
            .mro_or_self(class_q)
            .iter()
            .any(|ancestor| self.generates_accessor(ancestor, method))
    }

    /// Whether `class_q`'s own metaclass generates `method` and is available
    /// in the active dialect.
    fn generates_accessor(&self, class_q: &str, method: &str) -> bool {
        self.result.all_classes.get(class_q).is_some_and(|cd| {
            self.definition_grammar(&cd.metaclass)
                .is_some_and(|g| g.property_accessor_methods.contains(&method))
                && !self.command_dialect_disabled(&cd.metaclass)
        })
    }

    /// Whether a user-written `method` can run instead of the generated
    /// accessor (C7).
    ///
    /// The definer supplies the accessor through a mixin it installs on each
    /// class it creates, and class mixins precede every class's own methods
    /// in the call chain, so a `configure` written on the class, a
    /// superclass or a plain subclass never runs. tclsh 9.0.5 and 9.1.0:
    /// `info object call $o configure` lists
    /// `::oo::configuresupport::configurable` first, and `$o configure -zz 1`
    /// still fails with `bad property "-zz"`. A provider reached through a
    /// mixin can run first, and so can any provider once a generating class's
    /// mixin slot was written (`mixin N` replaces the support mixin and
    /// `mixin -clear` removes it), so both abstain.
    fn written_method_may_run(
        &self,
        class_q: &str,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let Some(provider) = hierarchy.method_target(class_q, method) else {
            return false;
        };
        let on_spine = hierarchy
            .spine_map
            .get(class_q)
            .is_some_and(|spine| spine.iter().any(|c| c == provider));
        !on_spine
            || !hierarchy.mro_or_self(class_q).iter().any(|ancestor| {
                self.generates_accessor(ancestor, method)
                    && self
                        .result
                        .all_classes
                        .get(ancestor)
                        .is_some_and(|cd| cd.mixin_slot == MixinSlot::AsCreated)
            })
    }

    /// Every property on `class_q`'s MRO, or `None` when one cannot be read.
    fn declared_properties(
        &self,
        class_q: &str,
        hierarchy: &ClassHierarchy,
    ) -> Option<PropertyOptions> {
        let mut seen = HashSet::new();
        let mut options = PropertyOptions::default();
        for ancestor in hierarchy.mro_or_self(class_q) {
            let Some(cd) = self.result.all_classes.get(&ancestor) else {
                continue;
            };
            for p in cd.properties.values() {
                if p.name.contains(['$', '[', '\\']) {
                    return None;
                }
                let kind = resolve_tcloo_property_kind(p.kind.as_bytes()).ok()?;
                if !seen.insert(p.name.as_str()) {
                    continue;
                }
                let option = format!("-{}", p.name);
                if kind.is_readable() {
                    options.readable.insert(option.clone());
                } else {
                    options.write_only.insert(option.clone());
                }
                if kind.is_writable() {
                    options.writable.insert(option);
                } else {
                    options.read_only.insert(option);
                }
            }
        }
        (!seen.is_empty()).then_some(options)
    }

    fn property_word_diagnostic(
        props: &PropertyOptions,
        class_q: &str,
        (word, span): (&str, tcl_lexer::Span),
        write: bool,
    ) -> Option<Diagnostic> {
        let (wanted, other) = if write {
            (&props.writable, &props.read_only)
        } else {
            (&props.readable, &props.write_only)
        };
        let expected = || {
            if wanted.is_empty() {
                format!(
                    "class '{class_q}' has no {} properties",
                    if write { "writable" } else { "readable" }
                )
            } else {
                let wanted: Vec<&str> = wanted.iter().map(String::as_str).collect();
                format!("must be {}", must_be(&wanted))
            }
        };
        let (code, message) = match resolve(word, wanted) {
            Resolution::Found => return None,
            _ if matches!(resolve(word, other), Resolution::Found) => (
                DiagCode::W127,
                format!(
                    "Property '{word}' of class '{class_q}' is {}",
                    if write { "read only" } else { "write only" }
                ),
            ),
            Resolution::Ambiguous => (
                DiagCode::W145,
                format!(
                    "Ambiguous property '{word}' for class '{class_q}'; {}",
                    expected()
                ),
            ),
            Resolution::Missing => (
                DiagCode::W127,
                format!(
                    "Unknown property '{word}' for class '{class_q}'; {}",
                    expected()
                ),
            ),
        };
        Some(Diagnostic::new(code, span, message, Severity::Warning))
    }
}
