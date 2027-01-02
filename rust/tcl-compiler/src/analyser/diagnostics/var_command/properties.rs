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

use std::collections::HashSet;

use tcl_core_types::DiagCode;
use tcl_registry::commands::tcl::TclOoPropertyKind;

use crate::analyser::class_hierarchy::ClassHierarchy;
use crate::analyser::state::{Analyser, VarCommandSite};
use crate::analyser::types::{Diagnostic, MixinSlot, Severity};

/// One declared property, as `-name`, and the directions it allows.
struct Property {
    option: String,
    readable: bool,
    writable: bool,
}

/// How an option word resolves against a list of options.
enum Resolution {
    Found,
    Ambiguous,
    Missing,
}

fn resolve(word: &str, options: &[&str]) -> Resolution {
    if options.contains(&word) {
        return Resolution::Found;
    }
    match options
        .iter()
        .filter(|o| !word.is_empty() && o.starts_with(word))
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
        classes: &HashSet<String>,
        hierarchy: Option<&ClassHierarchy>,
        objdefined_vars: &HashSet<String>,
    ) -> Option<Diagnostic> {
        let hierarchy = hierarchy?;
        let method = site.method_name.as_deref()?;
        if site.has_expand || objdefined_vars.contains(&site.var_name) {
            return None;
        }
        let mut classes = classes.iter();
        let (Some(class), None) = (classes.next(), classes.next()) else {
            return None;
        };
        let class_q = self.canonicalise_class_name(class);
        self.class_property_diagnostic(&site.arg_words, (&class_q, method), hierarchy)
    }

    /// Whether `OBJECT method -name` on an object of `class_q` reads the
    /// variable `name` of the object, with no code of the program between.
    pub(in crate::analyser::diagnostics) fn reads_a_plain_property(
        &self,
        class_q: &str,
        (method, name): (&str, &str),
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let reach = tcl_registry::definer::MethodReach::SelfDispatch;
        if !hierarchy.is_property_accessor(self.registry.as_deref(), class_q, method)
            || self.method_set_unknowable(class_q, Some(hierarchy), reach)
            || !self.property_accessor_available(class_q, method, hierarchy)
            || self.written_method_may_run(class_q, method, hierarchy)
            || self.is_created_twice(class_q, hierarchy)
            || self.unread_definition_may_add([class_q], method, hierarchy)
        {
            return false;
        }
        let declared: Vec<_> = (hierarchy.mro_or_self(class_q).iter())
            .filter_map(|class| self.result.all_classes.get(class)?.properties.get(name))
            .collect();
        matches!(declared.as_slice(), [property] if !property.has_getter && !property.has_setter)
            && self
                .declared_properties(class_q, hierarchy)
                .is_some_and(|all| {
                    (all.iter())
                        .any(|one| one.readable && one.option.strip_prefix('-') == Some(name))
                })
    }

    /// [`Self::property_option_diagnostic`] for the words after `method` in a
    /// call on a new object of `class_q`.
    pub(super) fn class_property_diagnostic(
        &self,
        words: &[(String, tcl_lexer::Span)],
        (class_q, method): (&str, &str),
        hierarchy: &ClassHierarchy,
    ) -> Option<Diagnostic> {
        if words.is_empty()
            || !hierarchy.is_property_accessor(self.registry.as_deref(), class_q, method)
            || self.method_set_unknowable(
                class_q,
                Some(hierarchy),
                tcl_registry::definer::MethodReach::SelfDispatch,
            )
            || !self.property_accessor_available(class_q, method, hierarchy)
            || self.written_method_may_run(class_q, method, hierarchy)
            || self.is_created_twice(class_q, hierarchy)
        {
            return None;
        }
        let props = self.declared_properties(class_q, hierarchy)?;
        if words
            .iter()
            .any(|(w, _)| w.contains(['$', '[', '\\']) || w.starts_with("{*}"))
        {
            return None;
        }
        let pairs: Vec<(&(String, tcl_lexer::Span), bool)> = match words.len() {
            1 => vec![(&words[0], false)],
            n if n % 2 == 0 => words.iter().step_by(2).map(|w| (w, true)).collect(),
            _ => return None,
        };
        pairs.into_iter().find_map(|((word, span), write)| {
            let unread = hierarchy.mro_or_self(class_q).iter().any(|class| {
                self.unread_code_may_define_member(class, word.trim_start_matches('-'))
            });
            Self::property_word_diagnostic(&props, class_q, (word, *span), write)
                .filter(|_| !unread)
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
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        self.result.all_classes.get(class_q).is_some_and(|cd| {
            registry
                .get(&cd.metaclass)
                .and_then(|spec| spec.definition_body)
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
    /// still fails with `bad property "-zz"`. A mixin appended to a generating
    /// class comes after the support mixin, so its `configure` never runs on
    /// that class's instances either, unless a superclass generates the
    /// accessor too: a mixin met twice runs at its last place in the chain, so
    /// the inherited support mixin then follows the appended one (`info object
    /// call` lists `::M` first). Any other provider reached through a
    /// mixin can run first, and so can every provider once the slot lost the
    /// support mixin (`mixin N` replaces it, `mixin -clear` removes it), so
    /// both abstain.
    fn written_method_may_run(
        &self,
        class_q: &str,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let Some(provider) = hierarchy.method_target(class_q, method) else {
            return false;
        };
        let slot = |class: &str| self.result.all_classes.get(class).map(|cd| cd.mixin_slot);
        let mro = hierarchy.mro_or_self(class_q);
        let inherits_support = mro
            .iter()
            .any(|ancestor| ancestor != class_q && self.generates_accessor(ancestor, method));
        if !inherits_support
            && self.generates_accessor(class_q, method)
            && slot(class_q) == Some(MixinSlot::AsCreated)
        {
            return false;
        }
        let on_spine = hierarchy
            .spine_map
            .get(class_q)
            .is_some_and(|spine| spine.iter().any(|c| c == provider));
        !on_spine
            || !mro.iter().any(|ancestor| {
                self.generates_accessor(ancestor, method)
                    && slot(ancestor).is_some_and(|slot| slot != MixinSlot::Written)
            })
    }

    /// Every property on `class_q`'s MRO, or `None` when one cannot be read.
    fn declared_properties(
        &self,
        class_q: &str,
        hierarchy: &ClassHierarchy,
    ) -> Option<Vec<Property>> {
        let mut out: Vec<Property> = Vec::new();
        for ancestor in hierarchy.mro_or_self(class_q) {
            let Some(cd) = self.result.all_classes.get(&ancestor) else {
                continue;
            };
            for p in cd.properties.values() {
                if p.name.contains(['$', '[', '\\']) {
                    return None;
                }
                let kind = TclOoPropertyKind::from_spelling(&p.kind)?;
                let (readable, writable) = (kind.is_readable(), kind.is_writable());
                let option = format!("-{}", p.name);
                if !out.iter().any(|q| q.option == option) {
                    out.push(Property {
                        option,
                        readable,
                        writable,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.option.cmp(&b.option));
        (!out.is_empty()).then_some(out)
    }

    fn property_word_diagnostic(
        props: &[Property],
        class_q: &str,
        (word, span): (&str, tcl_lexer::Span),
        write: bool,
    ) -> Option<Diagnostic> {
        let wanted: Vec<&str> = props
            .iter()
            .filter(|p| if write { p.writable } else { p.readable })
            .map(|p| p.option.as_str())
            .collect();
        let other: Vec<&str> = props
            .iter()
            .filter(|p| if write { !p.writable } else { !p.readable })
            .map(|p| p.option.as_str())
            .collect();
        let expected = if wanted.is_empty() {
            format!(
                "class '{class_q}' has no {} properties",
                if write { "writable" } else { "readable" }
            )
        } else {
            format!("must be {}", must_be(&wanted))
        };
        let (code, message) = match resolve(word, &wanted) {
            Resolution::Found => return None,
            _ if matches!(resolve(word, &other), Resolution::Found) => (
                DiagCode::W127,
                format!(
                    "Property '{word}' of class '{class_q}' is {}",
                    if write { "read only" } else { "write only" }
                ),
            ),
            Resolution::Ambiguous => (
                DiagCode::W145,
                format!("Ambiguous property '{word}' for class '{class_q}'; {expected}"),
            ),
            Resolution::Missing => (
                DiagCode::W127,
                format!("Unknown property '{word}' for class '{class_q}'; {expected}"),
            ),
        };
        Some(Diagnostic::new(code, span, message, Severity::Warning))
    }

    /// The words after the method word of the call whose head starts at
    /// `start`; none when `{*}` hides how many there are.
    pub(super) fn method_argument_words(&self, start: u32) -> Vec<(String, tcl_lexer::Span)> {
        let Some(command) = self.command_written_at(start) else {
            return Vec::new();
        };
        let expanded = command
            .expand_word
            .as_ref()
            .is_some_and(|flags| flags.iter().any(|flag| *flag));
        if expanded || command.is_partial {
            return Vec::new();
        }
        command
            .texts
            .into_iter()
            .zip(command.argv)
            .skip(2)
            .map(|(text, token)| (text, token.span))
            .collect()
    }
}
