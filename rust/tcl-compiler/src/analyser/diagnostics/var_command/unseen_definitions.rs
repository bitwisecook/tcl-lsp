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

//! Definitions that W308 can't read where they stand: in a file whose path is
//! computed, behind an alias of the definer, or under a computed class name
//! (#3754).
//!
//! No report may rest on a class that such code extends. Each answer is about
//! one method, so that a mistake the code has nothing to do with stays
//! reported.

use std::collections::{HashMap, HashSet};

use tcl_registry::definer::{
    DefinerFamily, DefinitionBodyGrammar, MemberEffect, MethodReach, TclOoDefinitionSide,
};

use crate::analyser::class_hierarchy::ClassHierarchy;
use crate::analyser::scope::command_resolution_namespace_at;
use crate::analyser::state::{Analyser, DYNAMIC_CLASS_MARKER};
use crate::naming::{bareword_resolution_candidates, is_dynamic_word};
use crate::segmenter::segment_commands_with_offset_and_config;

/// How many aliases of aliases are followed.
const MAX_ALIASES: usize = 8;

/// A definition whose command is not written as the definer's own name.
#[derive(Debug)]
pub(in crate::analyser) struct ComputedDefinition {
    side: TclOoDefinitionSide,
    grammar: &'static DefinitionBodyGrammar,
    at: u32,
    /// What it defines; `None` when `{*}$prefix` may hold that.
    target: Option<String>,
    /// The words after the target: a script, or one statement.
    statement: Vec<String>,
}

/// The receivers of a call that is checked.
#[derive(Clone, Copy)]
pub(super) enum Receivers<'a> {
    /// Objects of these classes.
    ObjectsOf(&'a [&'a str]),
    /// The class's own object.
    Class(&'a str),
}

impl Analyser {
    /// Whether code that is not read as a definition may give `receivers` the
    /// method `method`.
    pub(super) fn unseen_definition_may_add(
        &self,
        receivers: Receivers<'_>,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let classes = match receivers {
            Receivers::ObjectsOf(classes) => classes,
            Receivers::Class(ref class) => std::slice::from_ref(class),
        };
        let fallbacks = classes.iter().filter_map(|class| {
            self.class_definer_grammar(class)
                .and_then(|grammar| grammar.unknown_dispatch_method)
        });
        let words: Vec<&str> = std::iter::once(method).chain(fallbacks).collect();
        !self.is_made_in_a_placed_file(classes) && self.sources_a_computed_file()
            || self.is_made_under_a_computed_name(receivers, &words, hierarchy)
            || self.aliased_definition_adds(receivers, &words, hierarchy)
            || self.computed_definition_adds(receivers, &words, hierarchy)
            || matches!(receivers, Receivers::Class(class)
                if self.a_definer_of_its_argument_adds(class, &words, hierarchy))
            || self.other_name_has(receivers, &words, hierarchy)
    }

    /// Whether a definition by a computed command, or by a definer found
    /// through the namespace path, may define one of `words`.
    fn computed_definition_adds(
        &self,
        receivers: Receivers<'_>,
        words: &[&str],
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let definitions =
            (self.computed_definitions).get_or_init(|| self.collect_computed_definitions());
        definitions.iter().any(|definition| {
            let ComputedDefinition {
                side,
                grammar,
                at,
                target,
                statement,
            } = definition;
            let concerns = target.as_deref().is_none_or(|target| {
                self.defines_a_receiver((*side, target, *at), receivers, hierarchy)
            });
            concerns && self.definition_names(statement, grammar, words)
        })
    }

    /// Whether `oo::define $c …` or `oo::objdefine $c …` may give the class
    /// object of `class` one of `words` (#3854).
    fn a_definer_of_its_argument_adds(
        &self,
        class: &str,
        words: &[&str],
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let answers = |mixin: &String| {
            let mixin = format!("::{}", mixin.trim_start_matches("::"));
            self.method_set_unknowable(&mixin, Some(hierarchy), MethodReach::SelfDispatch)
                || (words.iter()).any(|word| hierarchy.method_target(&mixin, word).is_some())
        };
        let named = |names: &[String]| names.iter().any(|name| words.contains(&name.as_str()));
        let by_class = (self.result.all_classes.iter()).filter(|(name, def)| {
            crate::naming::key_tail(name).starts_with(DYNAMIC_CLASS_MARKER)
                && (def.member_set_incomplete
                    || def.inheritance_unknown
                    || def.class_object_relations.iter().any(answers)
                    || !def.class_filters.is_empty()
                    || named(&def.class_forwards)
                    || words.iter().any(|word| {
                        def.class_methods.contains_key(*word) || def.class_exports.contains(*word)
                    }))
        });
        let by_object = (self.result.object_member_state.iter())
            .flat_map(|(receiver, states)| states.iter().map(move |state| (receiver, state)))
            .filter(|(_, state)| {
                state.members_unread && !self.result.known_mixins_lack(state, "", words)
                    || words.iter().any(|word| {
                        state.methods.contains_key(*word) || state.exports.contains(*word)
                    })
            });
        by_class
            .map(|(_, def)| def.name_span.start())
            .chain(by_object.flat_map(|(_, state)| state.block_offsets.iter().copied()))
            .any(|target| self.may_hold_the_class(target, class))
    }

    /// Whether the word at `target` is a variable that may name `class`: a
    /// parameter only where a call may give that.
    fn may_hold_the_class(&self, target: u32, class: &str) -> bool {
        self.may_be_given_the_class(target, class, |_, _| true)
    }

    /// [`Self::may_hold_the_class`], where `may_be` says whether a computed
    /// argument, by its text and place, may name the class.
    pub(in crate::analyser::diagnostics) fn may_be_given_the_class(
        &self,
        target: u32,
        class: &str,
        may_be: impl Fn(&str, tcl_lexer::Span) -> bool,
    ) -> bool {
        let Some(variable) = (self.source.get(target as usize..))
            .and_then(|text| text.trim_start_matches(':').strip_prefix('$'))
            .map(|text| text.trim_start_matches('{'))
        else {
            return false;
        };
        let end = variable
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(variable.len());
        let variable = &variable[..end];
        let procedure = (self.result.all_procs.values())
            .filter(|def| (def.body_span.start()..def.body_span.end()).contains(&target))
            .min_by_key(|def| def.body_span.end() - def.body_span.start());
        let Some((procedure, position)) = procedure.and_then(|def| {
            let position = def.params.iter().position(|param| param.name == variable)?;
            Some((def, position))
        }) else {
            return true;
        };
        let name = crate::naming::key_tail(&procedure.qualified_name);
        let tail = crate::naming::key_tail(class);
        let is_it = |word: &str| crate::naming::key_tail(word) == name;
        self.result.command_invocations.iter().any(|call| {
            let Some(command) = self.command_written_at(call.range.start()) else {
                return false;
            };
            if (command.texts.iter().skip(1)).any(|word| word.split_whitespace().any(is_it)) {
                // The name is a value here, or this is the definition.
                return command.texts.get(1).is_none_or(|word| !is_it(word))
                    || !(procedure.name_span.start() >= command.span.start()
                        && procedure.name_span.end() <= command.span.end());
            }
            is_it(command.name())
                && (command.expand_word.is_some()
                    || (command.args().get(position)).is_some_and(|word| {
                        is_dynamic_word(word)
                            && !self.is_an_object(word)
                            && (command.argv.get(position + 1))
                                .is_none_or(|token| may_be(word, token.span))
                            || crate::naming::key_tail(word) == tail
                    }))
        })
    }

    /// Whether `word` is `[C new …]`, or a variable that holds such an object
    /// of a class whose objects are no classes.
    fn is_an_object(&self, word: &str) -> bool {
        let class = match word.strip_prefix('[') {
            Some(call) => {
                let mut words = call.trim_end_matches(']').split_whitespace();
                words.next().filter(|class| {
                    let made = words.next().and_then(|method| {
                        let class = format!("::{}", class.trim_start_matches("::"));
                        self.class_definer_grammar(&class)?.manufacturer(method)
                    });
                    made.is_some()
                })
            }
            None => (self.result.instance_classes)
                .get(word.trim_matches(|c| matches!(c, '$' | '{' | '}')))
                .map(String::as_str),
        };
        class.is_some_and(|class| {
            let class = format!("::{}", class.trim_start_matches("::"));
            self.result.all_classes.contains_key(&class)
                && !self.instances_are_classes(&class, Some(self.result.class_hierarchy()))
        })
    }

    fn collect_computed_definitions(&self) -> Vec<ComputedDefinition> {
        let mut found = self.definitions_through_a_variable();
        found.extend(self.definitions_by_path());
        found
    }

    /// The calls `$define C …` and `{*}$prefix …` that may define something,
    /// where the document keeps the name of a definer in a value.
    fn definitions_through_a_variable(&self) -> Vec<ComputedDefinition> {
        let calls =
            || (self.result.command_invocations.iter()).filter(|call| is_dynamic_word(&call.name));
        if calls().next().is_none() {
            return Vec::new();
        }
        let Some((side, grammar)) = self.definer_in_a_value() else {
            return Vec::new();
        };
        let classes: HashSet<&str> = (self.result.all_classes.keys())
            .map(|class| crate::naming::key_tail(class))
            .collect();
        calls()
            .filter_map(|call| {
                let at = call.range.start();
                let mut words = self.command_written_at(at)?.texts;
                words.remove(0);
                let expands =
                    (self.source.get(..at as usize)).is_some_and(|before| before.ends_with("{*}"));
                let target = if expands {
                    None
                } else {
                    // A computed target may be any class, where a member of a
                    // definition follows: `$k $c method m …`.
                    let names_a_class = (words.split_first()).is_some_and(|(target, rest)| {
                        if is_dynamic_word(target) {
                            self.starts_a_definition(rest, grammar)
                        } else {
                            classes.contains(crate::naming::key_tail(target))
                        }
                    });
                    Some(names_a_class.then(|| words.remove(0))?)
                };
                (!words.is_empty()).then_some(ComputedDefinition {
                    side,
                    grammar,
                    at,
                    target,
                    statement: words,
                })
            })
            .collect()
    }

    /// Whether `words`, a script or one statement, start with a member of a
    /// definition.
    fn starts_a_definition(&self, words: &[String], grammar: &DefinitionBodyGrammar) -> bool {
        let keyword = match words {
            [] => None,
            [script] => segment_commands_with_offset_and_config(script, 0, self.lexer_config())
                .first()
                .and_then(|statement| statement.texts.first().cloned()),
            [keyword, ..] => Some(keyword.clone()),
        };
        keyword.is_some_and(|keyword| grammar.member_named(&keyword, None).is_some())
    }

    /// The definer that a word of the document names as a value: `set k
    /// oo::define`, `set k {oo::define C}`, `set k [list oo::define C]`.
    fn definer_in_a_value(&self) -> Option<(TclOoDefinitionSide, &'static DefinitionBodyGrammar)> {
        let registry = self.registry.as_deref()?;
        self.result.command_invocations.iter().find_map(|call| {
            let command = self.command_written_at(call.range.start())?;
            command.texts.iter().skip(1).find_map(|text| {
                let value = text.trim_matches(['[', ']', '{', '}', '"', ' ']);
                let mut parts = value.split_whitespace();
                let (first, second) = (parts.next()?, parts.next().unwrap_or_default());
                [first, second].into_iter().find_map(|word| {
                    let hook = registry.get(word)?.analyser_hook?;
                    let side = TclOoDefinitionSide::for_hook(hook)?;
                    let grammar = self.definition_grammar(word.trim_start_matches("::"))?;
                    Some((side, grammar))
                })
            })
        })
    }

    /// The calls `define C …` of a definer found through the namespace path.
    fn definitions_by_path(&self) -> Vec<ComputedDefinition> {
        let Some(registry) = (self.registry.as_deref())
            .filter(|registry| self.looks_commands_up_elsewhere(registry))
        else {
            return Vec::new();
        };
        let definers: HashMap<&str, (TclOoDefinitionSide, &'static DefinitionBodyGrammar)> =
            (registry.command_names())
                .filter_map(|name| {
                    let side = TclOoDefinitionSide::for_hook(registry.get(name)?.analyser_hook?)?;
                    let grammar = self.definition_grammar(name.trim_start_matches("::"))?;
                    let (_, tail) = name.rsplit_once("::")?;
                    Some((tail, (side, grammar)))
                })
                .collect();
        (self.result.command_invocations.iter())
            .filter_map(|call| {
                let (side, grammar) = *definers.get(call.name.as_str())?;
                let at = call.range.start();
                let mut words = self.command_written_at(at)?.texts.into_iter().skip(1);
                Some(ComputedDefinition {
                    side,
                    grammar,
                    at,
                    target: Some(words.next()?),
                    statement: words.collect(),
                })
            })
            .collect()
    }

    /// Whether a class of `receivers` is renamed, and a definition under its
    /// other name has one of `words`.
    fn other_name_has(
        &self,
        receivers: Receivers<'_>,
        words: &[&str],
        hierarchy: &ClassHierarchy,
    ) -> bool {
        if self.renamed_commands.is_empty() {
            return false;
        }
        let classes = match receivers {
            Receivers::ObjectsOf(classes) => classes,
            Receivers::Class(ref class) => std::slice::from_ref(class),
        };
        let has = |name: &String| {
            self.result.all_classes.get(name).is_some_and(|class| {
                words.iter().any(|word| match receivers {
                    Receivers::ObjectsOf(_) => class.methods.contains_key(*word),
                    Receivers::Class(_) => class.class_methods.contains_key(*word),
                })
            })
        };
        (classes.iter())
            .flat_map(|class| hierarchy.mro_or_self(class))
            .any(|class| {
                (self.renamed_commands.iter())
                    .any(|(new, old)| *new == class && has(old) || *old == class && has(new))
            })
    }

    /// Whether another file of the workspace makes one of `classes`. The host
    /// that gave its record knows which files this one loads.
    fn is_made_in_a_placed_file(&self, classes: &[&str]) -> bool {
        self.workspace_class_defs.as_ref().is_some_and(|defs| {
            (classes.iter().filter_map(|class| defs.get(*class)))
                .any(|records| records.iter().any(|record| !record.via_define))
        })
    }

    /// Whether a `source` has a path that nothing here determines.
    fn sources_a_computed_file(&self) -> bool {
        let mut computed = (self.result.source_targets.iter())
            .filter(|source| !source.is_literal)
            .peekable();
        if computed.peek().is_none() {
            return false;
        }
        let script = self.file_path.as_deref().or(Some("/main.tcl"));
        let constants = crate::auto_path_eval::fold_constant_assignments_with_imports(
            &self.result.path_constant_assignments,
            script,
            &HashMap::<String, String>::new(),
            None,
        );
        computed.any(|source| {
            crate::auto_path_eval::evaluate_auto_path_expr_with_constants(
                &source.raw_path,
                script,
                &constants,
                None,
            )
            .is_none()
        })
    }

    /// Whether `oo::class create $name …` and `oo::define C …` may be about
    /// the same class, and the other one has the method.
    fn is_made_under_a_computed_name(
        &self,
        receivers: Receivers<'_>,
        words: &[&str],
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let classes = &self.result.all_classes;
        let is_computed = |name: &str| is_dynamic_word(crate::naming::key_tail(name));
        let is_only_extended = |name: &str| classes.get(name).is_some_and(|class| class.via_define);
        let (names, on_class) = match receivers {
            Receivers::ObjectsOf(names) => (names, false),
            Receivers::Class(ref name) => (std::slice::from_ref(name), true),
        };
        let has = |name: &str| {
            self.method_set_unknowable(name, Some(hierarchy), MethodReach::SelfDispatch)
                || words.iter().any(|word| {
                    if on_class {
                        classes[name].class_methods.contains_key(*word)
                    } else {
                        hierarchy.method_target(name, word).is_some()
                    }
                })
        };
        let other_has =
            |wanted: &dyn Fn(&str) -> bool| classes.keys().any(|name| wanted(name) && has(name));
        names
            .iter()
            .flat_map(|name| hierarchy.mro_or_self(name))
            .any(|name| {
                is_computed(&name) && other_has(&is_only_extended)
                    || is_only_extended(&name) && other_has(&is_computed)
            })
    }

    /// Whether a call of an alias of `oo::define` or `oo::objdefine` may
    /// define one of `words` for `receivers`.
    fn aliased_definition_adds(
        &self,
        receivers: Receivers<'_>,
        words: &[&str],
        hierarchy: &ClassHierarchy,
    ) -> bool {
        if self.command_aliases.is_empty() {
            return false;
        }
        self.result.command_invocations.iter().any(|call| {
            self.aliased_definition(call.range.start(), &call.name)
                .is_some_and(|(side, grammar, definition)| {
                    self.defines_a_receiver(
                        (side, &definition[0], call.range.start()),
                        receivers,
                        hierarchy,
                    ) && self.definition_names(&definition[1..], grammar, words)
                })
        })
    }

    /// What a call of the alias `head` at `at` defines: the words after the
    /// definer's own name.
    fn aliased_definition(
        &self,
        at: u32,
        head: &str,
    ) -> Option<(
        TclOoDefinitionSide,
        &'static DefinitionBodyGrammar,
        Vec<String>,
    )> {
        let namespace = command_resolution_namespace_at(&self.result.global_scope, at);
        let find =
            |name: &str| crate::alias::resolve_alias(name, &self.command_aliases, &namespace);
        let (mut target, mut words) = find(head)?;
        for _ in 0..MAX_ALIASES {
            let Some((next, mut prepended)) = find(&target) else {
                break;
            };
            prepended.append(&mut words);
            (target, words) = (next, prepended);
        }
        let grammar = (self.definition_grammar(target.trim_start_matches("::")))
            .filter(|grammar| grammar.family == DefinerFamily::TclOo)?;
        let call = self.command_written_at(at)?;
        words.extend(call.texts.into_iter().skip(1));
        let side = self
            .resolve_analyser_hook(&target, &words)
            .and_then(TclOoDefinitionSide::for_hook)?;
        (words.len() > 1).then_some((side, grammar, words))
    }

    /// Whether `target`, defined by a call at `at`, may be one of `receivers`.
    fn defines_a_receiver(
        &self,
        (side, target, at): (TclOoDefinitionSide, &str, u32),
        receivers: Receivers<'_>,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        if is_dynamic_word(target) {
            return true;
        }
        let namespace = command_resolution_namespace_at(&self.result.global_scope, at);
        let named = bareword_resolution_candidates(&namespace, target);
        let is_ancestor = |class: &str| {
            hierarchy
                .mro_or_self(class)
                .iter()
                .any(|name| named.contains(name))
        };
        match (receivers, side) {
            (Receivers::ObjectsOf(classes), TclOoDefinitionSide::Class) => {
                classes.iter().any(|class| is_ancestor(class))
            }
            (Receivers::ObjectsOf(_), TclOoDefinitionSide::Object) => !named
                .iter()
                .any(|name| self.result.all_classes.contains_key(name)),
            (Receivers::Class(class), _) => is_ancestor(class),
        }
    }

    /// Whether the words of a definition, a script or one statement, may give
    /// one of `words` a body.
    fn definition_names(
        &self,
        definition: &[String],
        grammar: &DefinitionBodyGrammar,
        words: &[&str],
    ) -> bool {
        let [script] = definition else {
            return Self::statement_names(definition, grammar, words);
        };
        is_dynamic_word(script)
            || segment_commands_with_offset_and_config(script, 0, self.lexer_config())
                .iter()
                .any(|statement| Self::statement_names(&statement.texts, grammar, words))
    }

    fn statement_names(
        statement: &[String],
        grammar: &DefinitionBodyGrammar,
        words: &[&str],
    ) -> bool {
        let Some((keyword, arguments)) = statement.split_first() else {
            return false;
        };
        let Some(member) = grammar.member_named(keyword, None) else {
            return true;
        };
        match member.effect {
            MemberEffect::StateDeclaration { .. } => false,
            MemberEffect::Callable { name_slot, .. } => name_slot.is_some_and(|slot| {
                arguments
                    .get(usize::from(slot))
                    .is_none_or(|name| is_dynamic_word(name) || words.contains(&name.as_str()))
            }),
            MemberEffect::Forward { name_slot, .. } => arguments
                .get(usize::from(name_slot))
                .is_none_or(|name| is_dynamic_word(name) || words.contains(&name.as_str())),
            MemberEffect::Visibility | MemberEffect::Retraction => arguments
                .iter()
                .any(|name| is_dynamic_word(name) || words.contains(&name.as_str())),
            MemberEffect::Relation { .. }
            | MemberEffect::InitScript { .. }
            | MemberEffect::Configuration => true,
        }
    }
}
